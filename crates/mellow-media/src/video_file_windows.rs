//! Video files and YouTube's picture tracks decoded by Media Foundation on Windows (ADR-0038,
//! ADR-0063): its source reader demuxes MP4 and `QuickTime` and decodes H.264 with the system's
//! own decoder into planar I420, shrunk and turned to BGRA here. Its bytes come through a
//! read-only `IStream` over a whole file in memory or a track streamed in byte ranges
//! (`remote_file`), so Media Foundation never opens a path or an address of its own. Only H.264
//! is decoded (the decoder every edition with the media features has); the sound is read apart
//! by symphonia (`clip_decoder`), as on macOS.

use std::io::{Cursor, Read, Seek};
use std::sync::Arc;
use std::time::Duration;

use windows::Win32::Media::MediaFoundation::{
    IMFAttributes, IMFSample, IMFSourceReader, MF_BYTESTREAM_CONTENT_TYPE, MF_MT_FRAME_SIZE,
    MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE, MF_MT_VIDEO_ROTATION, MF_PD_DURATION,
    MF_SOURCE_READER_ALL_STREAMS, MF_SOURCE_READER_FIRST_VIDEO_STREAM,
    MF_SOURCE_READER_MEDIASOURCE, MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED,
    MF_SOURCE_READERF_ENDOFSTREAM, MF_SOURCE_READERF_ERROR, MFCreateMFByteStreamOnStream,
    MFCreateMediaType, MFCreateSourceReaderFromByteStream, MFMediaType_Video, MFVideoFormat_H264,
    MFVideoFormat_I420,
};
use windows::Win32::System::Com::IStream;
use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0};
use windows::Win32::System::Variant::{VT_I8, VT_UI8};
use windows::core::{GUID, Interface as _, w};

use crate::clip_decoder::ClipError;
use crate::h264_media_foundation::{PictureLayout, layout_of};
use crate::remote_file::RemoteFile;
use crate::remote_media::RemoteTrack;
use crate::video_file::{
    MAXIMUM_SHOWN_VIDEO_SIZE, MAXIMUM_SOURCE_PIXELS, TimedPicture, VideoContainer,
    VideoTrackDecoder, quarter_turns_from_counterclockwise_degrees, turned_bgra,
};
use crate::video_frame::{DecodedPixelFormat, DecodedVideoFrame, fit_within};
use crate::windows_media_foundation::ensure_media_foundation;

/// Media Foundation counts time in 100 ns units.
const HUNDRED_NANOSECONDS_PER_SECOND: u64 = 10_000_000;
/// Reads in a row that give neither a picture nor the end (gaps a damaged file declares) before
/// it counts as damaged.
const MAXIMUM_EMPTY_READS: usize = 64;
const FIRST_VIDEO_STREAM: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0.cast_unsigned();

/// A source the stream reads, behind the `IStream` Media Foundation is handed.
pub(crate) trait StreamSource: Read + Seek + Send {}
impl<T: Read + Seek + Send> StreamSource for T {}

/// A video track read by Media Foundation's source reader.
pub(crate) struct SourceReaderVideoTrack {
    reader: IMFSourceReader,
    layout: PictureLayout,
    quarter_turns: u8,
    duration: Option<Duration>,
    /// Where the pictures start on the decoder's clock: the picture track's edit list, which
    /// Media Foundation leaves out (see `edit_lists`).
    picture_start: Duration,
}

// SAFETY: the reader lives in COM's multithreaded apartment (`ensure_media_foundation` keeps it
// for the process, and the decoding thread joins no other), whose objects may be called from any
// thread; it is only ever used by one thread at a time, through `&mut self`.
unsafe impl Send for SourceReaderVideoTrack {}

impl SourceReaderVideoTrack {
    /// A whole file in memory, its type and first bytes already checked (MP4 or `QuickTime`).
    pub(crate) fn open(bytes: Arc<[u8]>) -> Result<Self, ClipError> {
        let length = bytes.len() as u64;
        Self::open_source(Box::new(Cursor::new(bytes)), length)
    }

    /// A picture track streamed over HTTPS (ADR-0063); only MP4 tracks are read here.
    pub(crate) fn open_remote(track: &RemoteTrack) -> Result<Self, ClipError> {
        if track.container() != VideoContainer::Mp4 {
            return Err(ClipError::Unsupported);
        }
        let file = RemoteFile::open(track)?;
        let length = file.length();
        Self::open_source(Box::new(file), length)
    }

    fn open_source(mut source: Box<dyn StreamSource>, length: u64) -> Result<Self, ClipError> {
        ensure_media_foundation().map_err(|error| {
            tracing::warn!(%error, "videos cannot be decoded");
            ClipError::Unsupported
        })?;
        let edits = edit_lists::of_file(&mut source, length).map_err(|error| {
            tracing::debug!(%error, "a video's header could not be read");
            ClipError::Corrupt
        })?;
        let picture_start = edits.picture_start;
        let source: Box<dyn StreamSource> = if edits.box_types.is_empty() {
            source
        } else {
            Box::new(edit_lists::WithoutEditLists::new(source, edits.box_types))
        };
        let stream: IStream = read_only_stream::ReadOnlyStream::new(source, length).into();
        // SAFETY: plain Media Foundation calls on objects created here, on this thread, which is
        // in the multithreaded apartment; the stream keeps its source alive for the reader.
        unsafe {
            let byte_stream = MFCreateMFByteStreamOnStream(&stream).map_err(unsupported)?;
            // The MPEG-4 source reads it: never a handler picked by sniffing the bytes.
            byte_stream
                .cast::<IMFAttributes>()
                .and_then(|attributes| {
                    attributes.SetString(&MF_BYTESTREAM_CONTENT_TYPE, w!("video/mp4"))
                })
                .map_err(unsupported)?;
            let reader = MFCreateSourceReaderFromByteStream(&byte_stream, None::<&IMFAttributes>)
                .map_err(unsupported)?;
            reader
                .SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0.cast_unsigned(), false)
                .and_then(|()| reader.SetStreamSelection(FIRST_VIDEO_STREAM, true))
                .map_err(unsupported)?;
            let native = reader
                .GetNativeMediaType(FIRST_VIDEO_STREAM, 0)
                .map_err(unsupported)?;
            // Only the system's H.264 decoder: an extension installed from the Store (HEVC, VP9,
            // AV1) is never handed an untrusted file.
            if native.GetGUID(&MF_MT_SUBTYPE).map_err(unsupported)? != MFVideoFormat_H264 {
                return Err(ClipError::Unsupported);
            }
            // The coded size, refused before the decoder allocates a picture of it.
            let coded_size = native.GetUINT64(&MF_MT_FRAME_SIZE).map_err(unsupported)?;
            let pixels = (coded_size >> 32) * (coded_size & u64::from(u32::MAX));
            if pixels == 0 || pixels > MAXIMUM_SOURCE_PIXELS {
                return Err(ClipError::Unsupported);
            }
            let rotation = native.GetUINT32(&MF_MT_VIDEO_ROTATION).unwrap_or(0);
            let output = MFCreateMediaType().map_err(unsupported)?;
            output
                .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                .and_then(|()| output.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_I420))
                .map_err(unsupported)?;
            reader
                .SetCurrentMediaType(FIRST_VIDEO_STREAM, None, &output)
                .map_err(unsupported)?;
            let layout = current_layout(&reader)?;
            let duration = reader
                .GetPresentationAttribute(
                    MF_SOURCE_READER_MEDIASOURCE.0.cast_unsigned(),
                    &MF_PD_DURATION,
                )
                .ok()
                .and_then(|value| hundred_nanoseconds_of(&value))
                .map(duration_of);
            Ok(Self {
                reader,
                layout,
                // Media Foundation states the turn back to upright clockwise (checked on the
                // turned test recording), the opposite of FFmpeg's display matrix.
                quarter_turns: quarter_turns_from_counterclockwise_degrees(-f64::from(rotation)),
                duration,
                picture_start,
            })
        }
    }

    /// The decoded picture of `sample`, stamped `time`, shrunk and upright, in BGRA.
    fn picture_of(&self, sample: &IMFSample, time: i64) -> Result<TimedPicture, ClipError> {
        // SAFETY: the buffer is locked while its bytes are read into a new picture, then
        // unlocked; the slice ends at the length Windows reports.
        let frame = unsafe {
            let buffer = sample.ConvertToContiguousBuffer().map_err(corrupt)?;
            let mut bytes = std::ptr::null_mut();
            let mut length = 0_u32;
            buffer
                .Lock(&raw mut bytes, None, Some(&raw mut length))
                .map_err(corrupt)?;
            let frame = (!bytes.is_null())
                .then(|| std::slice::from_raw_parts(bytes, length as usize))
                .and_then(|bytes| self.layout.view(bytes))
                .and_then(|view| {
                    let size = fit_within((view.width(), view.height()), MAXIMUM_SHOWN_VIDEO_SIZE);
                    let pixels = if size == (view.width(), view.height()) {
                        view.to_bgra()?
                    } else {
                        view.scaled(size.0, size.1).view().to_bgra()?
                    };
                    Some(DecodedVideoFrame {
                        width: size.0,
                        height: size.1,
                        format: DecodedPixelFormat::Bgra,
                        pixels,
                    })
                });
            let _ = buffer.Unlock();
            frame.ok_or(ClipError::Corrupt)?
        };
        Ok(TimedPicture {
            time: duration_of(u64::try_from(time).unwrap_or(0)).saturating_sub(self.picture_start),
            frame: turned_bgra(frame, self.quarter_turns),
        })
    }
}

impl VideoTrackDecoder for SourceReaderVideoTrack {
    fn duration(&self) -> Option<Duration> {
        self.duration
    }

    fn next_picture(&mut self) -> Result<Option<TimedPicture>, ClipError> {
        for _ in 0..MAXIMUM_EMPTY_READS {
            let mut flags = 0_u32;
            let mut time = 0_i64;
            let mut sample = None;
            // SAFETY: a synchronous read on the reader this value owns, into owned out values.
            unsafe {
                self.reader.ReadSample(
                    FIRST_VIDEO_STREAM,
                    0,
                    None,
                    Some(&raw mut flags),
                    Some(&raw mut time),
                    Some(&raw mut sample),
                )
            }
            .map_err(corrupt)?;
            let flags = flags.cast_signed();
            if flags & MF_SOURCE_READERF_ERROR.0 != 0 {
                return Err(ClipError::Corrupt);
            }
            if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 != 0 {
                self.layout = current_layout(&self.reader)?;
            }
            if let Some(sample) = sample {
                return self.picture_of(&sample, time).map(Some);
            }
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 != 0 {
                return Ok(None);
            }
        }
        Err(ClipError::Corrupt)
    }

    fn seek(&mut self, position: Duration) -> Result<(), ClipError> {
        let time = i64::try_from((position + self.picture_start).as_nanos() / 100)
            .map_err(|_| ClipError::Corrupt)?;
        let value = PROPVARIANT {
            Anonymous: PROPVARIANT_0 {
                Anonymous: std::mem::ManuallyDrop::new(PROPVARIANT_0_0 {
                    vt: VT_I8,
                    Anonymous: windows::Win32::System::Com::StructuredStorage::PROPVARIANT_0_0_0 {
                        hVal: time,
                    },
                    ..Default::default()
                }),
            },
        };
        // SAFETY: a plain call with a time variant that owns nothing; the reader lands on the
        // keyframe at or before it.
        unsafe {
            self.reader
                .SetCurrentPosition(&GUID::zeroed(), &raw const value)
        }
        .map_err(corrupt)
    }
}

/// The layout of the reader's current picture type, refused when larger than the limit.
fn current_layout(reader: &IMFSourceReader) -> Result<PictureLayout, ClipError> {
    // SAFETY: a plain call on a valid reader.
    let media_type = unsafe { reader.GetCurrentMediaType(FIRST_VIDEO_STREAM) }.map_err(corrupt)?;
    let layout = layout_of(&media_type).ok_or(ClipError::Corrupt)?;
    // SAFETY: a plain attribute read into an owned value.
    let coded_size = unsafe { media_type.GetUINT64(&MF_MT_FRAME_SIZE) }.map_err(corrupt)?;
    if (coded_size >> 32) * (coded_size & u64::from(u32::MAX)) > MAXIMUM_SOURCE_PIXELS {
        return Err(ClipError::Unsupported);
    }
    Ok(layout)
}

/// The 100 ns count a duration variant holds.
fn hundred_nanoseconds_of(value: &PROPVARIANT) -> Option<u64> {
    // SAFETY: the union is read as the type its tag names.
    unsafe {
        let inner = &value.Anonymous.Anonymous;
        (inner.vt == VT_UI8).then_some(inner.Anonymous.uhVal)
    }
}

fn duration_of(hundred_nanoseconds: u64) -> Duration {
    Duration::new(
        hundred_nanoseconds / HUNDRED_NANOSECONDS_PER_SECOND,
        u32::try_from(hundred_nanoseconds % HUNDRED_NANOSECONDS_PER_SECOND * 100).unwrap_or(0),
    )
}

/// A file Media Foundation cannot open or a codec it does not decode: the reader downloads it.
// Taken by value to fit `map_err`.
#[allow(clippy::needless_pass_by_value)]
fn unsupported(error: windows::core::Error) -> ClipError {
    tracing::debug!(%error, "Media Foundation cannot read a video");
    ClipError::Unsupported
}

// Taken by value to fit `map_err`.
#[allow(clippy::needless_pass_by_value)]
fn corrupt(error: windows::core::Error) -> ClipError {
    tracing::debug!(%error, "Media Foundation stopped reading a video");
    ClipError::Corrupt
}

/// Edit lists, which Media Foundation's MPEG-4 source ignores (the pictures of an encoder's
/// B-frame delay come late) and, in a fragmented movie (YouTube's tracks), cannot read past at all
/// (no picture). Their start is read from the movie header and applied here; a fragmented movie's
/// are hidden by renaming their box `free` (a box every reader skips) as its bytes go by.
mod edit_lists {
    use std::io::{Read, Seek, SeekFrom};
    use std::time::Duration;

    use super::StreamSource;

    /// A movie header larger than this is not read for its edit lists (YouTube's are under a
    /// kilobyte; an hour of phone recording's sample tables, a few megabytes).
    const MAXIMUM_MOVIE_HEADER_BYTES: u64 = 4 * 1024 * 1024;
    const HIDDEN_BOX_TYPE: &[u8; 4] = b"free";

    #[derive(Debug, Default, PartialEq, Eq)]
    pub(super) struct EditLists {
        /// Where each `edts` box's type sits in the file.
        pub(super) box_types: Vec<u64>,
        /// The picture track's first shown time on its own clock (its edit's media time).
        pub(super) picture_start: Duration,
    }

    /// The boxes in `bytes`: type, offset of the box, body.
    /// Each box of `bytes`: its type, its offset, its header's length (8, or 16 with a 64-bit
    /// size) and its body.
    fn boxes(bytes: &[u8]) -> impl Iterator<Item = (&[u8], usize, usize, &[u8])> {
        let mut at = 0_usize;
        std::iter::from_fn(move || {
            let kind = bytes.get(at + 4..at + 8)?;
            let (size, header_length) = match be_u32(bytes, at)? {
                0 => (bytes.len() - at, 8),
                1 => (
                    usize::try_from(u64::from_be_bytes(
                        bytes.get(at + 8..at + 16)?.try_into().ok()?,
                    ))
                    .ok()?,
                    16,
                ),
                size => (usize::try_from(size).ok()?, 8),
            };
            let body = bytes.get(at + header_length..at.checked_add(size)?)?;
            let found = (kind, at, header_length, body);
            at += size;
            Some(found)
        })
    }

    fn child<'a>(bytes: &'a [u8], wanted: &[u8]) -> Option<&'a [u8]> {
        boxes(bytes)
            .find(|(kind, _, _, _)| *kind == wanted)
            .map(|(_, _, _, body)| body)
    }

    fn be_u32(bytes: &[u8], at: usize) -> Option<u32> {
        Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
    }

    /// The first edit's media time in an `elst` body, when it starts on media.
    fn first_media_time(edit_list: &[u8]) -> Option<u64> {
        let media_time = if edit_list.first()? == &1 {
            i64::from_be_bytes(edit_list.get(16..24)?.try_into().ok()?)
        } else {
            i64::from(i32::from_be_bytes(edit_list.get(12..16)?.try_into().ok()?))
        };
        // -1 is an empty edit (a delay before the media), not a start in it.
        u64::try_from(media_time).ok()
    }

    /// The edit lists of the movie header `movie`, whose body starts at `body_offset` in the
    /// file: the picture track's start, and the boxes to hide when the movie is fragmented.
    pub(super) fn of_movie(movie: &[u8], body_offset: u64) -> EditLists {
        let mut found = EditLists::default();
        let is_fragmented = child(movie, b"mvex").is_some();
        for (_, track_offset, track_header_length, track) in
            boxes(movie).filter(|(kind, _, _, _)| *kind == b"trak")
        {
            let Some((_, edits_offset, _, edits)) =
                boxes(track).find(|(kind, _, _, _)| *kind == b"edts")
            else {
                continue;
            };
            if is_fragmented {
                // The track's body follows its header (8 bytes, or 16 with a 64-bit size); a
                // type follows its box's 4-byte size.
                found.box_types.push(
                    body_offset + (track_offset + track_header_length + edits_offset + 4) as u64,
                );
            }
            let media = child(track, b"mdia");
            let is_picture_track = media
                .and_then(|media| child(media, b"hdlr"))
                .and_then(|handler| handler.get(8..12))
                == Some(b"vide".as_slice());
            let timescale = media
                .and_then(|media| child(media, b"mdhd"))
                .and_then(|header| be_u32(header, if header.first()? == &1 { 20 } else { 12 }))
                .filter(|timescale| *timescale > 0);
            let start = child(edits, b"elst").and_then(first_media_time);
            if is_picture_track && let (Some(timescale), Some(start)) = (timescale, start) {
                found.picture_start = Duration::from_nanos(
                    u64::try_from(u128::from(start) * 1_000_000_000 / u128::from(timescale))
                        .unwrap_or(0),
                );
            }
        }
        found
    }

    /// Reads the top-level boxes up to the movie header (first in a streamed track, so nothing
    /// is read ahead), then rewinds.
    pub(super) fn of_file(
        source: &mut Box<dyn StreamSource>,
        length: u64,
    ) -> std::io::Result<EditLists> {
        let mut at = 0_u64;
        let mut found = EditLists::default();
        // Sizes come from the file: every step is checked, so a crafted size can neither wrap
        // the offset back to an earlier box nor loop for ever.
        while at.checked_add(8).is_some_and(|end| end <= length) {
            source.seek(SeekFrom::Start(at))?;
            let mut header = [0_u8; 16];
            source.read_exact(&mut header[..8])?;
            let (size, header_length) =
                match u32::from_be_bytes([header[0], header[1], header[2], header[3]]) {
                    0 => (length - at, 8),
                    1 => {
                        source.read_exact(&mut header[8..])?;
                        let mut size = [0; 8];
                        size.copy_from_slice(&header[8..]);
                        (u64::from_be_bytes(size), 16)
                    }
                    size => (u64::from(size), 8),
                };
            if size < header_length {
                break;
            }
            match &header[4..8] {
                b"moov" if size <= MAXIMUM_MOVIE_HEADER_BYTES => {
                    let mut movie = vec![0; usize::try_from(size - header_length).unwrap_or(0)];
                    source.read_exact(&mut movie)?;
                    found = of_movie(&movie, at + header_length);
                    break;
                }
                // Fragments come after the movie header: without one there is nothing to find.
                b"moov" | b"moof" => break,
                _ => match at.checked_add(size) {
                    Some(next) => at = next,
                    None => break,
                },
            }
        }
        source.seek(SeekFrom::Start(0))?;
        Ok(found)
    }

    /// The source with each `edts` box renamed `free` as it is read.
    pub(super) struct WithoutEditLists {
        source: Box<dyn StreamSource>,
        position: u64,
        box_types: Vec<u64>,
    }

    impl WithoutEditLists {
        pub(super) fn new(source: Box<dyn StreamSource>, box_types: Vec<u64>) -> Self {
            Self {
                source,
                position: 0,
                box_types,
            }
        }
    }

    impl Read for WithoutEditLists {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            let count = self.source.read(buffer)?;
            let read = self.position..self.position + count as u64;
            for &box_type in &self.box_types {
                for (index, byte) in (box_type..).zip(HIDDEN_BOX_TYPE) {
                    if read.contains(&index) {
                        buffer[usize::try_from(index - read.start).unwrap_or(0)] = *byte;
                    }
                }
            }
            self.position = read.end;
            Ok(count)
        }
    }

    impl Seek for WithoutEditLists {
        fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
            self.position = self.source.seek(to)?;
            Ok(self.position)
        }
    }

    #[cfg(test)]
    mod tests {
        use std::io::Cursor;

        use super::*;

        fn mp4_box(kind: [u8; 4], body: &[u8]) -> Vec<u8> {
            let mut bytes = u32::try_from(body.len() + 8)
                .unwrap()
                .to_be_bytes()
                .to_vec();
            bytes.extend_from_slice(&kind);
            bytes.extend_from_slice(body);
            bytes
        }

        /// A movie as YouTube writes its tracks: a picture track whose edit starts at 1024 on a
        /// 15 360 clock, fragmented (`mvex`) or not.
        fn movie(is_fragmented: bool) -> Vec<u8> {
            let mut edit_list = vec![0, 0, 0, 0, 0, 0, 0, 1];
            edit_list.extend(18_000_u32.to_be_bytes());
            edit_list.extend(1_024_u32.to_be_bytes());
            edit_list.extend([0, 1, 0, 0]);
            let mut media_header = vec![0; 12];
            media_header.extend(15_360_u32.to_be_bytes());
            media_header.extend([0; 8]);
            let mut handler = vec![0; 8];
            handler.extend(b"vide");
            handler.extend([0; 13]);
            let media = [
                mp4_box(*b"mdhd", &media_header),
                mp4_box(*b"hdlr", &handler),
            ]
            .concat();
            let track = [
                mp4_box(*b"tkhd", &[0; 84]),
                mp4_box(*b"edts", &mp4_box(*b"elst", &edit_list)),
                mp4_box(*b"mdia", &media),
            ]
            .concat();
            let mut header = mp4_box(*b"mvhd", &[0; 100]);
            if is_fragmented {
                header.extend(mp4_box(*b"mvex", &mp4_box(*b"trex", &[0; 24])));
            }
            header.extend(mp4_box(*b"trak", &track));
            [
                mp4_box(*b"ftyp", b"dash\0\0\0\0iso6avc1mp41"),
                mp4_box(*b"moov", &header),
                mp4_box(*b"mdat", &[0; 32]),
            ]
            .concat()
        }

        #[test]
        fn a_fragmented_movies_edit_lists_are_hidden_and_their_start_kept() {
            let file = movie(true);
            let length = file.len() as u64;
            let mut source: Box<dyn StreamSource> = Box::new(Cursor::new(file.clone()));
            let found = of_file(&mut source, length).unwrap();
            assert_eq!(found.box_types.len(), 1);
            let at = usize::try_from(found.box_types[0]).unwrap();
            assert_eq!(&file[at..at + 4], b"edts");
            assert_eq!(found.picture_start, Duration::from_nanos(66_666_666));

            let mut hidden = WithoutEditLists::new(source, found.box_types);
            let mut read = Vec::new();
            // Small reads, so the renamed type straddles two of them.
            let mut piece = [0; 7];
            loop {
                let count = hidden.read(&mut piece).unwrap();
                if count == 0 {
                    break;
                }
                read.extend_from_slice(&piece[..count]);
            }
            assert_eq!(&read[at..at + 4], b"free");
            assert_eq!(read[..at], file[..at]);
            assert_eq!(read[at + 4..], file[at + 4..]);
        }

        #[test]
        fn a_whole_movies_edit_lists_are_kept_and_their_start_too() {
            let file = movie(false);
            let length = file.len() as u64;
            let mut source: Box<dyn StreamSource> = Box::new(Cursor::new(file));
            assert_eq!(
                of_file(&mut source, length).unwrap(),
                EditLists {
                    box_types: Vec::new(),
                    picture_start: Duration::from_nanos(66_666_666),
                }
            );
            assert_eq!(source.stream_position().unwrap(), 0);
        }

        #[test]
        fn a_size_that_wraps_the_offset_ends_the_walk() {
            // A box whose 64-bit size brings the offset back to 0: read as is, the walk would
            // revisit the file's first box for ever.
            let mut file = mp4_box(*b"ftyp", b"isom    ");
            let at = file.len() as u64;
            file.extend(1_u32.to_be_bytes());
            file.extend(b"free");
            file.extend((u64::MAX - at + 1).to_be_bytes());
            let length = file.len() as u64;
            let mut source: Box<dyn StreamSource> = Box::new(Cursor::new(file));
            assert_eq!(of_file(&mut source, length).unwrap(), EditLists::default());
        }

        #[test]
        fn a_track_with_a_64_bit_size_has_its_edit_list_found() {
            let file = movie(true);
            // The same movie, its track's header rewritten with a 64-bit size.
            let trak = file
                .windows(4)
                .position(|window| window == b"trak")
                .unwrap()
                - 4;
            let size = u32::from_be_bytes(file[trak..trak + 4].try_into().unwrap());
            let mut wide = file[..trak].to_vec();
            wide.extend(1_u32.to_be_bytes());
            wide.extend(b"trak");
            wide.extend((u64::from(size) + 8).to_be_bytes());
            wide.extend(&file[trak + 8..]);
            // The movie header grows by the same 8 bytes.
            let moov = wide
                .windows(4)
                .position(|window| window == b"moov")
                .unwrap()
                - 4;
            let moov_size = u32::from_be_bytes(wide[moov..moov + 4].try_into().unwrap()) + 8;
            wide[moov..moov + 4].copy_from_slice(&moov_size.to_be_bytes());
            let length = wide.len() as u64;
            let mut source: Box<dyn StreamSource> = Box::new(Cursor::new(wide.clone()));
            let found = of_file(&mut source, length).unwrap();
            let at = usize::try_from(found.box_types[0]).unwrap();
            assert_eq!(&wide[at..at + 4], b"edts");
        }

        #[test]
        fn a_damaged_header_finds_nothing() {
            assert_eq!(
                of_movie(&[0, 0, 0, 200, b'm', b'v', b'e', b'x'], 0),
                EditLists::default()
            );
            let mut source: Box<dyn StreamSource> = Box::new(Cursor::new(vec![0, 0, 0, 1]));
            assert_eq!(of_file(&mut source, 4).unwrap(), EditLists::default());
        }
    }
}

mod read_only_stream {
    // The `implement` macro's expansion trips these pedantic lints.
    #![allow(clippy::ref_as_ptr, clippy::inline_always)]

    use std::io::SeekFrom;
    use std::sync::{Mutex, PoisonError};

    use windows::Win32::Foundation::{
        E_NOTIMPL, S_FALSE, S_OK, STG_E_ACCESSDENIED, STG_E_INVALIDPOINTER, STG_E_READFAULT,
        STG_E_SEEKERROR,
    };
    use windows::Win32::System::Com::{
        ISequentialStream_Impl, IStream, IStream_Impl, LOCKTYPE, STATFLAG, STATSTG, STGC,
        STGTY_STREAM, STREAM_SEEK, STREAM_SEEK_CUR, STREAM_SEEK_END, STREAM_SEEK_SET,
    };
    use windows::core::{HRESULT, Ref, implement};

    use super::StreamSource;

    /// The bytes of a file, read only: Media Foundation reads and seeks, never writes.
    #[implement(IStream)]
    pub(super) struct ReadOnlyStream {
        source: Mutex<Box<dyn StreamSource>>,
        length: u64,
    }

    impl ReadOnlyStream {
        pub(super) fn new(source: Box<dyn StreamSource>, length: u64) -> Self {
            Self {
                source: Mutex::new(source),
                length,
            }
        }
    }

    impl ISequentialStream_Impl for ReadOnlyStream_Impl {
        fn Read(&self, buffer: *mut core::ffi::c_void, count: u32, read: *mut u32) -> HRESULT {
            if buffer.is_null() {
                return STG_E_INVALIDPOINTER;
            }
            // SAFETY: Media Foundation hands a buffer of `count` writable bytes.
            let buffer =
                unsafe { std::slice::from_raw_parts_mut(buffer.cast::<u8>(), count as usize) };
            let mut source = self.source.lock().unwrap_or_else(PoisonError::into_inner);
            // Filled whole unless the file ends: a short read would be taken for the end.
            let mut filled = 0;
            while filled < buffer.len() {
                match source.read(&mut buffer[filled..]) {
                    Ok(0) => break,
                    Ok(count) => filled += count,
                    Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
                    Err(error) => {
                        tracing::debug!(%error, "a video's bytes could not be read");
                        return STG_E_READFAULT;
                    }
                }
            }
            if !read.is_null() {
                // SAFETY: an out value Media Foundation passed; `filled` is at most `count`.
                unsafe { *read = u32::try_from(filled).unwrap_or(count) };
            }
            if filled < buffer.len() { S_FALSE } else { S_OK }
        }

        fn Write(&self, _: *const core::ffi::c_void, _: u32, _: *mut u32) -> HRESULT {
            STG_E_ACCESSDENIED
        }
    }

    impl IStream_Impl for ReadOnlyStream_Impl {
        fn Seek(
            &self,
            offset: i64,
            origin: STREAM_SEEK,
            position: *mut u64,
        ) -> windows::core::Result<()> {
            let target = match origin {
                STREAM_SEEK_SET => SeekFrom::Start(offset.cast_unsigned()),
                STREAM_SEEK_CUR => SeekFrom::Current(offset),
                STREAM_SEEK_END => SeekFrom::End(offset),
                _ => return Err(STG_E_SEEKERROR.into()),
            };
            if matches!(target, SeekFrom::Start(_)) && offset < 0 {
                return Err(STG_E_SEEKERROR.into());
            }
            let reached = self
                .source
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .seek(target)
                .map_err(|_| windows::core::Error::from(STG_E_SEEKERROR))?;
            if !position.is_null() {
                // SAFETY: an out value Media Foundation passed.
                unsafe { *position = reached };
            }
            Ok(())
        }

        fn SetSize(&self, _: u64) -> windows::core::Result<()> {
            Err(STG_E_ACCESSDENIED.into())
        }

        fn CopyTo(
            &self,
            _: Ref<IStream>,
            _: u64,
            _: *mut u64,
            _: *mut u64,
        ) -> windows::core::Result<()> {
            Err(E_NOTIMPL.into())
        }

        fn Commit(&self, _: &STGC) -> windows::core::Result<()> {
            Ok(())
        }

        fn Revert(&self) -> windows::core::Result<()> {
            Ok(())
        }

        fn LockRegion(&self, _: u64, _: u64, _: &LOCKTYPE) -> windows::core::Result<()> {
            Err(E_NOTIMPL.into())
        }

        fn UnlockRegion(&self, _: u64, _: u64, _: u32) -> windows::core::Result<()> {
            Err(E_NOTIMPL.into())
        }

        fn Stat(&self, statistics: *mut STATSTG, _: &STATFLAG) -> windows::core::Result<()> {
            if statistics.is_null() {
                return Err(STG_E_INVALIDPOINTER.into());
            }
            // SAFETY: an out structure Media Foundation passed; no name is given (null), so
            // there is nothing for the caller to free.
            unsafe {
                *statistics = STATSTG {
                    r#type: STGTY_STREAM.0.cast_unsigned(),
                    cbSize: self.length,
                    ..Default::default()
                };
            }
            Ok(())
        }

        fn Clone(&self) -> windows::core::Result<IStream> {
            Err(E_NOTIMPL.into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::video_file::tests::is_red;

    /// The silent red-then-blue fixture cut in fragments as YouTube serves its tracks, with an
    /// edit list starting the pictures two frames in (an encoder's B-frame delay): Media
    /// Foundation alone finds no picture in it.
    #[test]
    fn a_fragmented_movie_with_an_edit_list_plays_from_its_start() {
        const FRAGMENTED: &[u8] =
            include_bytes!("../tests/fixtures/video-h264-fragmented-edit-list-160x90.mp4");
        let mut track = SourceReaderVideoTrack::open(Arc::from(FRAGMENTED)).unwrap();
        let mut pictures = Vec::new();
        while let Some(picture) = track.next_picture().unwrap() {
            pictures.push(picture);
        }
        assert_eq!(pictures.len(), 10);
        assert_eq!(pictures[0].time, Duration::ZERO);
        assert!(is_red(&pictures[0].frame));
        assert!(!is_red(&pictures[9].frame));

        track.seek(Duration::from_millis(600)).unwrap();
        let after_seek = track.next_picture().unwrap().unwrap();
        assert!(after_seek.time <= Duration::from_millis(600));
        assert!(!is_red(&after_seek.frame));
    }

    #[test]
    fn media_foundation_times_become_durations() {
        assert_eq!(duration_of(0), Duration::ZERO);
        assert_eq!(duration_of(10_000_000), Duration::from_secs(1));
        assert_eq!(duration_of(15_000_001), Duration::new(1, 500_000_100));
    }
}
