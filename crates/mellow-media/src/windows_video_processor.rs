//! A shared screen's pictures shrunk and converted on the GPU (Direct3D 11's video processor):
//! `Windows.Graphics.Capture` hands BGRA textures at the display's own size (3840 × 2160 on a
//! 4K screen), and copying those to the CPU before shrinking them cost about 7 ms a picture, and
//! converting them to I420 about 4 ms more (measured on a Ryzen 7 9800X3D, 2026-12-07). The
//! video processor shrinks each picture to the share's size and converts it to NV12 (BT.601,
//! limited range, as the VP8 path converts) in one pass, so only that picture is read back.

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_CPU_ACCESS_READ, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE,
    D3D11_TEX2D_VPIV, D3D11_TEX2D_VPOV, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
    D3D11_USAGE_STAGING, D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE, D3D11_VIDEO_PROCESSOR_CONTENT_DESC,
    D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC, D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC_0,
    D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC, D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC_0,
    D3D11_VIDEO_PROCESSOR_STREAM, D3D11_VIDEO_USAGE_OPTIMAL_QUALITY,
    D3D11_VPIV_DIMENSION_TEXTURE2D, D3D11_VPOV_DIMENSION_TEXTURE2D, ID3D11Device,
    ID3D11DeviceContext, ID3D11Texture2D, ID3D11VideoContext1, ID3D11VideoDevice,
    ID3D11VideoProcessor, ID3D11VideoProcessorEnumerator, ID3D11VideoProcessorInputView,
    ID3D11VideoProcessorOutputView,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709, DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P601,
    DXGI_FORMAT_NV12, DXGI_RATIONAL, DXGI_SAMPLE_DESC,
};
use windows::core::Interface;

use crate::video_frame::{CapturedFrame, CapturedPixelFormat};

/// The GPU objects that shrink pictures of one input size into one output size.
pub(crate) struct VideoProcessor {
    video_device: ID3D11VideoDevice,
    video_context: ID3D11VideoContext1,
    enumerator: ID3D11VideoProcessorEnumerator,
    processor: ID3D11VideoProcessor,
    output_view: ID3D11VideoProcessorOutputView,
    output: ID3D11Texture2D,
    staging: ID3D11Texture2D,
    input_size: (u32, u32),
    output_size: (u32, u32),
}

fn rational(numerator: u32) -> DXGI_RATIONAL {
    DXGI_RATIONAL {
        Numerator: numerator,
        Denominator: 1,
    }
}

fn nv12_texture(
    device: &ID3D11Device,
    (width, height): (u32, u32),
    is_staging: bool,
) -> windows::core::Result<ID3D11Texture2D> {
    let description = D3D11_TEXTURE2D_DESC {
        Width: width,
        Height: height,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_NV12,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: if is_staging {
            D3D11_USAGE_STAGING
        } else {
            D3D11_USAGE_DEFAULT
        },
        BindFlags: if is_staging {
            0
        } else {
            D3D11_BIND_RENDER_TARGET.0.cast_unsigned()
        },
        CPUAccessFlags: if is_staging {
            D3D11_CPU_ACCESS_READ.0.cast_unsigned()
        } else {
            0
        },
        MiscFlags: 0,
    };
    let mut texture = None;
    // SAFETY: a plain texture creation into an owned out value.
    unsafe { device.CreateTexture2D(&raw const description, None, Some(&raw mut texture))? };
    texture.ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))
}

impl VideoProcessor {
    /// A processor shrinking `input_size` pictures into `output_size` NV12 ones (both sides of
    /// the output even). Fails where the driver has no video processor (some virtual machines),
    /// or the device was made without `D3D11_CREATE_DEVICE_VIDEO_SUPPORT`.
    pub(crate) fn new(
        device: &ID3D11Device,
        context: &ID3D11DeviceContext,
        input_size: (u32, u32),
        output_size: (u32, u32),
    ) -> windows::core::Result<Self> {
        let video_device: ID3D11VideoDevice = device.cast()?;
        let video_context: ID3D11VideoContext1 = context.cast()?;
        let content_description = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
            InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            InputFrameRate: rational(60),
            InputWidth: input_size.0,
            InputHeight: input_size.1,
            OutputFrameRate: rational(60),
            OutputWidth: output_size.0,
            OutputHeight: output_size.1,
            Usage: D3D11_VIDEO_USAGE_OPTIMAL_QUALITY,
        };
        let output = nv12_texture(device, output_size, false)?;
        let staging = nv12_texture(device, output_size, true)?;
        // SAFETY: plain object creation from a valid device; every out value is owned.
        unsafe {
            let enumerator =
                video_device.CreateVideoProcessorEnumerator(&raw const content_description)?;
            let processor = video_device.CreateVideoProcessor(&enumerator, 0)?;
            let output_description = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
                ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D,
                Anonymous: D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC_0 {
                    Texture2D: D3D11_TEX2D_VPOV { MipSlice: 0 },
                },
            };
            let mut output_view = None;
            video_device.CreateVideoProcessorOutputView(
                &output,
                &enumerator,
                &raw const output_description,
                Some(&raw mut output_view),
            )?;
            let output_view = output_view
                .ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?;
            video_context.VideoProcessorSetStreamFrameFormat(
                &processor,
                0,
                D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            );
            // No driver "enhancement" (sharpening, noise reduction) on text.
            video_context.VideoProcessorSetStreamAutoProcessingMode(&processor, 0, false);
            video_context.VideoProcessorSetStreamColorSpace1(
                &processor,
                0,
                DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709,
            );
            video_context.VideoProcessorSetOutputColorSpace1(
                &processor,
                DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P601,
            );
            Ok(Self {
                video_device,
                video_context,
                enumerator,
                processor,
                output_view,
                output,
                staging,
                input_size,
                output_size,
            })
        }
    }

    pub(crate) fn sizes(&self) -> ((u32, u32), (u32, u32)) {
        (self.input_size, self.output_size)
    }

    /// Shrinks the `shown` rectangle of `input` (a BGRA texture of the input size, its content
    /// at the top left) into the output, then reads it into an NV12 picture built in `bytes`.
    pub(crate) fn process(
        &self,
        context: &ID3D11DeviceContext,
        input: &ID3D11Texture2D,
        shown: (u32, u32),
        mut bytes: Vec<u8>,
    ) -> windows::core::Result<Option<CapturedFrame>> {
        let input_description = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
            FourCC: 0,
            ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
            Anonymous: D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC_0 {
                Texture2D: D3D11_TEX2D_VPIV {
                    MipSlice: 0,
                    ArraySlice: 0,
                },
            },
        };
        let to_edge = |length: u32| i32::try_from(length).unwrap_or(i32::MAX);
        let source = RECT {
            left: 0,
            top: 0,
            right: to_edge(shown.0.min(self.input_size.0)),
            bottom: to_edge(shown.1.min(self.input_size.1)),
        };
        let (width, height) = self.output_size;
        // SAFETY: the input view is made on the caller's live texture and released after the
        // blit; the staging texture is mapped for reading, read within its pitch and rows (the
        // chroma plane of an NV12 staging texture follows the luma rows at the same pitch), and
        // unmapped.
        unsafe {
            let mut input_view: Option<ID3D11VideoProcessorInputView> = None;
            self.video_device.CreateVideoProcessorInputView(
                input,
                &self.enumerator,
                &raw const input_description,
                Some(&raw mut input_view),
            )?;
            self.video_context.VideoProcessorSetStreamSourceRect(
                &self.processor,
                0,
                true,
                Some(&raw const source),
            );
            let mut stream = D3D11_VIDEO_PROCESSOR_STREAM {
                Enable: true.into(),
                pInputSurface: std::mem::ManuallyDrop::new(input_view),
                ..Default::default()
            };
            let blitted = self.video_context.VideoProcessorBlt(
                &self.processor,
                &self.output_view,
                0,
                std::slice::from_ref(&stream),
            );
            drop(std::mem::ManuallyDrop::take(&mut stream.pInputSurface));
            blitted?;
            context.CopyResource(&self.staging, &self.output);
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            context.Map(&self.staging, 0, D3D11_MAP_READ, 0, Some(&raw mut mapped))?;
            let pitch = mapped.RowPitch as usize;
            let (columns, rows) = (width as usize, height as usize);
            let picture = (!mapped.pData.is_null() && pitch >= columns).then(|| {
                // Luma rows, then half as many interleaved chroma rows, all `pitch` apart.
                let plane = std::slice::from_raw_parts(
                    mapped.pData.cast::<u8>(),
                    pitch * (rows + rows / 2 - 1) + columns,
                );
                bytes.clear();
                bytes.reserve(columns * rows * 3 / 2);
                for row in plane.chunks(pitch).take(rows + rows / 2) {
                    bytes.extend_from_slice(&row[..columns]);
                }
                CapturedFrame {
                    width,
                    height,
                    format: CapturedPixelFormat::Nv12,
                    bytes,
                }
            });
            context.Unmap(&self.staging, 0);
            Ok(picture)
        }
    }
}

/// The size a picture of `content` is shrunk to for a top layer of `top`: within it, never
/// larger than the content, both sides even.
pub(crate) fn processed_size(content: (u32, u32), top: (u32, u32)) -> (u32, u32) {
    let (width, height) = crate::video_frame::fit_within(content, top);
    ((width & !1).max(2), (height & !1).max(2))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_4k_screen_is_shrunk_to_the_share_s_size_with_even_sides() {
        assert_eq!(
            processed_size((3_840, 2_160), (1_920, 1_080)),
            (1_920, 1_080)
        );
        assert_eq!(processed_size((2_160, 3_840), (2_560, 1_440)), (810, 1_440));
        assert_eq!(processed_size((1_001, 601), (1_920, 1_080)), (1_000, 600));
        assert_eq!(processed_size((1, 1), (1_920, 1_080)), (2, 2));
    }
}
