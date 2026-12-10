//! The offline video bench (`examples/video_codec_bench.rs`, `tools/perf/media/README.md`): the
//! desktop's own picture conversions, simulcast VP8 encoder and decoder, exposed to a bench that
//! feeds them reproducible sequences. The desktop never enables the `video-lab` feature.
//!
//! Every type here wraps the engine's own (`SimulcastEncoder`, `Vp8Decoder`, `CapturedFrame`,
//! `I420Picture`): what the bench measures is what a call runs, with the same settings.

use mellow_protocol::SimulcastLayer;

use crate::simulcast::{SimulcastEncoder, VideoSourceKind, layer_size};
use crate::video_frame::{CapturedFrame, CapturedPixelFormat, I420Picture, fit_within};
use crate::vp8::Vp8Decoder;

/// Something in the engine refused a picture or a frame.
#[derive(Debug, thiserror::Error)]
#[error("video lab: {0}")]
pub struct VideoLabError(String);

/// An owned I420 picture (BT.601, limited range, as the engine keeps them).
#[derive(Debug, Clone)]
pub struct LabPicture(I420Picture);

impl LabPicture {
    /// Converts a capture as the engine does (`CapturedFrame::to_i420`): BGRA through the `yuv`
    /// crate, NV12 by de-interleaving, I420 by copying.
    ///
    /// # Errors
    /// When `bytes` does not match the size and format.
    pub fn from_capture(
        width: u32,
        height: u32,
        format: CapturedPixelFormat,
        bytes: Vec<u8>,
    ) -> Result<Self, VideoLabError> {
        CapturedFrame {
            width,
            height,
            format,
            bytes,
        }
        .to_i420()
        .map(Self)
        .ok_or_else(|| VideoLabError("the capture does not match its size".into()))
    }

    #[must_use]
    pub fn width(&self) -> u32 {
        self.0.view().width()
    }

    #[must_use]
    pub fn height(&self) -> u32 {
        self.0.view().height()
    }

    /// Luma, blue chroma, red chroma, packed (strides equal widths).
    #[must_use]
    pub fn planes(&self) -> (&[u8], &[u8], &[u8]) {
        let view = self.0.view();
        (view.luma(), view.blue_chroma(), view.red_chroma())
    }

    /// Packed NV12, as Windows' GPU video processor hands a shared screen over.
    #[must_use]
    pub fn to_nv12(&self) -> Vec<u8> {
        self.0.view().to_nv12()
    }

    /// Packed BGRA, as the receiver converts a decoded picture for the interface.
    #[must_use]
    pub fn to_bgra(&self) -> Option<Vec<u8>> {
        self.0.view().to_bgra()
    }

    /// The engine's box-filter shrink (`I420View::scaled`).
    #[must_use]
    pub fn scaled(&self, width: u32, height: u32) -> Self {
        Self(self.0.view().scaled(width, height))
    }
}

/// The size of `layer` for a source of `source_size`, as the encoder fits and shrinks it.
#[must_use]
pub fn layer_picture_size(
    kind: VideoSourceKind,
    source_size: (u32, u32),
    layer: SimulcastLayer,
) -> (u32, u32) {
    let top = fit_within(source_size, kind.top_size());
    layer_size(top, layer)
}

/// The bit rate the engine asks of `layer` for `kind`.
#[must_use]
pub fn layer_bits_per_second(kind: VideoSourceKind, layer: SimulcastLayer) -> u32 {
    kind.bits_per_second(layer)
}

/// One layer's encoded frame.
#[derive(Debug, Clone)]
pub struct LabEncodedFrame {
    pub layer: SimulcastLayer,
    pub bytes: Vec<u8>,
    pub is_keyframe: bool,
}

/// The engine's three-layer VP8 encoder (`SimulcastEncoder`), every layer active as at the start
/// of a call.
#[derive(Debug)]
pub struct LabSimulcastEncoder(SimulcastEncoder);

impl LabSimulcastEncoder {
    #[must_use]
    pub fn new(kind: VideoSourceKind) -> Self {
        Self(SimulcastEncoder::new(kind))
    }

    /// Only these layers are encoded from now on, as when the server pauses the others.
    pub fn set_active_layers(&mut self, layers: &[SimulcastLayer]) {
        self.0.set_active_layers(layers);
    }

    /// `None` asks every layer, as a keyframe request without a RID does.
    pub fn request_keyframe(&mut self, layer: Option<SimulcastLayer>) {
        self.0.request_keyframe(layer);
    }

    /// Encodes `picture` at `rtp_time` (90 kHz) on every active layer; layers whose rate control
    /// dropped the frame are absent.
    ///
    /// # Errors
    /// When libvpx refuses the settings or the picture.
    pub fn encode(
        &mut self,
        picture: &LabPicture,
        rtp_time: u64,
    ) -> Result<Vec<LabEncodedFrame>, VideoLabError> {
        let frames = self
            .0
            .encode(picture.0.view(), rtp_time)
            .map_err(|error| VideoLabError(error.to_string()))?;
        Ok(frames
            .into_iter()
            .map(|frame| LabEncodedFrame {
                layer: frame.layer,
                bytes: frame.bytes,
                is_keyframe: frame.is_keyframe,
            })
            .collect())
    }
}

/// The engine's VP8 decoder, with the receiver's thread count.
#[derive(Debug)]
pub struct LabVp8Decoder(Vp8Decoder);

impl LabVp8Decoder {
    /// # Errors
    /// When libvpx cannot start a decoder.
    pub fn new(threads: u32) -> Result<Self, VideoLabError> {
        Vp8Decoder::new(threads)
            .map(Self)
            .map_err(|error| VideoLabError(error.to_string()))
    }

    /// Decodes `frame` and hands the picture to `read` while it is valid (no copy unless `read`
    /// makes one); `Ok(None)` when the frame shows nothing.
    ///
    /// # Errors
    /// When the frame is corrupt.
    pub fn decode<R>(
        &mut self,
        frame: &[u8],
        read: impl FnOnce(LabDecodedView<'_>) -> R,
    ) -> Result<Option<R>, VideoLabError> {
        let picture = self
            .0
            .decode(frame)
            .map_err(|error| VideoLabError(error.to_string()))?;
        Ok(picture.map(|view| read(LabDecodedView(view))))
    }
}

/// A decoded picture, valid until the decoder's next frame.
#[derive(Debug, Clone, Copy)]
pub struct LabDecodedView<'a>(crate::video_frame::I420View<'a>);

impl LabDecodedView<'_> {
    /// An owned copy, packed.
    #[must_use]
    pub fn to_picture(&self) -> LabPicture {
        let view = self.0;
        LabPicture(view.scaled(view.width(), view.height()))
    }
}

/// CPU time used by the whole process so far (every thread, user and kernel), or `None` where
/// the bench does not read it (macOS). Windows counts in scheduler ticks: sum many calls.
#[must_use]
pub fn process_cpu_time() -> Option<std::time::Duration> {
    process_cpu_time_on_this_system()
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn process_cpu_time_on_this_system() -> Option<std::time::Duration> {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let (mut creation, mut exit, mut kernel, mut user) = (
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
    );
    // SAFETY: the pseudo-handle of the current process needs no closing; the out pointers are
    // valid for the call.
    unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &raw mut creation,
            &raw mut exit,
            &raw mut kernel,
            &raw mut user,
        )
    }
    .ok()?;
    let hundred_nanoseconds =
        |time: FILETIME| (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
    Some(std::time::Duration::from_nanos(
        (hundred_nanoseconds(kernel) + hundred_nanoseconds(user)) * 100,
    ))
}

#[cfg(target_os = "linux")]
#[allow(unsafe_code)]
fn process_cpu_time_on_this_system() -> Option<std::time::Duration> {
    let mut time = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: `time` is a valid out pointer for the call.
    let code = unsafe { libc::clock_gettime(libc::CLOCK_PROCESS_CPUTIME_ID, &raw mut time) };
    (code == 0).then(|| {
        std::time::Duration::new(
            u64::try_from(time.tv_sec).unwrap_or(0),
            u32::try_from(time.tv_nsec).unwrap_or(0),
        )
    })
}

#[cfg(not(any(windows, target_os = "linux")))]
fn process_cpu_time_on_this_system() -> Option<std::time::Duration> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::simulcast::ScreenShareQuality;

    #[test]
    fn a_lab_picture_survives_the_engine_s_round_trip() {
        let (width, height) = (64, 36);
        let bgra = vec![200; 64 * 36 * 4];
        let picture =
            LabPicture::from_capture(width, height, CapturedPixelFormat::Bgra, bgra).unwrap();
        let mut encoder = LabSimulcastEncoder::new(VideoSourceKind::Camera);
        encoder.set_active_layers(&[SimulcastLayer::High]);
        let frames = encoder.encode(&picture, 0).unwrap();
        assert_eq!(frames.len(), 1);
        assert!(frames[0].is_keyframe);
        let mut decoder = LabVp8Decoder::new(1).unwrap();
        let shown = decoder
            .decode(&frames[0].bytes, |view| view.to_picture())
            .unwrap()
            .unwrap();
        assert_eq!((shown.width(), shown.height()), (width, height));
        assert_eq!(
            layer_picture_size(
                VideoSourceKind::Screen(ScreenShareQuality::Highest),
                (3_840, 2_160),
                SimulcastLayer::Quarter
            ),
            (640, 360)
        );
    }
}
