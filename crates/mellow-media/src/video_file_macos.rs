//! Video files on macOS through `AVFoundation` (`objc2` bindings, as the camera): an
//! `AVAssetReader` decodes the video track (H.264, HEVC, `ProRes`: whatever `VideoToolbox`
//! decodes) to BGRA already scaled to the shown size, in display order. `AVFoundation` reads
//! assets from files only, so the downloaded bytes go to a private temporary file for as long as
//! the video is open, removed when it closes. A seek starts a new reader at that time, as
//! `AVAssetReader` cannot move once started. The sound is read by the clip player
//! (`clip_decoder::open_mp4_sound_track`).
//!
//! A YouTube picture track streamed over HTTPS (ADR-0063) never goes to disk (ADR-0067), and
//! `AVFoundation` reads no byte stream of Mellow's: Mellow reads the fragmented track itself
//! (`fragmented_mp4`) and `VideoToolbox` decodes its H.264 access units, as for received calls.

use std::fs::OpenOptions;
use std::io::Write as _;
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_av_foundation::{
    AVAssetReader, AVAssetReaderStatus, AVAssetReaderTrackOutput, AVAssetReferenceRestrictions,
    AVAssetTrack, AVMediaTypeVideo, AVURLAsset, AVURLAssetReferenceRestrictionsKey,
};
use objc2_core_media::{
    CMFormatDescription, CMTime, CMTimeRange, CMVideoFormatDescriptionGetDimensions,
    kCMTimePositiveInfinity,
};
use objc2_core_video::{
    CVPixelBufferGetBaseAddress, CVPixelBufferGetBytesPerRow, CVPixelBufferGetHeight,
    CVPixelBufferGetPixelFormatType, CVPixelBufferGetWidth, CVPixelBufferLockBaseAddress,
    CVPixelBufferLockFlags, CVPixelBufferUnlockBaseAddress, kCVPixelBufferHeightKey,
    kCVPixelBufferPixelFormatTypeKey, kCVPixelBufferWidthKey, kCVPixelFormatType_32BGRA,
    kCVReturnSuccess,
};
use objc2_foundation::{NSDictionary, NSNumber, NSString, NSURL};

use crate::clip_decoder::ClipError;
use crate::fragmented_mp4::{DisplayOrderedPictures, PictureTrack};
use crate::h264::H264Decoder;
use crate::remote_file::RemoteFile;
use crate::remote_media::RemoteTrack;
use crate::video_file::{
    MAXIMUM_SHOWN_VIDEO_SIZE, MAXIMUM_SOURCE_PIXELS, TimedPicture, VideoContainer,
    VideoTrackDecoder, quarter_turns_from_counterclockwise_degrees, turned_bgra,
};
use crate::video_frame::{DecodedPixelFormat, DecodedVideoFrame, fit_within};

const BGRA_BYTES_PER_PIXEL: usize = 4;
/// Seek targets are expressed in microseconds.
const SEEK_TIMESCALE: i32 = 1_000_000;
/// Only the owner reads and writes the temporary copy.
const PRIVATE_FILE_MODE: u32 = 0o600;

/// A copy of the downloaded file for `AVFoundation`, removed on drop.
struct TemporaryFile(PathBuf);

impl TemporaryFile {
    fn write(bytes: &[u8]) -> std::io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        // QuickTime's own brand reads as a movie; anything else as MP4.
        let extension = if bytes.get(8..12) == Some(b"qt  ") {
            "mov"
        } else {
            "mp4"
        };
        let path = std::env::temp_dir().join(format!(
            "mellow-video-{}-{}.{extension}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(PRIVATE_FILE_MODE)
            .open(&path)?;
        let file = TemporaryFile(path).keep_open(&mut file, bytes)?;
        Ok(file)
    }

    fn keep_open(self, file: &mut std::fs::File, bytes: &[u8]) -> std::io::Result<Self> {
        // On error `self` drops and removes what was written.
        file.write_all(bytes)?;
        Ok(self)
    }
}

impl Drop for TemporaryFile {
    fn drop(&mut self) {
        if std::fs::remove_file(&self.0).is_err() {
            tracing::warn!("cannot remove a video's temporary copy");
        }
    }
}

/// The asset of the file at `file_url`, reading only the media data inside it: a movie's
/// references to other files (other copies in the temporary directory, the rest of the person's
/// disk, devices) are never followed, where the default forbids only local-to-remote ones. Shared
/// with the video compression, which must not pull other files into an upload.
pub(crate) fn asset_without_references(file_url: &NSURL) -> Retained<AVURLAsset> {
    let restrictions =
        NSNumber::numberWithUnsignedInteger(AVAssetReferenceRestrictions::ForbidAll.0);
    // SAFETY: a static `AVFoundation` key, set for the process.
    let restrictions_key = unsafe { AVURLAssetReferenceRestrictionsKey };
    let restrictions_value: &AnyObject = &restrictions;
    let options = NSDictionary::from_slices(&[restrictions_key], &[restrictions_value]);
    // SAFETY: a file URL and the reference restrictions option, an `NSNumber` as documented.
    unsafe { AVURLAsset::URLAssetWithURL_options(file_url, Some(&options)) }
}

pub(crate) struct AssetVideoTrack {
    track: Retained<AVAssetTrack>,
    asset: Retained<AVURLAsset>,
    reader: Retained<AVAssetReader>,
    output: Retained<AVAssetReaderTrackOutput>,
    duration: Option<Duration>,
    /// The size pictures are decoded at, before turning them upright.
    decoded_size: (u32, u32),
    quarter_turns: u8,
    /// Last, so the file goes after the objects reading it.
    _file: TemporaryFile,
}

// SAFETY: the `AVFoundation` objects are created and used on the decoding thread only (the
// trait asks for `Send` because the decoder is boxed there); `AVAssetReader` and its outputs may
// be used from any one thread at a time.
unsafe impl Send for AssetVideoTrack {}

impl AssetVideoTrack {
    pub(crate) fn open(bytes: std::sync::Arc<[u8]>) -> Result<Self, ClipError> {
        let file = TemporaryFile::write(&bytes).map_err(|error| {
            tracing::warn!(%error, "cannot keep a video's temporary copy");
            ClipError::Unsupported
        })?;
        // `AVFoundation` reads the copy on disk: this reference to the memory goes now.
        drop(bytes);
        let path = NSString::from_str(&file.0.to_string_lossy());
        let asset = asset_without_references(&NSURL::fileURLWithPath(&path));
        // SAFETY: a static `AVFoundation` constant, set for the process.
        let media_type = unsafe { AVMediaTypeVideo }.ok_or(ClipError::Unsupported)?;
        // The synchronous accessor is fine on the decoding thread; it reads the file's header.
        #[allow(deprecated)]
        // SAFETY: a valid asset and media type.
        let track = unsafe { asset.tracksWithMediaType(media_type) }
            .firstObject()
            .ok_or(ClipError::Unsupported)?;
        // SAFETY: a valid track; plain value getters.
        let (natural_size, transform) =
            unsafe { (track.naturalSize(), track.preferredTransform()) };
        let is_within_limit = natural_size.width >= 1.0
            && natural_size.height >= 1.0
            && natural_size.width * natural_size.height
                <= f64::from(u32::try_from(MAXIMUM_SOURCE_PIXELS).unwrap_or(u32::MAX));
        if !is_within_limit || !are_coded_sizes_within_limit(&track) {
            return Err(ClipError::Unsupported);
        }
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        // Checked just above: at least 1 and at most a few thousand pixels a side.
        let source_size = (
            natural_size.width.round() as u32,
            natural_size.height.round() as u32,
        );
        let decoded_size = fit_within(source_size, MAXIMUM_SHOWN_VIDEO_SIZE);
        // A rotation by θ is (cos θ, sin θ, −sin θ, cos θ) in the video's top-down
        // coordinates: clockwise on screen, hence the minus for the counterclockwise helper.
        let clockwise_degrees = transform.b.atan2(transform.a).to_degrees();
        let quarter_turns = quarter_turns_from_counterclockwise_degrees(-clockwise_degrees);
        // SAFETY: a valid asset.
        let duration = seconds(unsafe { asset.duration() });
        let (reader, output) = start_reader(&asset, &track, decoded_size, Duration::ZERO)?;
        Ok(Self {
            track,
            asset,
            reader,
            output,
            duration,
            decoded_size,
            quarter_turns,
            _file: file,
        })
    }
}

/// Whether every size the track's pictures are coded at is within [`MAXIMUM_SOURCE_PIXELS`]:
/// the decoder allocates the coded size, which a header's natural size (scaled by its pixel
/// aspect) can understate.
fn are_coded_sizes_within_limit(track: &AVAssetTrack) -> bool {
    // SAFETY: a valid track; its format descriptions are `CMFormatDescription`s.
    let descriptions = unsafe { track.formatDescriptions() };
    !descriptions.is_empty()
        && descriptions.iter().all(|description| {
            // SAFETY: a CoreMedia format description, toll-free bridged to an object, of a
            // video track.
            let description = unsafe {
                &*std::ptr::from_ref::<AnyObject>(&description).cast::<CMFormatDescription>()
            };
            // SAFETY: a video format description.
            let size = unsafe { CMVideoFormatDescriptionGetDimensions(description) };
            let pixels = i64::from(size.width) * i64::from(size.height);
            pixels > 0 && u64::try_from(pixels).is_ok_and(|pixels| pixels <= MAXIMUM_SOURCE_PIXELS)
        })
}

/// A time in seconds as a duration, when it is a real, non-negative number.
fn seconds(time: CMTime) -> Option<Duration> {
    // SAFETY: a plain conversion of a value.
    let seconds = unsafe { time.seconds() };
    (seconds.is_finite() && seconds >= 0.0).then(|| Duration::from_secs_f64(seconds))
}

fn start_reader(
    asset: &AVURLAsset,
    track: &AVAssetTrack,
    (width, height): (u32, u32),
    from: Duration,
) -> Result<(Retained<AVAssetReader>, Retained<AVAssetReaderTrackOutput>), ClipError> {
    // SAFETY: a valid asset.
    let reader = unsafe { AVAssetReader::assetReaderWithAsset_error(asset) }
        .map_err(|_| ClipError::Corrupt)?;
    // The CoreVideo keys are CFStrings, toll-free bridged to NSString.
    let key = |key: &'static objc2_core_foundation::CFString| -> &'static NSString {
        // SAFETY: the same object viewed as its Foundation type; a constant for the process.
        unsafe { &*std::ptr::from_ref(key).cast::<NSString>() }
    };
    let pixel_format = NSNumber::numberWithUnsignedInt(kCVPixelFormatType_32BGRA);
    let width = NSNumber::numberWithUnsignedInt(width);
    let height = NSNumber::numberWithUnsignedInt(height);
    // SAFETY: CoreVideo constants, valid for the process.
    let keys = unsafe {
        [
            key(kCVPixelBufferPixelFormatTypeKey),
            key(kCVPixelBufferWidthKey),
            key(kCVPixelBufferHeightKey),
        ]
    };
    let values: [&AnyObject; 3] = [&pixel_format, &width, &height];
    let settings = NSDictionary::from_slices(&keys, &values);
    // SAFETY: a track of `asset` and uncompressed BGRA output settings.
    let output = unsafe {
        AVAssetReaderTrackOutput::assetReaderTrackOutputWithTrack_outputSettings(
            track,
            Some(&settings),
        )
    };
    // SAFETY: valid objects; the pictures are read before the next sample is asked for.
    unsafe {
        output.setAlwaysCopiesSampleData(false);
        if !reader.canAddOutput(&output) {
            return Err(ClipError::Unsupported);
        }
        reader.addOutput(&output);
        if !from.is_zero() {
            reader.setTimeRange(CMTimeRange {
                start: CMTime::with_seconds(from.as_secs_f64(), SEEK_TIMESCALE),
                duration: kCMTimePositiveInfinity,
            });
        }
        if !reader.startReading() {
            return Err(ClipError::Unsupported);
        }
    }
    Ok((reader, output))
}

impl VideoTrackDecoder for AssetVideoTrack {
    fn duration(&self) -> Option<Duration> {
        self.duration
    }

    fn next_picture(&mut self) -> Result<Option<TimedPicture>, ClipError> {
        loop {
            // SAFETY: a started reader's output.
            let Some(sample) = (unsafe { self.output.copyNextSampleBuffer() }) else {
                // SAFETY: a valid reader.
                return match unsafe { self.reader.status() } {
                    AVAssetReaderStatus::Completed => Ok(None),
                    // A codec `VideoToolbox` lacks fails the reader at its first sample.
                    _ => Err(ClipError::Unsupported),
                };
            };
            // SAFETY: a valid sample; plain getters.
            let (time, image) =
                unsafe { (sample.presentation_time_stamp(), sample.image_buffer()) };
            // Samples without a picture (an empty edit) are skipped.
            let (Some(time), Some(image)) = (seconds(time), image) else {
                continue;
            };
            let Some(frame) = copy_bgra(&image) else {
                return Err(ClipError::Corrupt);
            };
            return Ok(Some(TimedPicture {
                time,
                frame: turned_bgra(frame, self.quarter_turns),
            }));
        }
    }

    fn seek(&mut self, position: Duration) -> Result<(), ClipError> {
        // SAFETY: a valid reader; cancelling a finished one is harmless.
        unsafe { self.reader.cancelReading() };
        let (reader, output) = start_reader(&self.asset, &self.track, self.decoded_size, position)?;
        self.reader = reader;
        self.output = output;
        Ok(())
    }
}

/// The BGRA picture's rows, packed. `None` for another layout.
fn copy_bgra(image: &objc2_core_video::CVImageBuffer) -> Option<DecodedVideoFrame> {
    if CVPixelBufferGetPixelFormatType(image) != kCVPixelFormatType_32BGRA {
        return None;
    }
    // SAFETY: a valid pixel buffer, unlocked below with the same flags.
    if unsafe { CVPixelBufferLockBaseAddress(image, CVPixelBufferLockFlags::ReadOnly) }
        != kCVReturnSuccess
    {
        return None;
    }
    let width = CVPixelBufferGetWidth(image);
    let height = CVPixelBufferGetHeight(image);
    let stride = CVPixelBufferGetBytesPerRow(image);
    let base = CVPixelBufferGetBaseAddress(image).cast::<u8>();
    let row_bytes = width * BGRA_BYTES_PER_PIXEL;
    let frame = (!base.is_null() && stride >= row_bytes && width > 0 && height > 0)
        .then(|| {
            // SAFETY: the locked buffer holds `height` rows of `stride` bytes, as it reports.
            let rows = unsafe { std::slice::from_raw_parts(base, stride.checked_mul(height)?) };
            let mut pixels = Vec::with_capacity(row_bytes * height);
            for row in rows.chunks(stride) {
                pixels.extend_from_slice(&row[..row_bytes]);
            }
            Some(DecodedVideoFrame {
                width: u32::try_from(width).ok()?,
                height: u32::try_from(height).ok()?,
                format: DecodedPixelFormat::Bgra,
                pixels,
            })
        })
        .flatten();
    // SAFETY: locked above with the same flags.
    unsafe { CVPixelBufferUnlockBaseAddress(image, CVPixelBufferLockFlags::ReadOnly) };
    frame
}

/// A YouTube picture track streamed over HTTPS (ADR-0063): read by `fragmented_mp4`, decoded by
/// `VideoToolbox` (H.264 only, the received calls' size limit), shrunk and turned to BGRA here.
pub(crate) struct StreamedVideoTrack {
    pictures: DisplayOrderedPictures<RemoteFile, DecodedVideoFrame>,
    decoder: H264Decoder,
    /// The time of the last picture given out.
    last_shown: Option<Duration>,
    /// Set by a decoder failure, until a new picture comes: a second failure ends the video.
    is_recovering: bool,
}

// SAFETY: the decoder's `VideoToolbox` session is created and used on the decoding thread only
// (the trait asks for `Send` because the decoder is boxed there); a decompression session may be
// used from any one thread at a time.
unsafe impl Send for StreamedVideoTrack {}

impl StreamedVideoTrack {
    /// Reads the track's header (the movie header and the segment index come first) before the
    /// first picture is asked for.
    pub(crate) fn open_remote(track: &RemoteTrack) -> Result<Self, ClipError> {
        if track.container() != VideoContainer::Mp4 {
            return Err(ClipError::Unsupported);
        }
        let file = RemoteFile::open(track)?;
        let length = file.length();
        let pictures = DisplayOrderedPictures::new(PictureTrack::open(file, length)?);
        let decoder = H264Decoder::new().map_err(|error| {
            tracing::warn!(%error, "videos cannot be decoded");
            ClipError::Unsupported
        })?;
        Ok(Self {
            pictures,
            decoder,
            last_shown: None,
            is_recovering: false,
        })
    }
}

impl VideoTrackDecoder for StreamedVideoTrack {
    fn duration(&self) -> Option<Duration> {
        self.pictures.duration()
    }

    /// A `VideoToolbox` session can break (sleep, a GPU reset): at the first failure the track
    /// starts again at the keyframe before the last picture shown, whose pictures up to it are
    /// skipped; a second failure in a row ends the video.
    fn next_picture(&mut self) -> Result<Option<TimedPicture>, ClipError> {
        loop {
            let mut has_decoder_failed = false;
            let decoder = &mut self.decoder;
            let picture = self.pictures.next_picture(|unit| {
                shown_picture(decoder, unit).inspect_err(|_| has_decoder_failed = true)
            });
            match picture {
                Ok(Some((time, _)))
                    if self.is_recovering && self.last_shown.is_some_and(|shown| time <= shown) => {
                }
                Ok(picture) => {
                    self.is_recovering = false;
                    if let Some((time, _)) = &picture {
                        self.last_shown = Some(*time);
                    }
                    return Ok(picture.map(|(time, frame)| TimedPicture { time, frame }));
                }
                Err(_) if has_decoder_failed && !self.is_recovering => {
                    self.is_recovering = true;
                    self.pictures
                        .seek(self.last_shown.unwrap_or(Duration::ZERO))?;
                }
                Err(error) => return Err(error),
            }
        }
    }

    fn seek(&mut self, position: Duration) -> Result<(), ClipError> {
        self.is_recovering = false;
        self.last_shown = None;
        self.pictures.seek(position)
    }
}

/// The picture of one access unit, within [`MAXIMUM_SHOWN_VIDEO_SIZE`], as BGRA.
fn shown_picture(
    decoder: &mut H264Decoder,
    unit: &[u8],
) -> Result<Option<DecodedVideoFrame>, ClipError> {
    let view = decoder.decode(unit).map_err(|error| {
        tracing::debug!(%error, "a streamed picture could not be decoded");
        ClipError::Corrupt
    })?;
    let Some(view) = view else {
        return Ok(None);
    };
    let size = fit_within((view.width(), view.height()), MAXIMUM_SHOWN_VIDEO_SIZE);
    let pixels = if size == (view.width(), view.height()) {
        view.to_bgra()
    } else {
        view.scaled(size.0, size.1).view().to_bgra()
    }
    .ok_or(ClipError::Corrupt)?;
    Ok(Some(DecodedVideoFrame {
        width: size.0,
        height: size.1,
        format: DecodedPixelFormat::Bgra,
        pixels,
    }))
}
