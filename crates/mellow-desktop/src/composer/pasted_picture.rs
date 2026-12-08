//! A picture pasted from the clipboard (a screenshot), written to a file the tray uploads.

use std::{
    borrow::Cow,
    io::Cursor,
    path::{Path, PathBuf},
};

use gpui::{Image, ImageFormat};

/// What the tray names a pasted picture, as browsers name a pasted screenshot.
const PASTED_PICTURE_STEM: &str = "image";
/// Each paste gets its own folder, so every one keeps the browser's name without overwriting another.
const PASTED_PICTURE_FOLDER_PREFIX: &str = "pasted-";
/// The cache's folder of pasted pictures, emptied of those older than a day at each paste.
const PASTED_DIRECTORY: &str = "pasted";

#[derive(Debug, thiserror::Error)]
pub(super) enum PastedPictureProblem {
    #[error("the clipboard holds a vector picture, which is not attached")]
    Unsupported,
    #[error("the clipboard's picture could not be read: {0}")]
    Unreadable(#[from] image::ImageError),
    #[error("the pasted picture could not be written: {0}")]
    Unwritable(#[from] std::io::Error),
}

/// Whether a picture in `format` can be attached: not a vector one.
pub(super) fn is_attachable(format: ImageFormat) -> bool {
    matches!(
        format,
        ImageFormat::Png
            | ImageFormat::Jpeg
            | ImageFormat::Gif
            | ImageFormat::Webp
            | ImageFormat::Bmp
            | ImageFormat::Tiff
    )
}

/// The bytes to upload and their extension: PNG, JPEG, GIF and WebP as they are (an animated GIF
/// stays animated); a bitmap or a TIFF turned into a PNG, losslessly.
fn uploadable(image: &Image) -> Result<(Cow<'_, [u8]>, &'static str), PastedPictureProblem> {
    let reencoded = |format| -> Result<_, PastedPictureProblem> {
        let decoded = image::load_from_memory_with_format(&image.bytes, format)?;
        let mut png = Vec::new();
        decoded.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)?;
        Ok((Cow::Owned(png), "png"))
    };
    match image.format {
        ImageFormat::Png => Ok((Cow::Borrowed(&image.bytes), "png")),
        ImageFormat::Jpeg => Ok((Cow::Borrowed(&image.bytes), "jpg")),
        ImageFormat::Gif => Ok((Cow::Borrowed(&image.bytes), "gif")),
        ImageFormat::Webp => Ok((Cow::Borrowed(&image.bytes), "webp")),
        ImageFormat::Bmp => reencoded(image::ImageFormat::Bmp),
        ImageFormat::Tiff => reencoded(image::ImageFormat::Tiff),
        // `is_attachable` lists the formats above.
        _ => Err(PastedPictureProblem::Unsupported),
    }
}

/// Writes the pasted picture to a new file in Mellow's cache (per profile) and returns its path.
/// The file outlives its upload, since the tray's Retry reads it again; the pastes older than a
/// day go at the next paste.
pub(super) fn write_to_file(image: &Image) -> Result<PathBuf, PastedPictureProblem> {
    let directory = crate::attachment_download::profile_cache_directory()
        .unwrap_or_else(|| std::env::temp_dir().join("mellow"))
        .join(PASTED_DIRECTORY);
    write_to_file_in(image, &directory)
}

fn write_to_file_in(image: &Image, directory: &Path) -> Result<PathBuf, PastedPictureProblem> {
    let (bytes, extension) = uploadable(image)?;
    crate::attachment_download::remove_entries_older_than_a_day(directory, None);
    std::fs::create_dir_all(directory)?;
    let folder = tempfile::Builder::new()
        .prefix(PASTED_PICTURE_FOLDER_PREFIX)
        .tempdir_in(directory)?
        .keep();
    let path = folder.join(format!("{PASTED_PICTURE_STEM}.{extension}"));
    std::fs::write(&path, bytes)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bitmap_of_two_pixels() -> Vec<u8> {
        let picture =
            image::RgbImage::from_fn(2, 1, |x, _| image::Rgb([200, 100, u8::from(x == 0)]));
        let mut bmp = Vec::new();
        image::DynamicImage::ImageRgb8(picture)
            .write_to(&mut Cursor::new(&mut bmp), image::ImageFormat::Bmp)
            .expect("a two-pixel bitmap encodes");
        bmp
    }

    #[test]
    fn a_pasted_bitmap_is_attached_as_the_same_picture_in_png() {
        let pasted = Image::from_bytes(ImageFormat::Bmp, bitmap_of_two_pixels());
        let cache = tempfile::tempdir().expect("a test folder");
        let path = write_to_file_in(&pasted, cache.path()).expect("the bitmap is written");
        assert_eq!(
            path.file_name().and_then(|name| name.to_str()),
            Some("image.png")
        );
        let written = image::open(&path).expect("the file is a picture").to_rgb8();
        assert_eq!(written.dimensions(), (2, 1));
        assert_eq!(written.get_pixel(0, 0), &image::Rgb([200, 100, 1]));
    }

    #[test]
    fn a_pasted_png_is_kept_byte_for_byte_and_a_vector_is_refused() {
        let png = Image::from_bytes(ImageFormat::Png, vec![1, 2, 3]);
        let (bytes, extension) = uploadable(&png).expect("a png is uploadable");
        assert_eq!((bytes.as_ref(), extension), (&[1, 2, 3][..], "png"));
        let svg = Image::from_bytes(ImageFormat::Svg, b"<svg/>".to_vec());
        assert!(matches!(
            uploadable(&svg),
            Err(PastedPictureProblem::Unsupported)
        ));
    }
}
