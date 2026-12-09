//! Mellow's own copy of yt-dlp (ADR-0067), for readers who have not installed it: without it,
//! YouTube serves the built-in extractor about the first megabyte of a track and the video stops
//! after a second. The official standalone build is downloaded once, on the first play, from
//! yt-dlp's latest GitHub release, checked against that release's `SHA2-256SUMS`, and kept in
//! Mellow's local data folder (`<local data>/mellow/tools`). It is the only file this writes:
//! videos are streamed, never saved. Once a day at most, before a play, yt-dlp updates itself
//! (`-U`, its own checked update). Nothing is downloaded when yt-dlp is installed on the system.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, SystemTime};

use sha2::{Digest as _, Sha256};
use tokio::sync::Mutex;

/// The release assets: the standalone build for this system, and the checksums of them all.
const RELEASE_URL: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/";
const CHECKSUMS: &str = "SHA2-256SUMS";
const ASSET: Option<&str> = if cfg!(all(windows, target_arch = "x86_64")) {
    Some("yt-dlp.exe")
} else if cfg!(all(windows, target_arch = "aarch64")) {
    Some("yt-dlp_arm64.exe")
} else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
    Some("yt-dlp_linux")
} else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
    Some("yt-dlp_linux_aarch64")
} else {
    None
};
/// The copy's name on disk.
#[cfg(windows)]
const EXECUTABLE: &str = "yt-dlp.exe";
#[cfg(not(windows))]
const EXECUTABLE: &str = "yt-dlp";
/// When the copy last looked for an update (its modification time).
const UPDATE_STAMP: &str = "yt-dlp.checked";
/// yt-dlp publishes often; YouTube changes as often.
const UPDATE_INTERVAL: Duration = Duration::from_hours(24);
/// The build is about 20 MB; anything far larger is not it.
const MAXIMUM_EXECUTABLE_BYTES: usize = 64 * 1024 * 1024;
const MAXIMUM_CHECKSUMS_BYTES: usize = 64 * 1024;
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(120);
const UPDATE_TIMEOUT: Duration = Duration::from_secs(90);
/// Keeps yt-dlp, a console program, from opening a console window over Mellow's.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// One download or update at a time: two plays pressed together wait for the same copy.
static PREPARING: Mutex<()> = Mutex::const_new(());

/// The folder of Mellow's tools, shared by every profile.
fn tools_folder() -> Option<PathBuf> {
    dirs::data_local_dir().map(|folder| folder.join("mellow").join("tools"))
}

/// Mellow's copy, downloaded first when it is not there yet and updated once a day; `None` when
/// it cannot be had (offline, GitHub unreachable, a checksum that does not match).
pub(crate) async fn ready_copy() -> Option<PathBuf> {
    let folder = tools_folder()?;
    let executable = folder.join(EXECUTABLE);
    let _preparing = PREPARING.lock().await;
    if executable.is_file() {
        let stamp = folder.join(UPDATE_STAMP);
        if is_update_due(last_checked(&stamp), SystemTime::now()) {
            update(&executable, &stamp).await;
        }
        return Some(executable);
    }
    match download(&folder, &executable).await {
        Ok(()) => {
            tracing::info!("yt-dlp was downloaded for YouTube videos");
            Some(executable)
        }
        Err(error) => {
            tracing::warn!(%error, "cannot download yt-dlp");
            None
        }
    }
}

fn last_checked(stamp: &Path) -> Option<SystemTime> {
    std::fs::metadata(stamp)
        .and_then(|metadata| metadata.modified())
        .ok()
}

/// Whether the copy should look for an update: never checked, checked a day ago or more, or
/// checked "in the future" (a clock set back).
fn is_update_due(last_checked: Option<SystemTime>, now: SystemTime) -> bool {
    last_checked.is_none_or(|checked| {
        now.duration_since(checked)
            .map_or(true, |elapsed| elapsed >= UPDATE_INTERVAL)
    })
}

/// Lets yt-dlp update itself; the play goes on with whichever copy is there afterwards.
async fn update(executable: &Path, stamp: &Path) {
    // Stamped first: an update that fails is tried again tomorrow, not at every play.
    if let Err(error) = std::fs::write(stamp, b"") {
        tracing::info!(%error, "cannot stamp yt-dlp's update");
    }
    let mut command = tokio::process::Command::new(executable);
    #[cfg(windows)]
    command.creation_flags(CREATE_NO_WINDOW);
    let running = command
        .args(["--ignore-config", "--no-cache-dir", "-U"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .status();
    match tokio::time::timeout(UPDATE_TIMEOUT, running).await {
        Ok(Ok(status)) if status.success() => tracing::info!("yt-dlp looked for an update"),
        Ok(Ok(status)) => tracing::info!(?status, "yt-dlp could not update itself"),
        Ok(Err(error)) => tracing::info!(%error, "cannot start yt-dlp's update"),
        Err(_) => tracing::info!("yt-dlp's update took too long"),
    }
}

#[derive(Debug, thiserror::Error)]
enum DownloadError {
    #[error("yt-dlp publishes no standalone build for this system")]
    NoBuild,
    #[error("no HTTP client")]
    Client,
    #[error("the request failed: {0}")]
    Request(String),
    #[error("the answer is larger than expected")]
    TooLarge,
    #[error("the release lists no checksum for this system's build")]
    NoChecksum,
    #[error("the download does not match the release's checksum")]
    Mismatch,
    #[error("cannot save it: {0}")]
    Save(#[from] std::io::Error),
    #[error("it took too long")]
    TimedOut,
}

async fn download(folder: &Path, executable: &Path) -> Result<(), DownloadError> {
    let asset = ASSET.ok_or(DownloadError::NoBuild)?;
    let client = reqwest::Client::builder()
        .https_only(true)
        .connect_timeout(Duration::from_secs(10))
        .build()
        .map_err(|_| DownloadError::Client)?;
    let fetching = async {
        let checksums = fetch(&client, CHECKSUMS, MAXIMUM_CHECKSUMS_BYTES).await?;
        let expected = checksum_for(&String::from_utf8_lossy(&checksums), asset)
            .ok_or(DownloadError::NoChecksum)?;
        let bytes = fetch(&client, asset, MAXIMUM_EXECUTABLE_BYTES).await?;
        if hexadecimal(&Sha256::digest(&bytes)) != expected {
            return Err(DownloadError::Mismatch);
        }
        Ok(bytes)
    };
    let bytes = tokio::time::timeout(DOWNLOAD_TIMEOUT, fetching)
        .await
        .map_err(|_| DownloadError::TimedOut)??;
    let (folder, executable) = (folder.to_owned(), executable.to_owned());
    tokio::task::spawn_blocking(move || save(&folder, &executable, &bytes))
        .await
        .map_err(|error| DownloadError::Save(std::io::Error::other(error)))??;
    Ok(())
}

/// One release asset, refused past `limit` bytes.
async fn fetch(
    client: &reqwest::Client,
    asset: &str,
    limit: usize,
) -> Result<Vec<u8>, DownloadError> {
    let request_failed =
        |error: reqwest::Error| DownloadError::Request(error.without_url().to_string());
    let mut response = client
        .get(format!("{RELEASE_URL}{asset}"))
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(request_failed)?;
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(request_failed)? {
        if bytes.len() + chunk.len() > limit {
            return Err(DownloadError::TooLarge);
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

/// Written beside its place, then renamed: a copy is either whole or absent.
fn save(folder: &Path, executable: &Path, bytes: &[u8]) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700))?;
    }
    let mut file = tempfile::NamedTempFile::new_in(folder)?;
    std::io::Write::write_all(&mut file, bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        file.as_file()
            .set_permissions(std::fs::Permissions::from_mode(0o700))?;
    }
    file.persist(executable).map_err(|error| error.error)?;
    // Freshly downloaded: no update to look for today.
    std::fs::write(folder.join(UPDATE_STAMP), b"")
}

/// The checksum `SHA2-256SUMS` gives `asset` (`<hex>  <name>` lines), in lower case.
fn checksum_for(checksums: &str, asset: &str) -> Option<String> {
    checksums.lines().find_map(|line| {
        let (hash, name) = line.trim().split_once(char::is_whitespace)?;
        let name = name.trim().trim_start_matches('*');
        let is_hash = hash.len() == 64 && hash.bytes().all(|byte| byte.is_ascii_hexdigit());
        (name == asset && is_hash).then(|| hash.to_ascii_lowercase())
    })
}

fn hexadecimal(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut text, byte| {
        // Writing to a String cannot fail.
        let _ = write!(text, "{byte:02x}");
        text
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUMS: &str = "\
0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef  yt-dlp
AC8ABEF21E2C2A6A341CFF7969B05497AAD40390B22BEB5AB1BD1CDCF8792DF5  yt-dlp.exe
ffff  yt-dlp_linux
1111111111111111111111111111111111111111111111111111111111111111 *yt-dlp_arm64.exe
";

    #[test]
    fn the_checksum_is_read_for_this_asset_only() {
        assert_eq!(
            checksum_for(SUMS, "yt-dlp.exe").as_deref(),
            Some("ac8abef21e2c2a6a341cff7969b05497aad40390b22beb5ab1bd1cdcf8792df5")
        );
        assert_eq!(
            checksum_for(SUMS, "yt-dlp_arm64.exe").as_deref(),
            Some("1111111111111111111111111111111111111111111111111111111111111111")
        );
        // Not a whole SHA-256: refused rather than compared.
        assert_eq!(checksum_for(SUMS, "yt-dlp_linux"), None);
        assert_eq!(checksum_for(SUMS, "yt-dlp_macos"), None);
        // "yt-dlp" is not "yt-dlp.exe".
        assert_eq!(
            checksum_for(SUMS, "yt-dlp").as_deref(),
            Some("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
        );
    }

    #[test]
    fn the_digest_is_written_in_lower_case_hexadecimal() {
        assert_eq!(
            hexadecimal(&Sha256::digest(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn an_update_is_looked_for_once_a_day() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_hours(10 * 24);
        assert!(is_update_due(None, now));
        assert!(!is_update_due(Some(now - Duration::from_hours(1)), now));
        assert!(is_update_due(Some(now - UPDATE_INTERVAL), now));
        // A clock set back since: checked again rather than never.
        assert!(is_update_due(Some(now + Duration::from_secs(60)), now));
    }

    #[test]
    fn a_saved_copy_is_whole_and_stamped() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let tools = folder.path().join("tools");
        let executable = tools.join(EXECUTABLE);
        save(&tools, &executable, b"build").expect("saved");
        assert_eq!(std::fs::read(&executable).expect("read back"), b"build");
        assert!(tools.join(UPDATE_STAMP).is_file());
        // Nothing else is left beside it.
        assert_eq!(std::fs::read_dir(&tools).expect("listed").count(), 2);
    }
}
