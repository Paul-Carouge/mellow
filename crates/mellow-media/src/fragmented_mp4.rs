//! A fragmented MP4 picture track (YouTube's DASH tracks, ADR-0063) read box by box from a
//! [`Read`] and [`Seek`] source, for macOS, whose `AVFoundation` reads no byte stream of Mellow's:
//! the movie header gives the clock, the edit start and the H.264 parameter sets; each fragment's
//! header (`moof`) lists its samples, read in turn and handed to the decoder as Annex B access
//! units; the segment index (`sidx`) finds the fragment to seek to. H.264 only (`avc1`, `avc3`).
//! Every size comes from the network: each one is checked against the file and bounded.

use std::collections::VecDeque;
use std::io::{Read, Seek, SeekFrom};
use std::time::Duration;

use crate::clip_decoder::ClipError;
use crate::video_file::MAXIMUM_SOURCE_PIXELS;

/// YouTube's movie headers are under a kilobyte.
const MAXIMUM_MOVIE_HEADER_BYTES: u64 = 4 * 1024 * 1024;
/// A fragment header lists a few hundred samples (a few kilobytes); the segment index, one entry
/// per fragment.
const MAXIMUM_FRAGMENT_HEADER_BYTES: u64 = 4 * 1024 * 1024;
/// A 720p keyframe is well under a megabyte.
const MAXIMUM_SAMPLE_BYTES: u32 = 16 * 1024 * 1024;
/// YouTube's fragments hold a few seconds: about 300 pictures at 60 fps.
const MAXIMUM_FRAGMENT_SAMPLES: usize = 10_000;
/// H.264 never holds more pictures back for reordering (its largest picture buffer): past this,
/// the earliest decoded picture goes out whatever is still to come.
const MAXIMUM_REORDERED_PICTURES: usize = 16;
const ANNEX_B_START_CODE: [u8; 4] = [0, 0, 0, 1];
/// The bit of a segment index reference that points to another index rather than to media.
const INDEX_REFERENCE_BIT: u32 = 0x8000_0000;
/// `tfhd` flags.
const BASE_DATA_OFFSET_PRESENT: u32 = 0x01;
const SAMPLE_DESCRIPTION_INDEX_PRESENT: u32 = 0x02;
const DEFAULT_SAMPLE_DURATION_PRESENT: u32 = 0x08;
const DEFAULT_SAMPLE_SIZE_PRESENT: u32 = 0x10;
/// `trun` flags.
const DATA_OFFSET_PRESENT: u32 = 0x01;
const FIRST_SAMPLE_FLAGS_PRESENT: u32 = 0x04;
const SAMPLE_DURATION_PRESENT: u32 = 0x100;
const SAMPLE_SIZE_PRESENT: u32 = 0x200;
const SAMPLE_FLAGS_PRESENT: u32 = 0x400;
const SAMPLE_COMPOSITION_OFFSET_PRESENT: u32 = 0x800;
/// Where a visual sample entry's boxes start: after its fixed fields.
const VISUAL_SAMPLE_ENTRY_FIELDS_BYTES: usize = 78;

/// One access unit to decode, and when its picture shows from the start of the video.
pub(crate) struct AccessUnit {
    pub(crate) time: Duration,
    /// The parameter sets, then the sample's NAL units, each after a start code.
    pub(crate) annex_b: Vec<u8>,
}

/// The fields of a box body, read in turn.
struct Fields<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Fields<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, at: 0 }
    }

    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let taken = self.bytes.get(self.at..self.at.checked_add(count)?)?;
        self.at += count;
        Some(taken)
    }

    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.take(N)?.try_into().ok()
    }

    fn u8(&mut self) -> Option<u8> {
        self.array::<1>().map(|[byte]| byte)
    }

    fn u16(&mut self) -> Option<u16> {
        self.array().map(u16::from_be_bytes)
    }

    fn u32(&mut self) -> Option<u32> {
        self.array().map(u32::from_be_bytes)
    }

    fn u64(&mut self) -> Option<u64> {
        self.array().map(u64::from_be_bytes)
    }

    /// A full box's version and flags.
    fn version_and_flags(&mut self) -> Option<(u8, u32)> {
        let [version, flags @ ..] = self.array::<4>()?;
        let [high, middle, low] = flags;
        Some((version, u32::from_be_bytes([0, high, middle, low])))
    }
}

/// Each box of `bytes`: its type and body.
fn boxes(bytes: &[u8]) -> impl Iterator<Item = ([u8; 4], &[u8])> {
    let mut at = 0_usize;
    std::iter::from_fn(move || {
        let mut fields = Fields::new(bytes.get(at..)?);
        let size = fields.u32()?;
        let kind = fields.array::<4>()?;
        let (size, header_length) = match size {
            0 => (bytes.len() - at, 8),
            1 => (usize::try_from(fields.u64()?).ok()?, 16),
            size => (usize::try_from(size).ok()?, 8),
        };
        // A size smaller than its header gives an empty range: the walk stops there.
        let body = bytes.get(at.checked_add(header_length)?..at.checked_add(size)?)?;
        at += size;
        Some((kind, body))
    })
}

fn child(bytes: &[u8], wanted: [u8; 4]) -> Option<&[u8]> {
    boxes(bytes)
        .find(|(kind, _)| *kind == wanted)
        .map(|(_, body)| body)
}

fn duration_of(units: u64, timescale: u32) -> Duration {
    let nanoseconds = u128::from(units) * 1_000_000_000 / u128::from(timescale.max(1));
    Duration::from_nanos(u64::try_from(nanoseconds).unwrap_or(u64::MAX))
}

/// What the movie header says of the picture track.
#[derive(Debug)]
struct MovieHeader {
    track_id: u32,
    timescale: u32,
    /// The first shown time on the track's clock (its edit's media time): an encoder's B-frame
    /// delay, taken off every picture's time.
    edit_start: u64,
    duration: Option<Duration>,
    /// The sequence and picture parameter sets, as Annex B.
    parameter_sets: Vec<u8>,
    /// The length field before each NAL unit of a sample: 1, 2 or 4 bytes.
    nal_length_bytes: usize,
    default_sample_duration: u32,
    default_sample_size: u32,
}

/// The movie header of a fragmented movie with an H.264 picture track; `Unsupported` for any
/// other movie or codec, `Corrupt` when its boxes do not hold together.
fn movie_header(movie: &[u8]) -> Result<MovieHeader, ClipError> {
    // Only fragmented movies: a whole one's samples are in tables this reader does not read.
    let movie_extends = child(movie, *b"mvex").ok_or(ClipError::Unsupported)?;
    let track = boxes(movie)
        .filter(|(kind, _)| kind == b"trak")
        .map(|(_, track)| track)
        .find(|track| {
            child(track, *b"mdia")
                .and_then(|media| child(media, *b"hdlr"))
                .and_then(|handler| handler.get(8..12))
                == Some(b"vide".as_slice())
        })
        .ok_or(ClipError::Unsupported)?;
    let track_id = child(track, *b"tkhd")
        .and_then(|header| {
            let mut fields = Fields::new(header);
            let (version, _) = fields.version_and_flags()?;
            fields.take(if version == 1 { 16 } else { 8 })?;
            fields.u32()
        })
        .ok_or(ClipError::Corrupt)?;
    let media = child(track, *b"mdia").ok_or(ClipError::Corrupt)?;
    let (timescale, duration_units) = child(media, *b"mdhd")
        .and_then(|header| {
            let mut fields = Fields::new(header);
            let (version, _) = fields.version_and_flags()?;
            if version == 1 {
                fields.take(16)?;
                Some((fields.u32()?, fields.u64()?))
            } else {
                fields.take(8)?;
                Some((fields.u32()?, u64::from(fields.u32()?)))
            }
        })
        .filter(|(timescale, _)| *timescale > 0)
        .ok_or(ClipError::Corrupt)?;
    let edit_start = child(track, *b"edts")
        .and_then(|edits| child(edits, *b"elst"))
        .and_then(first_media_time)
        .unwrap_or(0);
    let (entry_kind, entry) = child(media, *b"minf")
        .and_then(|information| child(information, *b"stbl"))
        .and_then(|table| child(table, *b"stsd"))
        .and_then(|descriptions| boxes(descriptions.get(8..)?).next())
        .ok_or(ClipError::Corrupt)?;
    if !matches!(&entry_kind, b"avc1" | b"avc3") {
        return Err(ClipError::Unsupported);
    }
    let mut size = Fields::new(entry.get(24..).ok_or(ClipError::Corrupt)?);
    let (width, height) = (size.u16(), size.u16());
    let pixels = u64::from(width.unwrap_or(0)) * u64::from(height.unwrap_or(0));
    if pixels == 0 || pixels > MAXIMUM_SOURCE_PIXELS {
        return Err(ClipError::Unsupported);
    }
    let (parameter_sets, nal_length_bytes) = entry
        .get(VISUAL_SAMPLE_ENTRY_FIELDS_BYTES..)
        .and_then(|boxes| child(boxes, *b"avcC"))
        .and_then(avc_configuration)
        .ok_or(ClipError::Corrupt)?;
    // `trex`: the track's defaults for fragments that leave them out.
    let defaults = boxes(movie_extends)
        .filter(|(kind, _)| kind == b"trex")
        .find_map(|(_, defaults)| {
            let mut fields = Fields::new(defaults);
            fields.version_and_flags()?;
            (fields.u32()? == track_id).then_some(())?;
            fields.u32()?;
            Some((fields.u32()?, fields.u32()?))
        });
    let (default_sample_duration, default_sample_size) = defaults.unwrap_or((0, 0));
    // An unknown length is written as zero or all ones.
    let duration =
        (duration_units > 0 && duration_units != u64::from(u32::MAX) && duration_units != u64::MAX)
            .then(|| duration_of(duration_units.saturating_sub(edit_start), timescale));
    Ok(MovieHeader {
        track_id,
        timescale,
        edit_start,
        duration,
        parameter_sets,
        nal_length_bytes,
        default_sample_duration,
        default_sample_size,
    })
}

/// The first edit's media time in an `elst` body, when it starts on media.
fn first_media_time(edit_list: &[u8]) -> Option<u64> {
    let mut fields = Fields::new(edit_list);
    let (version, _) = fields.version_and_flags()?;
    fields.u32()?;
    let media_time = if version == 1 {
        fields.u64()?;
        i64::from_be_bytes(fields.array()?)
    } else {
        fields.u32()?;
        i64::from(i32::from_be_bytes(fields.array()?))
    };
    // -1 is an empty edit (a delay before the media), not a start in it.
    u64::try_from(media_time).ok()
}

/// The parameter sets of an `avcC` box as Annex B, and the length of its NAL length fields.
fn avc_configuration(configuration: &[u8]) -> Option<(Vec<u8>, usize)> {
    let mut fields = Fields::new(configuration);
    // Version, profile, compatibility, level.
    fields.take(4)?;
    let nal_length_bytes = usize::from(fields.u8()? & 0b11) + 1;
    if nal_length_bytes == 3 {
        return None;
    }
    let mut parameter_sets = Vec::new();
    let sequence_count = fields.u8()? & 0b1_1111;
    for _ in 0..sequence_count {
        let length = usize::from(fields.u16()?);
        parameter_sets.extend_from_slice(&ANNEX_B_START_CODE);
        parameter_sets.extend_from_slice(fields.take(length)?);
    }
    let picture_count = fields.u8()?;
    for _ in 0..picture_count {
        let length = usize::from(fields.u16()?);
        parameter_sets.extend_from_slice(&ANNEX_B_START_CODE);
        parameter_sets.extend_from_slice(fields.take(length)?);
    }
    (sequence_count > 0 && picture_count > 0).then_some((parameter_sets, nal_length_bytes))
}

/// A fragment the segment index points to, and when its first picture shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct IndexEntry {
    time: Duration,
    offset: u64,
}

/// The entries of a `sidx` body whose box ends at `anchor`; `None` for an index of indexes,
/// which is not followed (fragments are then found by reading their headers).
fn segment_index(index: &[u8], anchor: u64) -> Option<Vec<IndexEntry>> {
    let mut fields = Fields::new(index);
    let (version, _) = fields.version_and_flags()?;
    // The reference id.
    fields.u32()?;
    let timescale = fields.u32().filter(|timescale| *timescale > 0)?;
    let (mut time, first_offset) = if version == 0 {
        (u64::from(fields.u32()?), u64::from(fields.u32()?))
    } else {
        (fields.u64()?, fields.u64()?)
    };
    // Reserved.
    fields.u16()?;
    let count = fields.u16()?;
    let mut offset = anchor.checked_add(first_offset)?;
    let mut entries = Vec::with_capacity(usize::from(count));
    for _ in 0..count {
        let reference = fields.u32()?;
        let duration = fields.u32()?;
        // Whether and how it starts on a keyframe.
        fields.u32()?;
        if reference & INDEX_REFERENCE_BIT != 0 {
            return None;
        }
        entries.push(IndexEntry {
            time: duration_of(time, timescale),
            offset,
        });
        offset = offset.checked_add(u64::from(reference))?;
        time = time.checked_add(u64::from(duration))?;
    }
    Some(entries)
}

/// The NAL units of an MP4 sample, each after a start code, behind `parameter_sets`.
fn annex_b(parameter_sets: &[u8], sample: &[u8], nal_length_bytes: usize) -> Option<Vec<u8>> {
    let mut unit = Vec::with_capacity(parameter_sets.len() + sample.len() + 16);
    unit.extend_from_slice(parameter_sets);
    let mut rest = sample;
    while !rest.is_empty() {
        let (length, after) = rest.split_at_checked(nal_length_bytes)?;
        let length = length
            .iter()
            .fold(0_usize, |total, byte| (total << 8) | usize::from(*byte));
        let (nal_unit, after) = after.split_at_checked(length)?;
        unit.extend_from_slice(&ANNEX_B_START_CODE);
        unit.extend_from_slice(nal_unit);
        rest = after;
    }
    Some(unit)
}

/// A top-level box: its type, where its body starts and where it ends.
struct BoxHeader {
    kind: [u8; 4],
    start: u64,
    body_start: u64,
    end: u64,
}

/// The header of the box at `at`, read from `source`; `None` past the last box.
fn read_box_header(
    source: &mut (impl Read + Seek),
    at: u64,
    length: u64,
) -> Result<Option<BoxHeader>, ClipError> {
    if at.checked_add(8).is_none_or(|end| end > length) {
        return Ok(None);
    }
    source.seek(SeekFrom::Start(at)).map_err(unreadable)?;
    let mut header = [0_u8; 8];
    source.read_exact(&mut header).map_err(unreadable)?;
    let kind = [header[4], header[5], header[6], header[7]];
    let (size, header_length) =
        match u32::from_be_bytes([header[0], header[1], header[2], header[3]]) {
            0 => (length - at, 8),
            1 => {
                let mut large_size = [0_u8; 8];
                source.read_exact(&mut large_size).map_err(unreadable)?;
                (u64::from_be_bytes(large_size), 16)
            }
            size => (u64::from(size), 8),
        };
    // Sizes come from the file: a crafted one can neither go back to an earlier box nor past
    // the end.
    let end = at
        .checked_add(size)
        .filter(|end| size >= header_length && *end <= length)
        .ok_or(ClipError::Corrupt)?;
    Ok(Some(BoxHeader {
        kind,
        start: at,
        body_start: at + header_length,
        end,
    }))
}

/// The body of the box whose header was just read, when it is at most `limit` bytes.
fn read_body(source: &mut impl Read, header: &BoxHeader, limit: u64) -> Result<Vec<u8>, ClipError> {
    let size = header.end - header.body_start;
    if size > limit {
        return Err(ClipError::Unsupported);
    }
    let mut body = vec![0; usize::try_from(size).map_err(|_| ClipError::Unsupported)?];
    source.read_exact(&mut body).map_err(unreadable)?;
    Ok(body)
}

// `map_err` hands the error over.
#[allow(clippy::needless_pass_by_value)]
fn unreadable(error: std::io::Error) -> ClipError {
    tracing::debug!(%error, "a streamed picture track could not be read");
    ClipError::Corrupt
}

/// A sample of the fragment being read.
#[derive(Debug, Clone, Copy)]
struct Sample {
    offset: u64,
    size: u32,
    time: Duration,
}

/// A fragmented picture track's access units, in decode order.
pub(crate) struct PictureTrack<S> {
    source: S,
    length: u64,
    movie: MovieHeader,
    /// From the segment index, when the file has a usable one.
    index: Vec<IndexEntry>,
    first_fragment: u64,
    /// Where the next top-level box starts: the search for the next fragment goes on from here.
    next_box: u64,
    /// What is left of the current fragment.
    samples: VecDeque<Sample>,
}

impl<S: Read + Seek> PictureTrack<S> {
    /// Reads the boxes up to the first fragment (the movie header and the segment index come
    /// first in a streamed track, so nothing is read ahead).
    pub(crate) fn open(mut source: S, length: u64) -> Result<Self, ClipError> {
        let mut at = 0;
        let mut movie = None;
        let mut index = Vec::new();
        loop {
            let header = read_box_header(&mut source, at, length)?.ok_or(ClipError::Unsupported)?;
            match &header.kind {
                b"moov" => {
                    let body = read_body(&mut source, &header, MAXIMUM_MOVIE_HEADER_BYTES)?;
                    movie = Some(movie_header(&body)?);
                }
                b"sidx" if index.is_empty() => {
                    let body = read_body(&mut source, &header, MAXIMUM_FRAGMENT_HEADER_BYTES)?;
                    index = segment_index(&body, header.end).unwrap_or_default();
                }
                b"moof" => break,
                // Media before any fragment: a whole movie, not a fragmented one.
                b"mdat" => return Err(ClipError::Unsupported),
                _ => {}
            }
            at = header.end;
        }
        Ok(Self {
            source,
            length,
            movie: movie.ok_or(ClipError::Unsupported)?,
            index,
            first_fragment: at,
            next_box: at,
            samples: VecDeque::new(),
        })
    }

    pub(crate) fn duration(&self) -> Option<Duration> {
        self.movie.duration
    }

    /// The next access unit in decode order; `None` at the end.
    pub(crate) fn next_access_unit(&mut self) -> Result<Option<AccessUnit>, ClipError> {
        if self.samples.is_empty() && !self.next_fragment()? {
            return Ok(None);
        }
        let Some(sample) = self.samples.pop_front() else {
            return Ok(None);
        };
        self.source
            .seek(SeekFrom::Start(sample.offset))
            .map_err(unreadable)?;
        let mut bytes = vec![0; usize::try_from(sample.size).map_err(|_| ClipError::Corrupt)?];
        self.source.read_exact(&mut bytes).map_err(unreadable)?;
        let annex_b = annex_b(
            &self.movie.parameter_sets,
            &bytes,
            self.movie.nal_length_bytes,
        )
        .ok_or(ClipError::Corrupt)?;
        Ok(Some(AccessUnit {
            time: sample.time,
            annex_b,
        }))
    }

    /// When the earliest picture still to be read from the current fragment shows; `None` once
    /// the fragment is read.
    fn earliest_time_to_come(&self) -> Option<Duration> {
        self.samples.iter().map(|sample| sample.time).min()
    }

    /// The next access units come from the fragment that shows `position`, or the one before.
    pub(crate) fn seek(&mut self, position: Duration) -> Result<(), ClipError> {
        let start = if self.index.is_empty() {
            self.fragment_found_by_reading(position)?
        } else {
            self.index
                .iter()
                .take_while(|entry| entry.time <= position)
                .last()
                .or(self.index.first())
                .map_or(self.first_fragment, |entry| entry.offset)
        };
        self.samples.clear();
        self.next_box = start;
        Ok(())
    }

    /// Without a segment index, the fragments' headers are read from the first one on until one
    /// starts after `position`. shortcut: a request per fragment over the network; YouTube's
    /// tracks all have an index, so only other files take this path.
    fn fragment_found_by_reading(&mut self, position: Duration) -> Result<u64, ClipError> {
        let mut start = self.first_fragment;
        self.next_box = self.first_fragment;
        loop {
            let at = self.next_box;
            if !self.next_fragment()?
                || self
                    .earliest_time_to_come()
                    .is_some_and(|time| time > position)
            {
                return Ok(start);
            }
            start = at;
            self.samples.clear();
        }
    }

    /// Reads the next fragment's header and lists its samples; `false` past the last one.
    fn next_fragment(&mut self) -> Result<bool, ClipError> {
        while let Some(header) = read_box_header(&mut self.source, self.next_box, self.length)? {
            self.next_box = header.end;
            if &header.kind != b"moof" {
                continue;
            }
            let body = read_body(&mut self.source, &header, MAXIMUM_FRAGMENT_HEADER_BYTES)?;
            // Its media usually follows: stepped over now, while it is here, rather than after
            // its pictures, which would mean going back over them for its header.
            if let Some(data) = read_box_header(&mut self.source, header.end, self.length)?
                && &data.kind == b"mdat"
            {
                self.next_box = data.end;
            }
            self.list_samples(&body, header.start)
                .ok_or(ClipError::Corrupt)?;
            if !self.samples.is_empty() {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Lists the samples of the picture track in a `moof` body that starts at `moof_start`.
    fn list_samples(&mut self, fragment: &[u8], moof_start: u64) -> Option<()> {
        for (_, track) in boxes(fragment).filter(|(kind, _)| kind == b"traf") {
            let mut header = Fields::new(child(track, *b"tfhd")?);
            let (_, flags) = header.version_and_flags()?;
            if header.u32()? != self.movie.track_id {
                continue;
            }
            // shortcut: without an explicit base, data is counted from the fragment's start (the
            // `default-base-is-moof` rule YouTube's and FFmpeg's fragments use); the older rule
            // for a second track fragment is not followed.
            let base = if flags & BASE_DATA_OFFSET_PRESENT == 0 {
                moof_start
            } else {
                header.u64()?
            };
            if flags & SAMPLE_DESCRIPTION_INDEX_PRESENT != 0 {
                header.u32()?;
            }
            let default_duration = if flags & DEFAULT_SAMPLE_DURATION_PRESENT == 0 {
                self.movie.default_sample_duration
            } else {
                header.u32()?
            };
            let default_size = if flags & DEFAULT_SAMPLE_SIZE_PRESENT == 0 {
                self.movie.default_sample_size
            } else {
                header.u32()?
            };
            // Each fragment says when it starts: one that does not cannot be placed after a seek.
            let mut decode_time = child(track, *b"tfdt").and_then(|time| {
                let mut fields = Fields::new(time);
                let (version, _) = fields.version_and_flags()?;
                if version == 1 {
                    fields.u64()
                } else {
                    fields.u32().map(u64::from)
                }
            })?;
            let mut data = base;
            for (_, run) in boxes(track).filter(|(kind, _)| kind == b"trun") {
                data = self.list_run(
                    run,
                    (base, data),
                    &mut decode_time,
                    (default_duration, default_size),
                )?;
            }
        }
        Some(())
    }

    /// Lists a `trun`'s samples, the first decoded at `decode_time` (moved past the last);
    /// returns where its data ends, where the next run's continues.
    fn list_run(
        &mut self,
        run: &[u8],
        (base, continuing_at): (u64, u64),
        decode_time: &mut u64,
        (default_duration, default_size): (u32, u32),
    ) -> Option<u64> {
        let mut fields = Fields::new(run);
        let (version, flags) = fields.version_and_flags()?;
        let count = usize::try_from(fields.u32()?).ok()?;
        if self.samples.len().checked_add(count)? > MAXIMUM_FRAGMENT_SAMPLES {
            return None;
        }
        let mut offset = if flags & DATA_OFFSET_PRESENT == 0 {
            continuing_at
        } else {
            base.checked_add_signed(i64::from(i32::from_be_bytes(fields.array()?)))?
        };
        if flags & FIRST_SAMPLE_FLAGS_PRESENT != 0 {
            fields.u32()?;
        }
        for _ in 0..count {
            let duration = if flags & SAMPLE_DURATION_PRESENT == 0 {
                default_duration
            } else {
                fields.u32()?
            };
            let size = if flags & SAMPLE_SIZE_PRESENT == 0 {
                default_size
            } else {
                fields.u32()?
            };
            if flags & SAMPLE_FLAGS_PRESENT != 0 {
                fields.u32()?;
            }
            let composition_offset = if flags & SAMPLE_COMPOSITION_OFFSET_PRESENT == 0 {
                0
            } else if version == 0 {
                i64::from(fields.u32()?)
            } else {
                i64::from(i32::from_be_bytes(fields.array()?))
            };
            let end = offset
                .checked_add(u64::from(size))
                .filter(|end| *end <= self.length && size <= MAXIMUM_SAMPLE_BYTES)?;
            let shown_at = i128::from(*decode_time) + i128::from(composition_offset)
                - i128::from(self.movie.edit_start);
            self.samples.push_back(Sample {
                offset,
                size,
                time: duration_of(
                    u64::try_from(shown_at.max(0)).unwrap_or(u64::MAX),
                    self.movie.timescale,
                ),
            });
            offset = end;
            *decode_time = decode_time.saturating_add(u64::from(duration));
        }
        Some(offset)
    }
}

/// A picture track's pictures in display order: the decoder gives each access unit's picture in
/// decode order (`VideoToolbox` without temporal processing), and a picture goes out once every
/// sample still to decode in its fragment shows later. Fragments start on a keyframe that no
/// earlier picture follows, so pictures are never held across them.
pub(crate) struct DisplayOrderedPictures<S, P> {
    track: PictureTrack<S>,
    decoded: Vec<(Duration, P)>,
}

impl<S: Read + Seek, P> DisplayOrderedPictures<S, P> {
    pub(crate) fn new(track: PictureTrack<S>) -> Self {
        Self {
            track,
            decoded: Vec::new(),
        }
    }

    pub(crate) fn duration(&self) -> Option<Duration> {
        self.track.duration()
    }

    /// The next picture and when it shows; `None` at the end. `decode` turns an access unit
    /// into its picture (`None` when it shows none).
    pub(crate) fn next_picture(
        &mut self,
        mut decode: impl FnMut(&[u8]) -> Result<Option<P>, ClipError>,
    ) -> Result<Option<(Duration, P)>, ClipError> {
        loop {
            if let Some(picture) = self.take_ready() {
                return Ok(Some(picture));
            }
            let Some(unit) = self.track.next_access_unit()? else {
                return Ok(self.take_earliest());
            };
            if let Some(picture) = decode(&unit.annex_b)? {
                self.decoded.push((unit.time, picture));
            }
        }
    }

    /// The earliest decoded picture, once nothing left to decode shows before it.
    fn take_ready(&mut self) -> Option<(Duration, P)> {
        let earliest = self.decoded.iter().map(|(time, _)| *time).min()?;
        let is_ready = self.decoded.len() > MAXIMUM_REORDERED_PICTURES
            || self
                .track
                .earliest_time_to_come()
                .is_none_or(|next| earliest <= next);
        if is_ready { self.take_earliest() } else { None }
    }

    fn take_earliest(&mut self) -> Option<(Duration, P)> {
        let index = self
            .decoded
            .iter()
            .enumerate()
            .min_by_key(|(_, (time, _))| *time)
            .map(|(index, _)| index)?;
        Some(self.decoded.swap_remove(index))
    }

    /// The next pictures start at the fragment that shows `position`, or the one before.
    pub(crate) fn seek(&mut self, position: Duration) -> Result<(), ClipError> {
        self.decoded.clear();
        self.track.seek(position)
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    /// Ten High profile pictures with B-frames, 160 × 90, red for half a second then blue, in
    /// two fragments, with an edit list (see `docs/development-notes.md`).
    const FRAGMENTED: &[u8] =
        include_bytes!("../tests/fixtures/video-h264-fragmented-edit-list-160x90.mp4");
    const WHOLE: &[u8] = include_bytes!("../tests/fixtures/video-h264-silent-160x90.mp4");

    fn open(bytes: &[u8]) -> Result<PictureTrack<Cursor<&[u8]>>, ClipError> {
        PictureTrack::open(Cursor::new(bytes), bytes.len() as u64)
    }

    fn mp4_box(kind: [u8; 4], body: &[u8]) -> Vec<u8> {
        let mut bytes = u32::try_from(body.len() + 8)
            .expect("a small box")
            .to_be_bytes()
            .to_vec();
        bytes.extend_from_slice(&kind);
        bytes.extend_from_slice(body);
        bytes
    }

    /// Every picture of the fixture, decoded by a stand-in that numbers them in decode order.
    fn shown_in_order(track: PictureTrack<Cursor<&[u8]>>) -> Vec<(Duration, usize)> {
        let mut pictures = DisplayOrderedPictures::new(track);
        let mut decoded = 0;
        let mut shown = Vec::new();
        while let Some(picture) = pictures
            .next_picture(|unit| {
                assert!(unit.starts_with(&ANNEX_B_START_CODE));
                decoded += 1;
                Ok(Some(decoded))
            })
            .expect("a picture")
        {
            shown.push(picture);
        }
        shown
    }

    #[test]
    fn the_fragmented_fixture_gives_its_ten_pictures_in_display_order() {
        let track = open(FRAGMENTED).expect("a fragmented H.264 track");
        assert_eq!(track.movie.nal_length_bytes, 4);
        assert_eq!(track.index, Vec::new());
        let shown = shown_in_order(track);
        let times: Vec<Duration> = shown.iter().map(|(time, _)| *time).collect();
        let expected: Vec<Duration> = (0..10)
            .map(|tenth| Duration::from_millis(tenth * 100))
            .collect();
        // The edit list's B-frame delay is taken off: the first picture shows at zero.
        assert_eq!(times, expected);
        // B-frames: the decode order differs from the display order.
        let decode_order: Vec<usize> = shown.iter().map(|(_, decoded)| *decoded).collect();
        assert_ne!(decode_order, (1..=10).collect::<Vec<_>>());
    }

    #[test]
    fn the_duration_is_the_media_header_s_less_the_edit_start() {
        // FFmpeg writes no length in a fragmented movie's media header: none is told.
        let track = open(FRAGMENTED).expect("a fragmented H.264 track");
        assert_eq!(DisplayOrderedPictures::<_, ()>::new(track).duration(), None);
        // The fixture's media header (10 240 Hz) told 1.2 s, of which 0.2 s is the edit start.
        let mut told = FRAGMENTED.to_vec();
        let duration_at = 288 + 8 + 16;
        assert_eq!(&told[288 + 4..288 + 8], b"mdhd");
        told[duration_at..duration_at + 4].copy_from_slice(&12_288_u32.to_be_bytes());
        let track = open(&told).expect("a fragmented H.264 track");
        assert_eq!(track.duration(), Some(Duration::from_secs(1)));
    }

    #[test]
    fn each_access_unit_starts_with_the_parameter_sets() {
        let mut track = open(FRAGMENTED).expect("a fragmented H.264 track");
        let unit = track
            .next_access_unit()
            .expect("readable")
            .expect("a first unit");
        let types: Vec<u8> = crate::h264::nal_units(&unit.annex_b)
            .filter_map(crate::h264::nal_unit_type)
            .collect();
        // Sequence and picture parameter sets, then the keyframe's slice (5).
        assert_eq!(&types[..2], &[7, 8]);
        assert!(types.contains(&5));
    }

    #[test]
    fn a_seek_restarts_at_the_fragment_that_shows_the_position() {
        let track = open(FRAGMENTED).expect("a fragmented H.264 track");
        let mut pictures = DisplayOrderedPictures::new(track);
        let next = |pictures: &mut DisplayOrderedPictures<Cursor<&[u8]>, ()>| {
            pictures
                .next_picture(|_| Ok(Some(())))
                .expect("readable")
                .map(|(time, ())| time)
        };
        pictures.seek(Duration::from_millis(700)).expect("a seek");
        let first_after_seek = next(&mut pictures).expect("a picture");
        assert!(first_after_seek <= Duration::from_millis(700));
        pictures.seek(Duration::ZERO).expect("a seek back");
        assert_eq!(next(&mut pictures), Some(Duration::ZERO));
    }

    #[test]
    fn a_whole_movie_or_another_codec_is_unsupported() {
        assert!(matches!(open(WHOLE), Err(ClipError::Unsupported)));
        assert!(open(b"not a movie at all").is_err());
    }

    #[test]
    fn a_fragment_cannot_point_past_the_file() {
        // The fixture cut inside its last fragment's media: that fragment's samples are refused.
        let cut = &FRAGMENTED[..FRAGMENTED.len() - 40];
        let track = PictureTrack::open(Cursor::new(cut), cut.len() as u64).expect("its header");
        let mut pictures = DisplayOrderedPictures::new(track);
        let result = std::iter::from_fn(|| match pictures.next_picture(|_| Ok(Some(()))) {
            Ok(Some(_)) => Some(Ok(())),
            Ok(None) => None,
            Err(error) => Some(Err(error)),
        })
        .find(Result::is_err);
        assert!(matches!(result, Some(Err(ClipError::Corrupt))));
    }

    #[test]
    fn a_fragment_that_does_not_say_when_it_starts_is_refused() {
        // The first fragment's `tfdt` (at 894 in the fixture) renamed `free`.
        let mut untimed = FRAGMENTED.to_vec();
        assert_eq!(&untimed[894 + 4..894 + 8], b"tfdt");
        untimed[894 + 4..894 + 8].copy_from_slice(b"free");
        let mut track = open(&untimed).expect("its header");
        assert!(matches!(track.next_access_unit(), Err(ClipError::Corrupt)));
    }

    #[test]
    fn the_segment_index_lists_each_fragment_with_its_start() {
        // Version 0, reference 1, a 1000 Hz clock, first shown at 0, 12 bytes after the index.
        let mut index = vec![0, 0, 0, 0];
        for field in [1_u32, 1000, 0, 12] {
            index.extend_from_slice(&field.to_be_bytes());
        }
        index.extend_from_slice(&[0, 0, 0, 2]);
        for (size, duration) in [(500_u32, 2000_u32), (600, 1500)] {
            index.extend_from_slice(&size.to_be_bytes());
            index.extend_from_slice(&duration.to_be_bytes());
            index.extend_from_slice(&0x9000_0000_u32.to_be_bytes());
        }
        assert_eq!(
            segment_index(&index, 100),
            Some(vec![
                IndexEntry {
                    time: Duration::ZERO,
                    offset: 112
                },
                IndexEntry {
                    time: Duration::from_secs(2),
                    offset: 612
                },
            ])
        );
        // An index of indexes is not followed.
        let at = index.len() - 12;
        index[at] |= 0x80;
        assert_eq!(segment_index(&index, 100), None);
    }

    #[test]
    fn seeking_with_an_index_starts_at_the_entry_at_or_before_the_position() {
        // The fixture with a segment index inserted before its first fragment: one entry per
        // fragment, the second starting at half a second.
        let first_fragment = open(FRAGMENTED).expect("the fixture").first_fragment;
        let first = usize::try_from(first_fragment).expect("small");
        let second = first
            + usize::try_from(u32::from_be_bytes(
                FRAGMENTED[first..first + 4].try_into().expect("a size"),
            ))
            .expect("small");
        let second = second
            + usize::try_from(u32::from_be_bytes(
                FRAGMENTED[second..second + 4].try_into().expect("a size"),
            ))
            .expect("small");
        let mut index = vec![0, 0, 0, 0];
        for field in [1_u32, 10, 0, 0] {
            index.extend_from_slice(&field.to_be_bytes());
        }
        index.extend_from_slice(&[0, 0, 0, 2]);
        for (size, duration) in [(second - first, 5_usize), (FRAGMENTED.len() - second, 5)] {
            index.extend_from_slice(&u32::try_from(size).expect("small").to_be_bytes());
            index.extend_from_slice(&u32::try_from(duration).expect("small").to_be_bytes());
            index.extend_from_slice(&0x9000_0000_u32.to_be_bytes());
        }
        let mut file = FRAGMENTED[..first].to_vec();
        file.extend_from_slice(&mp4_box(*b"sidx", &index));
        file.extend_from_slice(&FRAGMENTED[first..]);
        let mut track = open(&file).expect("the fixture with an index");
        assert_eq!(track.index.len(), 2);
        track.seek(Duration::from_millis(800)).expect("a seek");
        let unit = track.next_access_unit().expect("readable").expect("a unit");
        assert_eq!(unit.time, Duration::from_millis(500));
        track.seek(Duration::from_millis(100)).expect("a seek");
        let unit = track.next_access_unit().expect("readable").expect("a unit");
        assert_eq!(unit.time, Duration::ZERO);
    }

    #[test]
    fn mp4_samples_become_annex_b_behind_the_parameter_sets() {
        let parameter_sets = [0, 0, 0, 1, 0x67, 1, 0, 0, 0, 1, 0x68, 2];
        let sample = [0, 2, 0x65, 9, 0, 1, 0x06];
        assert_eq!(
            annex_b(&parameter_sets, &sample, 2),
            Some(
                [
                    parameter_sets.as_slice(),
                    &[0, 0, 0, 1, 0x65, 9, 0, 0, 0, 1, 0x06]
                ]
                .concat()
            )
        );
        // A length past the sample's end.
        assert_eq!(annex_b(&parameter_sets, &[0, 9, 0x65], 2), None);
    }

    #[test]
    fn the_avc_configuration_gives_its_parameter_sets() {
        let configuration = [1, 100, 0, 31, 0xff, 0xe1, 0, 2, 0x67, 1, 1, 0, 1, 0x68];
        assert_eq!(
            avc_configuration(&configuration),
            Some((vec![0, 0, 0, 1, 0x67, 1, 0, 0, 0, 1, 0x68], 4))
        );
        // Three-byte lengths do not exist; a missing picture parameter set is refused.
        let mut three = configuration;
        three[4] = 0xfe;
        assert_eq!(avc_configuration(&three), None);
        assert_eq!(avc_configuration(&configuration[..11]), None);
    }

    /// The real decoder of this system reads the access units (`VideoToolbox` on macOS, Media
    /// Foundation on Windows, FFmpeg on Linux): the conversion to Annex B is what it expects.
    #[test]
    fn the_systems_decoder_reads_the_access_units() {
        let mut track = open(FRAGMENTED).expect("a fragmented H.264 track");
        let Ok(mut decoder) = crate::h264::H264Decoder::new() else {
            // No H.264 decoder on this machine (a CI runner without one).
            return;
        };
        let mut pictures = 0;
        while let Some(unit) = track.next_access_unit().expect("readable") {
            if decoder.decode(&unit.annex_b).expect("decoded").is_some() {
                pictures += 1;
            }
        }
        assert!(pictures > 0);
    }
}
