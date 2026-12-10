//! A gateway connection from a user's own source address, over a TCP stream that counts every
//! byte both ways (upgrade handshake and WebSocket frame headers included).

use std::io;
use std::net::{IpAddr, SocketAddr};
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::task::{Context, Poll};
use std::time::Duration;

use anyhow::{Context as _, Result, bail};
use futures_util::{SinkExt as _, StreamExt as _};
use mellow_protocol::ClientFrame;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::{TcpSocket, TcpStream};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message as WebSocketMessage;

use crate::instance::source_address_for_user;

pub type GatewaySocket = WebSocketStream<CountingStream>;

const FRAME_WAIT_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Debug, Default)]
pub struct ByteCounters {
    pub received: AtomicU64,
    pub sent: AtomicU64,
}

impl ByteCounters {
    pub fn received(&self) -> u64 {
        self.received.load(Ordering::Relaxed)
    }

    pub fn sent(&self) -> u64 {
        self.sent.load(Ordering::Relaxed)
    }
}

#[derive(Debug)]
pub struct CountingStream {
    inner: TcpStream,
    counters: Arc<ByteCounters>,
}

impl AsyncRead for CountingStream {
    fn poll_read(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let filled_before = buffer.filled().len();
        let poll = Pin::new(&mut self.inner).poll_read(context, buffer);
        let read = buffer.filled().len() - filled_before;
        self.counters
            .received
            .fetch_add(read as u64, Ordering::Relaxed);
        poll
    }
}

impl AsyncWrite for CountingStream {
    fn poll_write(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        let poll = Pin::new(&mut self.inner).poll_write(context, bytes);
        if let Poll::Ready(Ok(written)) = poll {
            self.counters
                .sent
                .fetch_add(written as u64, Ordering::Relaxed);
        }
        poll
    }

    fn poll_flush(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(context)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(context)
    }
}

/// Opens `/gateway?v=1` as user `user_index` would, and returns the socket before `HELLO`.
pub async fn open(
    server: SocketAddr,
    user_index: usize,
) -> Result<(GatewaySocket, Arc<ByteCounters>)> {
    let socket = TcpSocket::new_v4()?;
    socket.bind(SocketAddr::new(
        IpAddr::V4(source_address_for_user(user_index)),
        0,
    ))?;
    let stream = socket
        .connect(server)
        .await
        .with_context(|| format!("cannot connect to {server}"))?;
    stream.set_nodelay(true)?;
    let counters = Arc::new(ByteCounters::default());
    let counting_stream = CountingStream {
        inner: stream,
        counters: counters.clone(),
    };
    let (socket, _) =
        tokio_tungstenite::client_async(format!("ws://{server}/gateway?v=1"), counting_stream)
            .await
            .context("gateway upgrade refused")?;
    Ok((socket, counters))
}

pub async fn send_frame(socket: &mut GatewaySocket, frame: &ClientFrame) -> Result<usize> {
    let text = serde_json::to_string(frame)?;
    let length = text.len();
    socket.send(WebSocketMessage::Text(text.into())).await?;
    Ok(length)
}

pub async fn identify(socket: &mut GatewaySocket, token: &str) -> Result<usize> {
    send_frame(
        socket,
        &ClientFrame::Identify {
            token: token.to_owned(),
        },
    )
    .await
}

/// The next text frame, skipping pings; fails on close or after a minute.
pub async fn next_text(socket: &mut GatewaySocket) -> Result<String> {
    loop {
        let message = tokio::time::timeout(FRAME_WAIT_TIMEOUT, socket.next())
            .await
            .context("no gateway frame within a minute")?
            .context("gateway closed")??;
        match message {
            WebSocketMessage::Text(text) => return Ok(text.as_str().to_owned()),
            WebSocketMessage::Close(close) => bail!("gateway closed: {close:?}"),
            _ => {}
        }
    }
}

/// `op` of a server frame, read without parsing the frame (dispatches are hot in `fanout`).
pub fn frame_operation(text: &str) -> Option<&str> {
    string_field_after(text, "\"op\":\"")
}

/// `t` of a dispatch (`MESSAGE_CREATE`…); the server writes it before the event's data.
pub fn dispatch_type(text: &str) -> Option<&str> {
    string_field_after(text, "\"t\":\"")
}

fn string_field_after<'a>(text: &'a str, marker: &str) -> Option<&'a str> {
    let start = text.find(marker)? + marker.len();
    let length = text[start..].find('"')?;
    Some(&text[start..start + length])
}

/// Waits for `HELLO`, identifies, and returns the `READY` frame's text.
pub async fn hello_then_ready(socket: &mut GatewaySocket, token: &str) -> Result<String> {
    let hello = next_text(socket).await?;
    if frame_operation(&hello) != Some("hello") {
        bail!("expected hello, got {}", truncated(&hello));
    }
    identify(socket, token).await?;
    wait_for_ready(socket).await
}

pub async fn wait_for_ready(socket: &mut GatewaySocket) -> Result<String> {
    loop {
        let text = next_text(socket).await?;
        match frame_operation(&text) {
            Some("ready") => return Ok(text),
            Some("invalid_session") => bail!("identify refused: invalid_session"),
            _ => {}
        }
    }
}

pub fn truncated(text: &str) -> &str {
    let end = text
        .char_indices()
        .nth(200)
        .map_or(text.len(), |(index, _)| index);
    &text[..end]
}

/// WebSocket header bytes of a server frame (unmasked) carrying `payload_length` bytes.
pub fn server_frame_header_bytes(payload_length: usize) -> usize {
    match payload_length {
        0..=125 => 2,
        126..=65_535 => 4,
        _ => 10,
    }
}

/// What permessage-deflate (RFC 7692) would put on the wire for a sequence of frames: one raw
/// deflate stream per direction with its 32 KiB window kept between messages (the default
/// "context takeover"), each message ending in a sync flush whose 4 trailing bytes are dropped.
#[derive(Debug)]
pub struct PermessageDeflateEstimate {
    compressor: flate2::Compress,
}

impl Default for PermessageDeflateEstimate {
    fn default() -> Self {
        Self {
            compressor: flate2::Compress::new(flate2::Compression::default(), false),
        }
    }
}

impl PermessageDeflateEstimate {
    /// Compressed payload bytes of the next message.
    pub fn next_message_bytes(&mut self, payload: &[u8]) -> usize {
        const SYNC_FLUSH_TAIL_BYTES: usize = 4;
        let mut output = Vec::with_capacity(payload.len() + 64);
        let mut consumed = 0;
        loop {
            if output.capacity() - output.len() < 64 {
                output.reserve(output.capacity());
            }
            let total_in_before = self.compressor.total_in();
            // Errors only on a misuse of the stream state, which this loop does not do.
            if self
                .compressor
                .compress_vec(
                    &payload[consumed..],
                    &mut output,
                    flate2::FlushCompress::Sync,
                )
                .is_err()
            {
                return payload.len();
            }
            consumed +=
                usize::try_from(self.compressor.total_in() - total_in_before).unwrap_or(usize::MAX);
            let has_room_left = output.len() < output.capacity();
            if consumed >= payload.len() && has_room_left {
                break;
            }
        }
        output.len().saturating_sub(SYNC_FLUSH_TAIL_BYTES)
    }
}

/// Raw deflate of one message on its own: permessage-deflate with `no_context_takeover`.
pub fn deflate_alone_bytes(payload: &[u8]) -> usize {
    PermessageDeflateEstimate::default().next_message_bytes(payload)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_fields_are_read_without_parsing() {
        let frame =
            r#"{"op":"dispatch","s":12,"d":{"t":"MESSAGE_CREATE","data":{"content":"hi"}}}"#;
        assert_eq!(frame_operation(frame), Some("dispatch"));
        assert_eq!(dispatch_type(frame), Some("MESSAGE_CREATE"));
        assert_eq!(dispatch_type(r#"{"op":"heartbeat_ack"}"#), None);
    }

    #[test]
    fn a_shared_window_compresses_a_repeated_message_better_than_a_fresh_one() {
        let message = br#"{"op":"dispatch","s":1,"d":{"t":"TYPING_START","data":{"channel_id":"1234567890123","user_id":"9876543210987"}}}"#;
        let mut stream = PermessageDeflateEstimate::default();
        let first = stream.next_message_bytes(message);
        let second = stream.next_message_bytes(message);
        assert_eq!(first, deflate_alone_bytes(message));
        assert!(second < first / 3, "first {first}, second {second}");
        assert!(first < message.len());
    }

    #[test]
    fn header_sizes_follow_rfc_6455() {
        assert_eq!(server_frame_header_bytes(125), 2);
        assert_eq!(server_frame_header_bytes(126), 4);
        assert_eq!(server_frame_header_bytes(70_000), 10);
    }
}
