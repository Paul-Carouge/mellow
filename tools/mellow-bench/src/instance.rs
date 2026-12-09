//! The seeded instance (accounts, guilds, channels) saved by `seed`, and HTTP calls made as one
//! of its users, each from its own loopback source address so per-address limits behave as with
//! real people.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, bail};
use reqwest::header::{ACCEPT_ENCODING, CONTENT_ENCODING, HeaderMap};
use reqwest::{Method, StatusCode};
use serde::{Deserialize, Serialize};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(60);
/// Users of one second octet; addresses run 127.77.0.1 to 127.77.255.250, then 127.78.x.y.
const USERS_PER_THIRD_OCTET: usize = 250;
const USERS_PER_SECOND_OCTET: usize = USERS_PER_THIRD_OCTET * 256;
const FIRST_SECOND_OCTET: usize = 77;
/// What browsers send; the server only answers gzip of these.
pub const BROWSER_ACCEPT_ENCODING: &str = "gzip, deflate, br, zstd";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SeededInstance {
    pub base_url: String,
    pub password: String,
    pub users: Vec<SeededUser>,
    /// User 0 owns it; every other user is a member.
    pub main_guild_id: String,
    pub main_channel_ids: Vec<String>,
    /// The other guilds user 0 owns (alone), so its `READY` is the heavy case.
    pub heavy_user_guild_ids: Vec<String>,
    /// A word about a quarter of the messages contain, for search.
    pub search_term: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SeededUser {
    pub id: String,
    pub name: String,
    pub token: String,
}

impl SeededInstance {
    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("cannot read {}; run `seed` first", path.display()))?;
        serde_json::from_str(&text)
            .with_context(|| format!("{} is not a seed state", path.display()))
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        std::fs::write(path, serde_json::to_string_pretty(self)?)
            .with_context(|| format!("cannot write {}", path.display()))
    }

    pub fn user(&self, index: usize) -> Result<&SeededUser> {
        self.users
            .get(index)
            .with_context(|| format!("user {index} does not exist: {} seeded", self.users.len()))
    }

    /// `host:port` of the instance, for raw sockets.
    pub fn socket_address(&self) -> Result<SocketAddr> {
        socket_address_of(&self.base_url)
    }
}

pub fn socket_address_of(base_url: &str) -> Result<SocketAddr> {
    let authority = base_url
        .strip_prefix("http://")
        .context("only plain http:// on loopback is benchmarked")?
        .trim_end_matches('/');
    authority
        .parse()
        .with_context(|| format!("{authority} is not an IP address and port"))
}

/// The loopback address user `index` sends from (Linux routes all of 127/8 to `lo`).
pub fn source_address_for_user(index: usize) -> Ipv4Addr {
    let second_octet = FIRST_SECOND_OCTET + index / USERS_PER_SECOND_OCTET;
    let third_octet = (index % USERS_PER_SECOND_OCTET) / USERS_PER_THIRD_OCTET;
    let fourth_octet = index % USERS_PER_THIRD_OCTET + 1;
    Ipv4Addr::new(
        127,
        u8::try_from(second_octet).unwrap_or(u8::MAX),
        u8::try_from(third_octet).unwrap_or(u8::MAX),
        u8::try_from(fourth_octet).unwrap_or(u8::MAX),
    )
}

/// One HTTP/1.1 client per simulated device: its own source address and connection.
#[derive(Debug, Clone)]
pub struct UserClient {
    http: reqwest::Client,
    base_url: String,
    token: Option<String>,
}

#[derive(Debug)]
pub struct HttpExchange {
    pub status: StatusCode,
    pub body: Vec<u8>,
    pub content_encoding: Option<String>,
    /// Status line, headers and body as HTTP/1.1 frames them (no TCP/IP overhead).
    pub response_wire_bytes: usize,
    /// Request line, the headers this client sends and the body (a browser adds about 500 B of
    /// its own headers and its cookie).
    pub request_wire_bytes: usize,
    pub latency: Duration,
}

impl HttpExchange {
    pub fn json<T: serde::de::DeserializeOwned>(&self) -> Result<T> {
        if !self.status.is_success() {
            bail!(
                "HTTP {}: {}",
                self.status,
                String::from_utf8_lossy(&self.body)
            );
        }
        serde_json::from_slice(&self.body).context("unexpected JSON answer")
    }
}

impl UserClient {
    pub fn new(base_url: &str, user_index: usize, token: Option<String>) -> Result<Self> {
        let http = reqwest::Client::builder()
            .local_address(IpAddr::V4(source_address_for_user(user_index)))
            .no_proxy()
            // Bodies are counted as they crossed the wire, even if another crate of the workspace
            // turns reqwest's `gzip` feature on (features unify).
            .no_gzip()
            .timeout(REQUEST_TIMEOUT)
            .tcp_nodelay(true)
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        Ok(Self {
            http,
            base_url: base_url.trim_end_matches('/').to_owned(),
            token,
        })
    }

    pub fn for_seeded_user(instance: &SeededInstance, user_index: usize) -> Result<Self> {
        let user = instance.user(user_index)?;
        Self::new(&instance.base_url, user_index, Some(user.token.clone()))
    }

    /// One request; `accept_encoding` as a browser or the desktop client would send it (the
    /// desktop asks for gzip since 2026-12-10; `None` measures older clients). The body is read
    /// whole and never decompressed: its length is what crossed the wire.
    pub async fn exchange(
        &self,
        method: Method,
        path: &str,
        json_body: Option<&serde_json::Value>,
        accept_encoding: Option<&str>,
    ) -> Result<HttpExchange> {
        let mut builder = self
            .http
            .request(method, format!("{}/api/v1/{path}", self.base_url));
        if let Some(token) = &self.token {
            builder = builder.bearer_auth(token);
        }
        if let Some(encodings) = accept_encoding {
            builder = builder.header(ACCEPT_ENCODING, encodings);
        }
        if let Some(body) = json_body {
            builder = builder.json(body);
        }
        let request = builder.build()?;
        let request_wire_bytes = request_wire_bytes(&request);
        let started_at = Instant::now();
        let response = self.http.execute(request).await?;
        let status = response.status();
        let response_header_bytes = header_block_bytes(response.headers())
            + "HTTP/1.1 200 \r\n".len()
            + status.canonical_reason().unwrap_or("").len();
        let content_encoding = response
            .headers()
            .get(CONTENT_ENCODING)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        let body = response.bytes().await?.to_vec();
        Ok(HttpExchange {
            status,
            response_wire_bytes: response_header_bytes + body.len(),
            body,
            content_encoding,
            request_wire_bytes,
            latency: started_at.elapsed(),
        })
    }

    /// `exchange` that retries a rate-limited answer (429) after a pause, for seeding.
    pub async fn exchange_retrying_rate_limits(
        &self,
        method: Method,
        path: &str,
        json_body: Option<&serde_json::Value>,
    ) -> Result<HttpExchange> {
        const MAXIMUM_ATTEMPTS: u32 = 40;
        const PAUSE_AFTER_RATE_LIMIT: Duration = Duration::from_secs(2);
        for _ in 0..MAXIMUM_ATTEMPTS {
            let exchange = self.exchange(method.clone(), path, json_body, None).await?;
            if exchange.status != StatusCode::TOO_MANY_REQUESTS {
                return Ok(exchange);
            }
            tokio::time::sleep(PAUSE_AFTER_RATE_LIMIT).await;
        }
        bail!("{method} {path} still rate limited after {MAXIMUM_ATTEMPTS} attempts")
    }
}

/// Opens every client's connection (one `GET /users/@me` each) before a measured window: WSL 2
/// sets up only about 90 loopback connections per second when each binds its own source address
/// (`tools/mellow-bench/README.md`), which the window would otherwise measure instead of the server.
pub async fn open_connections(clients: &[UserClient]) -> Result<()> {
    const CONCURRENT_OPENINGS: usize = 16;
    let mut openings = tokio::task::JoinSet::new();
    for client in clients {
        if openings.len() >= CONCURRENT_OPENINGS
            && let Some(opened) = openings.join_next().await
        {
            opened??;
        }
        let client = client.clone();
        openings.spawn(async move {
            client
                .exchange(Method::GET, "users/@me", None, None)
                .await
                .map(|_| ())
        });
    }
    while let Some(opened) = openings.join_next().await {
        opened??;
    }
    Ok(())
}

fn header_block_bytes(headers: &HeaderMap) -> usize {
    // `name: value\r\n` per header, then the empty line.
    headers
        .iter()
        .map(|(name, value)| name.as_str().len() + 2 + value.len() + 2)
        .sum::<usize>()
        + 2
}

fn request_wire_bytes(request: &reqwest::Request) -> usize {
    let url = request.url();
    let target_length = url.path().len() + url.query().map_or(0, |query| query.len() + 1);
    let body_length = request
        .body()
        .and_then(reqwest::Body::as_bytes)
        .map_or(0, <[u8]>::len);
    let host_header_bytes = "host: ".len() + url.authority().len() + 2;
    let content_length_header_bytes = if body_length > 0 {
        "content-length: \r\n".len() + body_length.to_string().len()
    } else {
        0
    };
    // `METHOD target HTTP/1.1\r\n`, then reqwest's headers (accept, host, content-length).
    request.method().as_str().len()
        + 1
        + target_length
        + " HTTP/1.1\r\n".len()
        + header_block_bytes(request.headers())
        + "accept: */*\r\n".len()
        + host_header_bytes
        + content_length_header_bytes
        + body_length
}

/// gzip of `bytes` at `level` (1 fastest, 6 the usual default): what an HTTP answer would weigh.
pub fn gzip_length(bytes: &[u8], level: u32) -> usize {
    use std::io::Write as _;
    let mut encoder = flate2::write::GzEncoder::new(
        Vec::with_capacity(bytes.len() / 4),
        flate2::Compression::new(level),
    );
    encoder
        .write_all(bytes)
        .and_then(|()| encoder.finish())
        .map_or(0, |compressed| compressed.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_user_gets_a_distinct_loopback_address() {
        assert_eq!(source_address_for_user(0), Ipv4Addr::new(127, 77, 0, 1));
        assert_eq!(source_address_for_user(249), Ipv4Addr::new(127, 77, 0, 250));
        assert_eq!(source_address_for_user(250), Ipv4Addr::new(127, 77, 1, 1));
        let addresses: std::collections::HashSet<_> =
            (0..2_000).map(source_address_for_user).collect();
        assert_eq!(addresses.len(), 2_000);
    }

    #[test]
    fn only_plain_http_addresses_are_accepted() {
        assert_eq!(
            socket_address_of("http://127.0.0.1:18090/").unwrap(),
            "127.0.0.1:18090".parse().unwrap()
        );
        assert!(socket_address_of("https://mellow.example").is_err());
    }
}
