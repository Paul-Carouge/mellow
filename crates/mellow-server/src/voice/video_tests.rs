//! Cameras through the real gateway and UDP port (ADR-0035), with headless `str0m` clients that
//! send three synthetic VP8 or H.264 simulcast layers (ADR-0052) and answer keyframe requests, as
//! in the ADR's spike.

use std::collections::{HashMap, HashSet};
use std::io::ErrorKind;
use std::net::UdpSocket;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures_util::StreamExt as _;
use mellow_protocol::{
    ClientFrame, GatewayEvent, Permissions, ServerFrame, SimulcastLayer, Snowflake, VideoCodec,
    VideoTileSize, VoiceVideoRefusal, WatchedCamera,
};
use str0m::change::{SdpAnswer, SdpPendingOffer};
use str0m::format::{Codec, PayloadParams};
use str0m::media::{Direction, Frequency, MediaKind, MediaTime, Mid, Rid, Simulcast};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, Input, Output, Rtc};
use tokio_tungstenite::tungstenite::Message;

use super::media::MediaEvent;
use super::tests::{Fixture, HEARING_TIMEOUT, fixture, join, next_voice_state_update, pending_bot};
use crate::domain::h264_sequence_parameter_sets::test_streams::{delta_frame, keyframe};
use crate::domain::video_rules::maximum_bytes_per_second_of;
use crate::gateway::tests::{ClientSocket, identified, receive_dispatch, send};

const VIDEO_FRAME_INTERVAL: Duration = Duration::from_millis(33);
const VIDEO_CLOCK_TICKS_PER_FRAME: u64 = 3_000;
const VIDEO_RECEIVE_SLOTS: usize = 2;
/// The RIDs the web client sends, highest first.
const LAYER_RIDS: [&str; 3] = ["h", "l", "q"];
/// Where the synthetic frame carries its camera's marker and its layer's RID.
const MARKER_OFFSET: usize = 10;
const LAYER_OFFSET: usize = 11;
const FRAME_BYTES: usize = 16;
/// A screen's sound frame: a tag, the sharer's marker, then padding; shorter than a camera frame.
const SOUND_TAG: u8 = b'S';
const SOUND_FRAME_BYTES: usize = 8;
const SOUND_FRAME_INTERVAL: Duration = Duration::from_millis(20);
const SOUND_CLOCK_TICKS_PER_FRAME: u64 = 960;
/// Long enough for several frames of every layer to arrive if they were still forwarded.
const SETTLE_TIME: Duration = Duration::from_millis(300);
/// A slow bot keeps one media datagram in this many, as a link far too slow for its tiles.
const SLOW_LINK_KEEPS_ONE_DATAGRAM_IN: u32 = 4;
/// A lossy bot loses one media datagram in this many (4 %).
const LOSSY_LINK_LOSES_ONE_DATAGRAM_IN: u32 = 25;
/// Long enough for the server's estimate of a lossy link to fall below a single small tile.
const SLOW_LINK_TIMEOUT: Duration = Duration::from_secs(30);

/// How long a bot's frames are, by layer.
#[derive(Debug, Clone, Copy)]
struct FrameBytes {
    quarter: usize,
    low: usize,
    high: usize,
}

/// Synthetic frames: a few bytes, far below any layer's target.
const TINY_FRAMES: FrameBytes = FrameBytes {
    quarter: FRAME_BYTES,
    low: FRAME_BYTES,
    high: FRAME_BYTES,
};
/// About a real camera's rates at 30 frames per second: `q` 144 kbit/s, `l` 480 kbit/s and `h`
/// 1.44 Mbit/s.
const CAMERA_LIKE_FRAMES: FrameBytes = FrameBytes {
    quarter: 600,
    low: 2_000,
    high: 6_000,
};

/// How a bot's link behaves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BotLink {
    /// Without congestion feedback (TWCC removed from the offer): the server has no estimate of
    /// it, so its tiles depend on their size alone, whatever the load of the test machine.
    Steady,
    /// With congestion feedback, losing most media datagrams it receives.
    Slow,
    /// As `Steady`, but losing one media datagram it receives in
    /// `LOSSY_LINK_LOSES_ONE_DATAGRAM_IN`, as a watcher across the Internet; it counts only the
    /// frames that arrive whole and in order (what a decoder can show).
    Lossy,
}

/// The video codecs a bot offers on its camera and receive lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BotCodecs {
    /// As every web client before ADR-0052.
    Vp8,
    /// As a native client sending from a hardware encoder.
    H264,
    /// As a web client whose browser decodes H.264: it still sends VP8.
    Vp8AndH264,
}

/// The offer without transport-wide congestion control, so the server estimates nothing.
fn without_congestion_feedback(offer: &str) -> String {
    offer
        .split("\r\n")
        .filter(|line| !line.contains("transport-wide-cc") && !line.contains("transport-cc"))
        .collect::<Vec<_>>()
        .join("\r\n")
}

/// A frame the VP8 depacketizer accepts: a frame tag (bit 0 clear on keyframes), for keyframes
/// the start code and a picture size, then the camera's marker and the layer.
fn synthetic_vp8_frame(marker: u8, rid: &str, is_keyframe: bool, length: usize) -> Vec<u8> {
    let mut frame = vec![0_u8; length.max(FRAME_BYTES)];
    frame[0] = if is_keyframe { 0x10 } else { 0x11 };
    if is_keyframe {
        frame[3..6].copy_from_slice(&[0x9d, 0x01, 0x2a]);
        frame[6..8].copy_from_slice(&320_u16.to_le_bytes());
        frame[8..10].copy_from_slice(&180_u16.to_le_bytes());
    }
    frame[MARKER_OFFSET] = marker;
    frame[LAYER_OFFSET] = rid.as_bytes()[0];
    frame
}

struct PendingCameraBot {
    rtc: Rtc,
    pending: SdpPendingOffer,
    camera_mid: Mid,
    screen_sound_mid: Option<Mid>,
    socket: UdpSocket,
    offer: String,
}

/// An offer as the web client makes it with video: a voice line and one voice slot, then a
/// simulcast camera and `VIDEO_RECEIVE_SLOTS` camera slots, then if asked a screen sound line and
/// one screen sound slot.
fn pending_camera_bot(has_screen_sound: bool, codecs: BotCodecs) -> PendingCameraBot {
    str0m::crypto::from_feature_flags().install_process_default();
    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    let mut config = Rtc::builder().clear_codecs().enable_opus(true, false);
    if codecs != BotCodecs::H264 {
        config.codec_config().enable_vp8(true);
    }
    if codecs != BotCodecs::Vp8 {
        // Constrained Baseline in packetisation mode 1, as ADR-0052 asks of senders.
        config
            .codec_config()
            .add_h264(102_u8.into(), Some(103_u8.into()), true, 0x42_e0_1f);
    }
    let mut rtc = config.build(Instant::now());
    rtc.add_local_candidate(Candidate::host(socket.local_addr().unwrap(), "udp").unwrap());
    let mut change = rtc.sdp_api();
    change.add_media(MediaKind::Audio, Direction::SendOnly, None, None, None);
    change.add_media(MediaKind::Audio, Direction::RecvOnly, None, None, None);
    let mut simulcast = Simulcast::new();
    for rid in LAYER_RIDS {
        simulcast.add_send_layer(str0m::media::SimulcastLayer::new(rid));
    }
    let camera_mid = change.add_media(
        MediaKind::Video,
        Direction::SendOnly,
        None,
        None,
        Some(simulcast),
    );
    for _ in 0..VIDEO_RECEIVE_SLOTS {
        change.add_media(MediaKind::Video, Direction::RecvOnly, None, None, None);
    }
    let screen_sound_mid = has_screen_sound.then(|| {
        let mid = change.add_media(MediaKind::Audio, Direction::SendOnly, None, None, None);
        change.add_media(MediaKind::Audio, Direction::RecvOnly, None, None, None);
        mid
    });
    let (offer, pending) = change.apply().unwrap();
    PendingCameraBot {
        rtc,
        pending,
        camera_mid,
        screen_sound_mid,
        socket,
        offer: offer.to_sdp_string(),
    }
}

/// Frames received, by camera marker and layer RID byte.
type ReceivedFrames = HashMap<(u8, u8), u32>;

/// A running camera: sends its three layers 30 times a second (a keyframe first, and again for a
/// layer the server asks one of), and counts the camera frames it receives.
struct CameraBot {
    received: Arc<Mutex<ReceivedFrames>>,
    /// Frames of its own `h` layer written.
    sent_high: Arc<AtomicU32>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl CameraBot {
    fn sent_high(&self) -> u32 {
        self.sent_high.load(Ordering::Relaxed)
    }

    /// Sound frames of the screen shared by the bot with `marker`.
    fn heard(&self, marker: u8) -> u32 {
        self.received
            .lock()
            .unwrap()
            .get(&(marker, SOUND_TAG))
            .copied()
            .unwrap_or(0)
    }

    fn received(&self, marker: u8, rid: &str) -> u32 {
        self.received
            .lock()
            .unwrap()
            .get(&(marker, rid.as_bytes()[0]))
            .copied()
            .unwrap_or(0)
    }

    async fn wait_until_receiving(&self, marker: u8, rid: &str) {
        let deadline = Instant::now() + HEARING_TIMEOUT;
        while self.received(marker, rid) == 0 {
            assert!(
                Instant::now() < deadline,
                "never received layer {rid} of {marker}"
            );
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
    }
}

impl Drop for CameraBot {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            thread.join().unwrap();
        }
    }
}

async fn join_with_camera(
    socket: &mut ClientSocket,
    channel_id: Snowflake,
    marker: u8,
) -> CameraBot {
    join_camera_bot(
        socket,
        channel_id,
        marker,
        TINY_FRAMES,
        false,
        BotLink::Steady,
        BotCodecs::Vp8,
    )
    .await
}

/// A camera bot whose offer has screen sound lines, sending its sound 50 times a second.
async fn join_with_screen_sound(
    socket: &mut ClientSocket,
    channel_id: Snowflake,
    marker: u8,
) -> CameraBot {
    join_camera_bot(
        socket,
        channel_id,
        marker,
        TINY_FRAMES,
        true,
        BotLink::Steady,
        BotCodecs::Vp8,
    )
    .await
}

/// A camera whose `q` frames are `quarter_frame_bytes` long, as a client lying about its layers.
async fn join_with_camera_sending(
    socket: &mut ClientSocket,
    channel_id: Snowflake,
    marker: u8,
    quarter_frame_bytes: usize,
) -> CameraBot {
    join_camera_bot(
        socket,
        channel_id,
        marker,
        FrameBytes {
            quarter: quarter_frame_bytes,
            ..TINY_FRAMES
        },
        false,
        BotLink::Steady,
        BotCodecs::Vp8,
    )
    .await
}

async fn join_camera_bot(
    socket: &mut ClientSocket,
    channel_id: Snowflake,
    marker: u8,
    frame_bytes: FrameBytes,
    has_screen_sound: bool,
    link: BotLink,
    codecs: BotCodecs,
) -> CameraBot {
    let PendingCameraBot {
        mut rtc,
        pending,
        camera_mid,
        screen_sound_mid,
        socket: udp,
        offer,
    } = pending_camera_bot(has_screen_sound, codecs);
    let offer = match link {
        BotLink::Steady | BotLink::Lossy => without_congestion_feedback(&offer),
        BotLink::Slow => offer,
    };
    let answer = join(socket, channel_id, &offer).await;
    rtc.sdp_api()
        .accept_answer(pending, SdpAnswer::from_sdp_string(&answer).unwrap())
        .unwrap();
    let received = Arc::new(Mutex::new(HashMap::new()));
    let sent_high = Arc::new(AtomicU32::new(0));
    let stop = Arc::new(AtomicBool::new(false));
    let thread = {
        let (received, sent_high, stop) = (received.clone(), sent_high.clone(), stop.clone());
        std::thread::spawn(move || {
            run_camera_bot(
                rtc,
                &udp,
                (camera_mid, screen_sound_mid, marker, frame_bytes),
                link,
                (&received, &sent_high),
                &stop,
            );
        })
    };
    CameraBot {
        received,
        sent_high,
        stop,
        thread: Some(thread),
    }
}

fn run_camera_bot(
    mut rtc: Rtc,
    socket: &UdpSocket,
    (camera_mid, screen_sound_mid, marker, frame_bytes): (Mid, Option<Mid>, u8, FrameBytes),
    link: BotLink,
    (received, sent_high): (&Mutex<ReceivedFrames>, &AtomicU32),
    stop: &AtomicBool,
) {
    let local_address = socket.local_addr().unwrap();
    let mut buffer = vec![0_u8; 2_000];
    let mut is_connected = false;
    let mut next_frame_at = Instant::now();
    let mut rtp_time: u64 = 0;
    let mut is_keyframe_due = [true; LAYER_RIDS.len()];
    let mut next_sound_at = Instant::now();
    let mut sound_time: u64 = 0;
    let mut media_datagrams: u32 = 0;
    while !stop.load(Ordering::Relaxed) {
        let timeout = loop {
            match rtc.poll_output().unwrap() {
                Output::Timeout(at) => break at,
                Output::Transmit(transmit) => {
                    socket
                        .send_to(&transmit.contents, transmit.destination)
                        .unwrap();
                }
                Output::Event(Event::Connected) => is_connected = true,
                Output::Event(Event::KeyframeRequest(request)) => {
                    for (is_due, rid) in is_keyframe_due.iter_mut().zip(LAYER_RIDS) {
                        if request.rid.is_none_or(|asked| &*asked == rid) {
                            *is_due = true;
                        }
                    }
                }
                Output::Event(Event::MediaData(frame)) => {
                    if link == BotLink::Lossy && !frame.contiguous {
                        continue;
                    }
                    if let Some(key) = marker_of_received(&frame) {
                        *received.lock().unwrap().entry(key).or_default() += 1;
                    }
                }
                Output::Event(_) => {}
            }
        };
        let now = Instant::now();
        if is_connected
            && now >= next_sound_at
            && let Some(mid) = screen_sound_mid
        {
            write_screen_sound(&mut rtc, mid, marker, now, sound_time);
            sound_time += SOUND_CLOCK_TICKS_PER_FRAME;
            next_sound_at += SOUND_FRAME_INTERVAL;
            continue;
        }
        if is_connected && now >= next_frame_at {
            write_camera_layers(
                &mut rtc,
                (camera_mid, marker, frame_bytes),
                &mut is_keyframe_due,
                now,
                rtp_time,
            );
            sent_high.fetch_add(1, Ordering::Relaxed);
            rtp_time += VIDEO_CLOCK_TICKS_PER_FRAME;
            next_frame_at += VIDEO_FRAME_INTERVAL;
            continue;
        }
        let wake_at = if is_connected {
            timeout
                .min(next_frame_at)
                .min(if screen_sound_mid.is_some() {
                    next_sound_at
                } else {
                    next_frame_at
                })
        } else {
            timeout
        };
        let wait = wake_at
            .saturating_duration_since(Instant::now())
            .clamp(Duration::from_millis(1), Duration::from_millis(50));
        socket.set_read_timeout(Some(wait)).unwrap();
        let input = match socket.recv_from(&mut buffer) {
            Ok((length, source)) => {
                if is_lost(link, is_connected, buffer[0], &mut media_datagrams) {
                    continue;
                }
                Input::Receive(
                    Instant::now(),
                    Receive {
                        proto: Protocol::Udp,
                        source,
                        destination: local_address,
                        contents: buffer[..length].try_into().unwrap(),
                    },
                )
            }
            Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                Input::Timeout(Instant::now())
            }
            Err(error) => panic!("camera bot {marker}: {error}"),
        };
        rtc.handle_input(input).unwrap();
    }
}

/// The sender's marker and the layer's RID byte (`SOUND_TAG` for screen sound) of a frame a bot
/// received.
fn marker_of_received(frame: &str0m::media::MediaData) -> Option<(u8, u8)> {
    if frame.data.len() == SOUND_FRAME_BYTES && frame.data[0] == SOUND_TAG {
        return Some((frame.data[1], SOUND_TAG));
    }
    if frame.params.spec().codec == Codec::H264 {
        let [.., marker, layer] = frame.data[..] else {
            panic!("an H.264 frame without its marker");
        };
        return Some((marker, layer));
    }
    (frame.data.len() >= FRAME_BYTES).then(|| (frame.data[MARKER_OFFSET], frame.data[LAYER_OFFSET]))
}

/// Whether the bot's link loses the datagram starting with `first_byte`: a slow link loses most
/// media datagrams once connected (RTP and RTCP start with 128 to 191), a lossy one a few, never
/// ICE or DTLS.
fn is_lost(link: BotLink, is_connected: bool, first_byte: u8, media_datagrams: &mut u32) -> bool {
    if link == BotLink::Steady || !is_connected || !(128..=191).contains(&first_byte) {
        return false;
    }
    *media_datagrams += 1;
    match link {
        BotLink::Slow => !media_datagrams.is_multiple_of(SLOW_LINK_KEEPS_ONE_DATAGRAM_IN),
        _ => media_datagrams.is_multiple_of(LOSSY_LINK_LOSES_ONE_DATAGRAM_IN),
    }
}

/// A frame the H.264 depacketizer accepts: for keyframes a 320 × 180 Constrained Baseline SPS, a
/// PPS and an IDR slice, otherwise a slice; the slice ends with padding, the camera's marker and
/// the layer.
fn synthetic_h264_frame(marker: u8, rid: &str, is_keyframe: bool, length: usize) -> Vec<u8> {
    // No two zero bytes in a row, which would read as a start code.
    let mut slice_tail = vec![0xaa_u8; length.max(FRAME_BYTES)];
    slice_tail.extend([marker, rid.as_bytes()[0]]);
    if is_keyframe {
        keyframe(320, 180, &slice_tail)
    } else {
        delta_frame(&slice_tail)
    }
}

/// One frame of each of the bot's camera layers, a keyframe where one is due.
fn write_camera_layers(
    rtc: &mut Rtc,
    (camera_mid, marker, frame_bytes): (Mid, u8, FrameBytes),
    is_keyframe_due: &mut [bool; LAYER_RIDS.len()],
    now: Instant,
    rtp_time: u64,
) {
    for (rid, is_due) in LAYER_RIDS.iter().zip(is_keyframe_due.iter_mut()) {
        let Some(writer) = rtc.writer(camera_mid) else {
            return;
        };
        // VP8 whenever the line negotiated it, as the server expects (ADR-0052).
        let (payload_type, codec) = [Codec::Vp8, Codec::H264]
            .into_iter()
            .find_map(|codec| {
                writer
                    .payload_params()
                    .find(|params| params.spec().codec == codec)
                    .map(|params| (PayloadParams::pt(params), codec))
            })
            .unwrap();
        let length = match *rid {
            "q" => frame_bytes.quarter,
            "l" => frame_bytes.low,
            _ => frame_bytes.high,
        };
        let frame = if codec == Codec::Vp8 {
            synthetic_vp8_frame(marker, rid, *is_due, length)
        } else {
            synthetic_h264_frame(marker, rid, *is_due, length)
        };
        writer
            .rid(Rid::from(*rid))
            .write(
                payload_type,
                now,
                MediaTime::new(rtp_time, Frequency::NINETY_KHZ),
                frame,
            )
            .unwrap();
        *is_due = false;
    }
}

/// One sound frame of the bot's shared screen: its tag and marker, so watchers can count it.
fn write_screen_sound(rtc: &mut Rtc, mid: Mid, marker: u8, now: Instant, sound_time: u64) {
    let Some(writer) = rtc.writer(mid) else {
        return;
    };
    let payload_type = writer
        .payload_params()
        .find(|params| params.spec().codec == Codec::Opus)
        .map(str0m::format::PayloadParams::pt)
        .unwrap();
    let mut sound = vec![0_u8; SOUND_FRAME_BYTES];
    sound[..2].copy_from_slice(&[SOUND_TAG, marker]);
    writer
        .write(
            payload_type,
            now,
            MediaTime::new(sound_time, Frequency::FORTY_EIGHT_KHZ),
            sound,
        )
        .unwrap();
}

fn camera_state(self_video: bool) -> ClientFrame {
    ClientFrame::VoiceState {
        self_mute: false,
        self_deaf: false,
        self_video,
        self_stream: false,
    }
}

fn screen_state() -> ClientFrame {
    ClientFrame::VoiceState {
        self_mute: false,
        self_deaf: false,
        self_video: true,
        self_stream: true,
    }
}

fn watch(user_id: Snowflake, size: VideoTileSize) -> ClientFrame {
    ClientFrame::VoiceVideoWatch {
        cameras: vec![WatchedCamera { user_id, size }],
    }
}

/// Reads `socket` until `user_id`'s voice state shows their camera as `self_video`.
async fn wait_for_camera(socket: &mut ClientSocket, user_id: Snowflake, self_video: bool) {
    while next_voice_state_update(socket, user_id).await.self_video != self_video {}
}

async fn next_layers(socket: &mut ClientSocket) -> Vec<SimulcastLayer> {
    match receive_dispatch(socket, |event| {
        matches!(event, GatewayEvent::VoiceVideoLayers { .. })
    })
    .await
    .1
    {
        GatewayEvent::VoiceVideoLayers { active, .. } => active,
        other => unreachable!("{other:?}"),
    }
}

async fn next_video_refusal(socket: &mut ClientSocket) -> VoiceVideoRefusal {
    match receive_dispatch(socket, |event| {
        matches!(event, GatewayEvent::VoiceVideoRefused { .. })
    })
    .await
    .1
    {
        GatewayEvent::VoiceVideoRefused { reason, .. } => reason,
        other => unreachable!("{other:?}"),
    }
}

async fn camera_slot_of(socket: &mut ClientSocket, camera_id: Snowflake) -> String {
    match receive_dispatch(socket, |event| {
        matches!(event, GatewayEvent::VoiceSlotAssigned { user_id, .. } if *user_id == camera_id)
    })
    .await
    .1
    {
        GatewayEvent::VoiceSlotAssigned { mid, .. } => mid,
        other => unreachable!("{other:?}"),
    }
}

async fn identified_pair(fixture: &Fixture) -> (ClientSocket, ClientSocket) {
    let (owner, _) = identified(fixture.address, fixture.token("owner")).await;
    let (member, _) = identified(fixture.address, fixture.token("member")).await;
    (owner, member)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_watcher_gets_the_layer_of_its_tile_and_switches_at_a_keyframe() {
    let fixture = fixture().await;
    let (mut owner, mut member) = identified_pair(&fixture).await;
    let owner_id = fixture.user_id("owner");
    let owner_bot = join_with_camera(&mut owner, fixture.lounge, 1).await;
    let member_bot = join_with_camera(&mut member, fixture.lounge, 2).await;

    send(&mut owner, &camera_state(true)).await;
    wait_for_camera(&mut member, owner_id, true).await;
    let layers_unwatched = next_layers(&mut owner).await;
    send(&mut member, &watch(owner_id, VideoTileSize::Small)).await;
    let slot = camera_slot_of(&mut member, owner_id).await;
    member_bot.wait_until_receiving(1, "q").await;
    send(&mut member, &watch(owner_id, VideoTileSize::Large)).await;
    let layers_watched_large = next_layers(&mut owner).await;
    member_bot.wait_until_receiving(1, "h").await;
    let small_frames_at_switch = member_bot.received(1, "q");
    tokio::time::sleep(SETTLE_TIME).await;
    let small_frames_after = member_bot.received(1, "q");
    let (medium_frames, own_frames) = (member_bot.received(1, "l"), owner_bot.received(1, "h"));
    drop((owner_bot, member_bot));
    fixture.close().await;

    assert_eq!(layers_unwatched, [SimulcastLayer::Quarter]);
    assert_ne!(slot, "", "the camera got a video slot");
    assert_eq!(
        layers_watched_large,
        [SimulcastLayer::Quarter, SimulcastLayer::High]
    );
    assert_eq!(
        small_frames_after, small_frames_at_switch,
        "after the switch, only the large layer flows"
    );
    assert_eq!(medium_frames, 0, "no tile asked for the medium layer");
    assert_eq!(own_frames, 0, "a camera is never sent back to its owner");
}

/// The layers the camera is told to keep, until only its lowest is left.
async fn layers_until_only_the_lowest(socket: &mut ClientSocket) -> Vec<Vec<SimulcastLayer>> {
    let mut seen = Vec::new();
    loop {
        let layers = next_layers(socket).await;
        let is_lowest_only = layers == [SimulcastLayer::Quarter];
        seen.push(layers);
        if is_lowest_only {
            return seen;
        }
    }
}

/// Waits for `camera_id`'s tile to be paused or to flow again for this session, up to
/// `SLOW_LINK_TIMEOUT`: on a loaded machine the estimate takes longer to fall than the gateway
/// helpers wait for a frame, and nothing else reaches the watcher meanwhile.
async fn next_pause_of(socket: &mut ClientSocket, camera_id: Snowflake) -> bool {
    let deadline = tokio::time::Instant::now() + SLOW_LINK_TIMEOUT;
    loop {
        let message = tokio::time::timeout_at(deadline, socket.next())
            .await
            .expect("the tile of the slow watcher was never paused")
            .expect("socket closed")
            .unwrap();
        let Message::Text(text) = message else {
            continue;
        };
        if let ServerFrame::Dispatch { event, .. } = serde_json::from_str(&text).unwrap()
            && let GatewayEvent::VoiceVideoPaused {
                user_id, is_paused, ..
            } = *event
            && user_id == camera_id
        {
            return is_paused;
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_watcher_on_a_lossy_link_has_its_tile_paused() {
    let fixture = fixture().await;
    let (mut owner, mut member) = identified_pair(&fixture).await;
    let owner_id = fixture.user_id("owner");
    // Frames of a real camera's size: a congested link shows below what its tiles receive.
    let _owner_bot = join_camera_bot(
        &mut owner,
        fixture.lounge,
        1,
        CAMERA_LIKE_FRAMES,
        false,
        BotLink::Steady,
        BotCodecs::Vp8,
    )
    .await;
    let _member_bot = join_camera_bot(
        &mut member,
        fixture.lounge,
        2,
        TINY_FRAMES,
        false,
        BotLink::Slow,
        BotCodecs::Vp8,
    )
    .await;

    send(&mut owner, &camera_state(true)).await;
    wait_for_camera(&mut member, owner_id, true).await;
    let layers_unwatched = next_layers(&mut owner).await;
    send(&mut member, &watch(owner_id, VideoTileSize::Large)).await;
    let is_paused = next_pause_of(&mut member, owner_id).await;
    // Already sent before the pause: read in order.
    let layers_while_slowing = layers_until_only_the_lowest(&mut owner).await;
    fixture.close().await;

    assert_eq!(layers_unwatched, [SimulcastLayer::Quarter]);
    assert!(is_paused);
    assert_eq!(
        layers_while_slowing.first().map(Vec::as_slice),
        Some([SimulcastLayer::Quarter, SimulcastLayer::High].as_slice()),
        "the large tile first gets the large layer"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_camera_needs_stream_and_video_lines_and_stops_when_stream_is_taken_away() {
    let fixture = fixture().await;
    let (mut owner, mut member) = identified_pair(&fixture).await;
    let (mut muted, _) = identified(fixture.address, fixture.token("muted")).await;
    let member_id = fixture.user_id("member");
    let owner_bot = join_with_camera(&mut owner, fixture.lounge, 1).await;
    let member_bot = join_with_camera(&mut member, fixture.lounge, 2).await;
    // An audio-only offer, as from a client without video.
    join(&mut muted, fixture.lounge, &pending_bot().offer).await;

    send(&mut muted, &camera_state(true)).await;
    let without_video_lines = next_video_refusal(&mut muted).await;
    send(&mut member, &camera_state(true)).await;
    wait_for_camera(&mut owner, member_id, true).await;
    send(&mut owner, &watch(member_id, VideoTileSize::Medium)).await;
    owner_bot.wait_until_receiving(2, "l").await;
    let layers_while_on = next_layers(&mut member).await;
    fixture.deny_in_lounge("member", Permissions::STREAM).await;
    wait_for_camera(&mut owner, member_id, false).await;
    // The media loop turned the camera off when it reports no layers; then only frames already
    // in flight may still arrive.
    while !next_layers(&mut member).await.is_empty() {}
    tokio::time::sleep(SETTLE_TIME).await;
    let frames_when_stopped = owner_bot.received(2, "l");
    tokio::time::sleep(SETTLE_TIME).await;
    let frames_later = owner_bot.received(2, "l");
    send(&mut member, &camera_state(true)).await;
    let without_stream = next_video_refusal(&mut member).await;
    drop((owner_bot, member_bot));
    fixture.close().await;

    assert_eq!(without_video_lines, VoiceVideoRefusal::VideoUnavailable);
    assert_eq!(layers_while_on, [SimulcastLayer::Quarter]);
    assert_eq!(
        frames_later, frames_when_stopped,
        "nothing flows without STREAM"
    );
    assert_eq!(without_stream, VoiceVideoRefusal::MissingPermissions);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_camera_replacing_another_in_the_tiles_takes_its_slot_and_the_first_stops() {
    let fixture = fixture().await;
    let (mut owner, mut member) = identified_pair(&fixture).await;
    let (mut muted, _) = identified(fixture.address, fixture.token("muted")).await;
    let (owner_id, member_id) = (fixture.user_id("owner"), fixture.user_id("member"));
    let owner_bot = join_with_camera(&mut owner, fixture.lounge, 1).await;
    let member_bot = join_with_camera(&mut member, fixture.lounge, 2).await;
    let watcher_bot = join_with_camera(&mut muted, fixture.lounge, 3).await;
    send(&mut owner, &camera_state(true)).await;
    send(&mut member, &camera_state(true)).await;
    // Read together: waiting for one camera skips the other's event.
    let mut cameras_seen_on = HashSet::new();
    while cameras_seen_on.len() < 2 {
        if let GatewayEvent::VoiceStateUpdate { voice_state } =
            receive_dispatch(&mut muted, |event| {
                matches!(event, GatewayEvent::VoiceStateUpdate { voice_state } if voice_state.self_video)
            })
            .await
            .1
        {
            cameras_seen_on.insert(voice_state.user_id);
        }
    }

    send(&mut muted, &watch(owner_id, VideoTileSize::Small)).await;
    let owner_slot = camera_slot_of(&mut muted, owner_id).await;
    watcher_bot.wait_until_receiving(1, "q").await;
    send(&mut muted, &watch(member_id, VideoTileSize::Small)).await;
    let member_slot = camera_slot_of(&mut muted, member_id).await;
    watcher_bot.wait_until_receiving(2, "q").await;
    // The owner's camera is no longer watched once the member's frames arrive on its slot.
    tokio::time::sleep(SETTLE_TIME).await;
    let owner_frames_after_switch = watcher_bot.received(1, "q");
    tokio::time::sleep(SETTLE_TIME).await;
    let owner_frames_later = watcher_bot.received(1, "q");
    drop((owner_bot, member_bot, watcher_bot));
    fixture.close().await;

    assert_eq!(member_slot, owner_slot, "the freed slot is given again");
    assert_eq!(owner_frames_later, owner_frames_after_switch);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_layer_sent_far_above_its_bit_rate_reaches_watchers_only_up_to_its_budget() {
    // About twice and a half the bytes per second `q` may send, at the bots' frame rate.
    const OVERSIZED_FRAME_BYTES: u32 = 6_000;
    let fixture = fixture().await;
    let (mut owner, mut member) = identified_pair(&fixture).await;
    let owner_id = fixture.user_id("owner");
    let owner_bot = join_with_camera_sending(
        &mut owner,
        fixture.lounge,
        1,
        OVERSIZED_FRAME_BYTES as usize,
    )
    .await;
    let member_bot = join_with_camera(&mut member, fixture.lounge, 2).await;
    // The budget starts with the camera's first frame, after this.
    let started = Instant::now();
    send(&mut owner, &camera_state(true)).await;
    wait_for_camera(&mut member, owner_id, true).await;
    send(&mut member, &watch(owner_id, VideoTileSize::Small)).await;
    member_bot.wait_until_receiving(1, "q").await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    let received = member_bot.received(1, "q");
    let elapsed = started.elapsed();
    drop((owner_bot, member_bot));
    fixture.close().await;

    // Never more than a second's worth to start, plus the refill since the camera joined.
    let budget = f64::from(maximum_bytes_per_second_of(SimulcastLayer::Quarter));
    let allowed_bytes = elapsed.as_secs_f64().mul_add(budget, budget);
    assert!(
        f64::from(received * OVERSIZED_FRAME_BYTES) <= allowed_bytes,
        "{received} frames in {elapsed:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_camera_the_media_loop_found_silent_shows_off_and_is_turned_off_there_too() {
    let fixture = fixture().await;
    let (mut owner, mut member) = identified_pair(&fixture).await;
    let owner_id = fixture.user_id("owner");
    let owner_bot = join_with_camera(&mut owner, fixture.lounge, 1).await;
    let member_bot = join_with_camera(&mut member, fixture.lounge, 2).await;
    send(&mut owner, &camera_state(true)).await;
    wait_for_camera(&mut member, owner_id, true).await;
    let shared = &fixture.state.voice.shared;
    let connection_id = shared.participants.lock().await[&owner_id].connection_id;
    // As if the camera had turned on again in the media loop meanwhile: the service's answer
    // must turn it off there too.
    shared
        .apply_media_event(MediaEvent::CameraSilent {
            user_id: owner_id,
            connection_id,
        })
        .await;
    wait_for_camera(&mut member, owner_id, false).await;
    while !next_layers(&mut owner).await.is_empty() {}
    let is_on_for_the_service = shared.participants.lock().await[&owner_id]
        .self_state
        .video
        .is_some();
    drop((owner_bot, member_bot));
    fixture.close().await;

    assert!(
        !is_on_for_the_service,
        "and the media loop reported no layers: off there too"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_screen_replaces_the_camera_on_its_path_and_watchers_follow_at_a_keyframe() {
    let fixture = fixture().await;
    let (mut owner, mut member) = identified_pair(&fixture).await;
    let owner_id = fixture.user_id("owner");
    let owner_bot = join_with_camera(&mut owner, fixture.lounge, 1).await;
    let member_bot = join_with_camera(&mut member, fixture.lounge, 2).await;
    send(&mut owner, &camera_state(true)).await;
    wait_for_camera(&mut member, owner_id, true).await;
    send(&mut member, &watch(owner_id, VideoTileSize::Large)).await;
    member_bot.wait_until_receiving(1, "h").await;

    send(&mut owner, &screen_state()).await;
    let sharing = loop {
        let state = next_voice_state_update(&mut member, owner_id).await;
        if state.self_stream {
            break state;
        }
    };
    // Off, then on again with the screen: watchers wait for its first keyframe.
    while !next_layers(&mut owner).await.is_empty() {}
    let layers_of_the_screen = next_layers(&mut owner).await;
    let frames_before_the_screen = member_bot.received(1, "h");
    let deadline = Instant::now() + HEARING_TIMEOUT;
    while member_bot.received(1, "h") == frames_before_the_screen {
        assert!(
            Instant::now() < deadline,
            "the screen never reached the watcher"
        );
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    drop((owner_bot, member_bot));
    fixture.close().await;

    assert!(!sharing.self_video, "a screen is not a camera: {sharing:?}");
    assert_eq!(
        layers_of_the_screen,
        [SimulcastLayer::Quarter, SimulcastLayer::High]
    );
}

impl CameraBot {
    /// Waits until more than `already_heard` sound frames of the screen `marker` arrived.
    async fn wait_until_hearing(&self, marker: u8, already_heard: u32) {
        let deadline = Instant::now() + HEARING_TIMEOUT;
        while self.heard(marker) <= already_heard {
            assert!(
                Instant::now() < deadline,
                "the screen's sound never arrived"
            );
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
    }

    /// Whether the sound of the screen `marker` stopped arriving, once what was in flight landed.
    async fn has_stopped_hearing(&self, marker: u8) -> bool {
        tokio::time::sleep(SETTLE_TIME).await;
        let heard = self.heard(marker);
        tokio::time::sleep(SETTLE_TIME).await;
        self.heard(marker) == heard
    }
}

fn deafened(self_deaf: bool) -> ClientFrame {
    ClientFrame::VoiceState {
        self_mute: false,
        self_deaf,
        self_video: false,
        self_stream: false,
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_shared_screen_is_heard_only_by_its_watchers_and_only_while_shared() {
    let fixture = fixture().await;
    let (mut owner, mut member) = identified_pair(&fixture).await;
    let owner_id = fixture.user_id("owner");
    let owner_bot = join_with_screen_sound(&mut owner, fixture.lounge, 1).await;
    let member_bot = join_with_screen_sound(&mut member, fixture.lounge, 2).await;
    send(&mut owner, &screen_state()).await;
    while !next_voice_state_update(&mut member, owner_id)
        .await
        .self_stream
    {}
    tokio::time::sleep(SETTLE_TIME).await;
    let heard_before_watching = member_bot.heard(1);

    send(&mut member, &watch(owner_id, VideoTileSize::Large)).await;
    let video_slot = camera_slot_of(&mut member, owner_id).await;
    let sound_slot = camera_slot_of(&mut member, owner_id).await;
    member_bot.wait_until_hearing(1, 0).await;

    let no_cameras = ClientFrame::VoiceVideoWatch {
        cameras: Vec::new(),
    };
    send(&mut member, &no_cameras).await;
    let has_stopped_when_closed = member_bot.has_stopped_hearing(1).await;

    // Watching again gives the freed slot back, announced again.
    send(&mut member, &watch(owner_id, VideoTileSize::Large)).await;
    let video_slot_again = camera_slot_of(&mut member, owner_id).await;
    let sound_slot_again = camera_slot_of(&mut member, owner_id).await;
    member_bot.wait_until_hearing(1, member_bot.heard(1)).await;

    send(&mut member, &deafened(true)).await;
    let has_stopped_when_deafened = member_bot.has_stopped_hearing(1).await;
    send(&mut member, &deafened(false)).await;
    member_bot.wait_until_hearing(1, member_bot.heard(1)).await;

    send(&mut owner, &camera_state(false)).await;
    let has_stopped_when_unshared = member_bot.has_stopped_hearing(1).await;
    let owner_heard_itself = owner_bot.heard(1);
    drop((owner_bot, member_bot));
    fixture.close().await;

    assert_eq!(heard_before_watching, 0, "not watching, not heard");
    assert_ne!(video_slot, sound_slot);
    assert!(has_stopped_when_closed, "closed, not heard");
    assert_eq!(
        (video_slot_again, sound_slot_again),
        (video_slot, sound_slot)
    );
    assert!(has_stopped_when_deafened, "deafened, not heard");
    assert!(has_stopped_when_unshared, "no longer shared, not heard");
    assert_eq!(
        owner_heard_itself, 0,
        "a sharer does not hear its own screen back"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_member_without_speak_shares_their_screen_without_its_sound() {
    let fixture = fixture().await;
    let (muted, _) = identified(fixture.address, fixture.token("muted")).await;
    let (mut member, _) = identified(fixture.address, fixture.token("member")).await;
    let mut muted = muted;
    let muted_id = fixture.user_id("muted");
    let muted_bot = join_with_screen_sound(&mut muted, fixture.lounge, 1).await;
    let member_bot = join_with_screen_sound(&mut member, fixture.lounge, 2).await;
    send(&mut muted, &screen_state()).await;
    while !next_voice_state_update(&mut member, muted_id)
        .await
        .self_stream
    {}
    send(&mut member, &watch(muted_id, VideoTileSize::Large)).await;
    member_bot.wait_until_receiving(1, "h").await;
    tokio::time::sleep(SETTLE_TIME).await;
    let heard = member_bot.heard(1);
    drop((muted_bot, member_bot));
    fixture.close().await;

    assert_eq!(heard, 0, "the picture arrives, the sound does not");
}

/// A camera bot with the codecs `codecs`, sending tiny frames on a steady link.
async fn join_with_codecs(
    socket: &mut ClientSocket,
    channel_id: Snowflake,
    marker: u8,
    codecs: BotCodecs,
) -> CameraBot {
    join_camera_bot(
        socket,
        channel_id,
        marker,
        TINY_FRAMES,
        false,
        BotLink::Steady,
        codecs,
    )
    .await
}

/// Reads `socket` until `user_id`'s voice state shows their camera on, and returns its codec.
async fn codec_of_camera_turned_on(
    socket: &mut ClientSocket,
    user_id: Snowflake,
) -> Option<VideoCodec> {
    loop {
        let state = next_voice_state_update(socket, user_id).await;
        if state.self_video {
            return state.video_codec;
        }
    }
}

/// Whether `socket` is given a slot for `camera_id` within `SETTLE_TIME`.
async fn is_slot_given_soon(socket: &mut ClientSocket, camera_id: Snowflake) -> bool {
    let deadline = tokio::time::Instant::now() + SETTLE_TIME;
    while let Ok(Some(Ok(message))) = tokio::time::timeout_at(deadline, socket.next()).await {
        let Message::Text(text) = message else {
            continue;
        };
        if let ServerFrame::Dispatch { event, .. } = serde_json::from_str(&text).unwrap()
            && let GatewayEvent::VoiceSlotAssigned { user_id, .. } = *event
            && user_id == camera_id
        {
            return true;
        }
    }
    false
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_h264_camera_reaches_only_the_watchers_that_decode_h264() {
    let fixture = fixture().await;
    let (mut owner, mut member) = identified_pair(&fixture).await;
    let (owner_id, member_id) = (fixture.user_id("owner"), fixture.user_id("member"));
    let owner_bot = join_with_codecs(&mut owner, fixture.lounge, 1, BotCodecs::H264).await;
    // A web client from before ADR-0052: VP8 only.
    let vp8_only_bot = join_with_codecs(&mut member, fixture.lounge, 2, BotCodecs::Vp8).await;

    send(&mut owner, &camera_state(true)).await;
    let announced_codec = codec_of_camera_turned_on(&mut member, owner_id).await;
    send(&mut member, &watch(owner_id, VideoTileSize::Small)).await;
    let is_slot_given_without_h264 = is_slot_given_soon(&mut member, owner_id).await;
    let frames_without_h264 = vp8_only_bot.received(1, "q");
    drop(vp8_only_bot);

    // The same person reconnects from a browser that decodes H.264 too.
    let both_bot = join_with_codecs(&mut member, fixture.lounge, 2, BotCodecs::Vp8AndH264).await;
    send(&mut member, &watch(owner_id, VideoTileSize::Small)).await;
    let slot = camera_slot_of(&mut member, owner_id).await;
    both_bot.wait_until_receiving(1, "q").await;

    // Its own camera is VP8, which the H.264-only client cannot decode.
    send(&mut member, &camera_state(true)).await;
    let member_codec = codec_of_camera_turned_on(&mut owner, member_id).await;
    send(&mut owner, &watch(member_id, VideoTileSize::Small)).await;
    let is_slot_given_without_vp8 = is_slot_given_soon(&mut owner, member_id).await;
    let vp8_frames_at_the_h264_client = owner_bot.received(2, "q");
    drop((owner_bot, both_bot));
    fixture.close().await;

    assert_eq!(announced_codec, Some(VideoCodec::H264));
    assert!(
        !is_slot_given_without_h264,
        "a watcher that cannot decode H.264 gets no slot for it"
    );
    assert_eq!(frames_without_h264, 0);
    assert_ne!(slot, "", "a watcher decoding H.264 gets a slot");
    assert_eq!(member_codec, Some(VideoCodec::Vp8), "VP8 whenever offered");
    assert!(!is_slot_given_without_vp8, "nor one that cannot decode VP8");
    assert_eq!(vp8_frames_at_the_h264_client, 0);
}

/// Reads `socket` until `user_id`'s voice state shows their camera on in `codec`.
async fn wait_for_camera_in(socket: &mut ClientSocket, user_id: Snowflake, codec: VideoCodec) {
    loop {
        let state = next_voice_state_update(socket, user_id).await;
        if state.self_video && state.video_codec == Some(codec) {
            return;
        }
    }
}

/// Reads `socket` until `camera_id`'s voice state shows their camera on in `codec`, then for
/// `SETTLE_TIME` more, and tells whether a slot for that camera was given meanwhile: a camera's
/// reconnection gives its watchers their slots before its voice state is sent.
async fn is_slot_given_while_camera_turns_on_in(
    socket: &mut ClientSocket,
    camera_id: Snowflake,
    codec: VideoCodec,
) -> bool {
    let mut is_slot_given = false;
    let mut deadline = tokio::time::Instant::now() + HEARING_TIMEOUT;
    let mut is_camera_on = false;
    while let Ok(Some(Ok(message))) = tokio::time::timeout_at(deadline, socket.next()).await {
        let Message::Text(text) = message else {
            continue;
        };
        let ServerFrame::Dispatch { event, .. } = serde_json::from_str(&text).unwrap() else {
            continue;
        };
        match *event {
            GatewayEvent::VoiceSlotAssigned { user_id, .. } if user_id == camera_id => {
                is_slot_given = true;
            }
            GatewayEvent::VoiceStateUpdate { voice_state }
                if !is_camera_on
                    && voice_state.user_id == camera_id
                    && voice_state.self_video
                    && voice_state.video_codec == Some(codec) =>
            {
                is_camera_on = true;
                deadline = tokio::time::Instant::now() + SETTLE_TIME;
            }
            _ => {}
        }
    }
    assert!(is_camera_on, "the camera never turned on in {codec:?}");
    is_slot_given
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_camera_reconnecting_in_another_codec_loses_and_regains_its_watchers_slots() {
    let fixture = fixture().await;
    let (mut owner, mut member) = identified_pair(&fixture).await;
    let owner_id = fixture.user_id("owner");
    let vp8_camera = join_with_codecs(&mut owner, fixture.lounge, 1, BotCodecs::Vp8).await;
    let vp8_only_watcher = join_with_codecs(&mut member, fixture.lounge, 2, BotCodecs::Vp8).await;
    send(&mut owner, &camera_state(true)).await;
    wait_for_camera_in(&mut member, owner_id, VideoCodec::Vp8).await;
    send(&mut member, &watch(owner_id, VideoTileSize::Small)).await;
    camera_slot_of(&mut member, owner_id).await;
    vp8_only_watcher.wait_until_receiving(1, "q").await;

    // The camera reconnects from a client that sends H.264 only; the watcher keeps its tile.
    drop(vp8_camera);
    let h264_camera = join_with_codecs(&mut owner, fixture.lounge, 1, BotCodecs::H264).await;
    send(&mut owner, &camera_state(true)).await;
    let is_slot_given_for_h264 =
        is_slot_given_while_camera_turns_on_in(&mut member, owner_id, VideoCodec::H264).await;
    let frames_before = vp8_only_watcher.received(1, "q");
    tokio::time::sleep(SETTLE_TIME).await;
    let frames_while_h264 = vp8_only_watcher.received(1, "q") - frames_before;

    // Back on VP8, the watcher's slot returns without it asking again.
    drop(h264_camera);
    let vp8_camera_again = join_with_codecs(&mut owner, fixture.lounge, 1, BotCodecs::Vp8).await;
    send(&mut owner, &camera_state(true)).await;
    let is_slot_given_for_vp8_again =
        is_slot_given_while_camera_turns_on_in(&mut member, owner_id, VideoCodec::Vp8).await;
    let frames_before_vp8_again = vp8_only_watcher.received(1, "q");
    let deadline = tokio::time::Instant::now() + HEARING_TIMEOUT;
    while vp8_only_watcher.received(1, "q") == frames_before_vp8_again
        && tokio::time::Instant::now() < deadline
    {
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    let frames_on_vp8_again = vp8_only_watcher.received(1, "q") - frames_before_vp8_again;
    drop((vp8_camera_again, vp8_only_watcher));
    fixture.close().await;

    assert!(
        !is_slot_given_for_h264,
        "no slot for a codec it cannot decode"
    );
    assert_eq!(frames_while_h264, 0);
    assert!(is_slot_given_for_vp8_again);
    assert!(frames_on_vp8_again > 0, "the camera reaches it again");
}

/// Frames of a large H.264 layer, each split over about ten packets, as a shared screen's.
const SCREEN_LIKE_FRAMES: FrameBytes = FrameBytes {
    quarter: 600,
    low: 2_000,
    high: 12_000,
};
/// Frames of the `h` layer a lossy watcher is counted for: three seconds of video.
const LOSSY_WATCH_FRAMES: u32 = 90;

/// A watcher across the Internet loses a few packets: the server retransmits them when asked
/// (NACK, RTX), so its pictures keep coming whole instead of freezing at the first loss.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_watcher_losing_some_packets_keeps_receiving_whole_frames() {
    let fixture = fixture().await;
    let (mut owner, mut member) = identified_pair(&fixture).await;
    let owner_id = fixture.user_id("owner");
    let owner_bot = join_camera_bot(
        &mut owner,
        fixture.lounge,
        1,
        SCREEN_LIKE_FRAMES,
        false,
        BotLink::Steady,
        BotCodecs::H264,
    )
    .await;
    let member_bot = join_camera_bot(
        &mut member,
        fixture.lounge,
        2,
        TINY_FRAMES,
        false,
        BotLink::Lossy,
        BotCodecs::H264,
    )
    .await;

    send(&mut owner, &camera_state(true)).await;
    wait_for_camera_in(&mut member, owner_id, VideoCodec::H264).await;
    send(&mut member, &watch(owner_id, VideoTileSize::Large)).await;
    member_bot.wait_until_receiving(1, "h").await;
    let (sent_before, received_before) = (owner_bot.sent_high(), member_bot.received(1, "h"));
    // The deadline only keeps a broken test from hanging; frames are counted, not time.
    let deadline = Instant::now() + HEARING_TIMEOUT;
    while owner_bot.sent_high() - sent_before < LOSSY_WATCH_FRAMES {
        assert!(Instant::now() < deadline, "the camera stopped sending");
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    let sent = owner_bot.sent_high() - sent_before;
    let whole_frames = member_bot.received(1, "h") - received_before;
    drop((owner_bot, member_bot));
    fixture.close().await;

    // Without retransmissions a few whole frames come (4 of 90 measured); with them, all but
    // the ones still on their way.
    assert!(
        whole_frames >= sent * 2 / 3,
        "{whole_frames} whole frames of the {sent} sent"
    );
}
