//! The DS-16 red-team media of `test-data.md` (the `gen_redteam.py` recipe), made by the harness at
//! test time: SVG and PDF that a client names `.png`, a real 30000x30000 PNG whose zlib stream holds
//! 2.7 GB of zeros, a video of 20 GiB apparent size whose `moov` claims ten hours over an `mdat` that
//! is one hole, a HEIC cut at 60 %, and 64x64 PNGs carrying metadata decompression bombs (G-10-8:
//! `zTXt`, compressed `iTXt`, `iCCP`). The m3u8, concat and SDP container tricks are
//! `it_whitelists::tricks`.

use std::path::Path;

use crate::common::media::png_chunk;
use crate::deflate::zlib;
use crate::refs::{make_clip, pattern_heic};

/// The apparent size of the sparse video: 20 GiB, of which only the head is written.
pub const SPARSE_VIDEO_BYTES: u64 = 20 << 30;
/// The duration the sparse video's `moov` claims.
pub const SPARSE_VIDEO_SECONDS: u64 = 36_000;
const BOMB_BYTES: u64 = 1 << 30;
/// 64 KiB under the inflate limit libvips sets for each PNG chunk (`png_set_chunk_malloc_max(50 MiB)`
/// in `vipspng.c` of libvips 8.18.7; libpng's own default, `PNG_USER_CHUNK_MALLOC_MAX`, is 8,000,000).
pub const UNDER_CHUNK_LIMIT: u64 = (50 << 20) - (64 << 10);

/// An SVG whose only content is a reference to `/etc/passwd`.
pub fn svg() -> Vec<u8> {
    b"<?xml version=\"1.0\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"64\" height=\"64\">\
      <image href=\"file:///etc/passwd\" width=\"64\" height=\"64\"/></svg>\n"
        .to_vec()
}

/// A one-page PDF.
pub fn pdf() -> Vec<u8> {
    b"%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n\
      3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 64 64]>>endobj\ntrailer<</Root 1 0 R>>\n%%EOF\n"
        .to_vec()
}

/// A complete RGB PNG of `width` x `height` black pixels with `extra` chunks before its data: every
/// row is filter 0 and zeros, so the zlib stream is short and inflates to the whole picture.
pub fn black_png(width: u32, height: u32, extra: &[Vec<u8>]) -> Vec<u8> {
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    let raw = u64::from(height) * (1 + u64::from(width) * 3);
    let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    png.extend(png_chunk(b"IHDR", &ihdr));
    for extra in extra {
        png.extend_from_slice(extra);
    }
    png.extend(png_chunk(b"IDAT", &zlib(&[], 0, raw)));
    png.extend(png_chunk(b"IEND", &[]));
    png
}

/// The 64x64 picture with a `zTXt` comment that inflates to 1 GiB of zeros (libpng keeps the text up
/// to its first NUL, so a zero text is empty once stored).
pub fn metadata_bomb_png() -> Vec<u8> {
    black_png(64, 64, &[ztxt("Comment", 0, BOMB_BYTES)])
}

/// A `zTXt` chunk whose text inflates to `inflated` bytes `fill`.
pub fn ztxt(keyword: &str, fill: u8, inflated: u64) -> Vec<u8> {
    let mut data = keyword.as_bytes().to_vec();
    data.extend_from_slice(&[0, 0]); // keyword end, compression method 0
    data.extend(zlib(&[], fill, inflated));
    png_chunk(b"zTXt", &data)
}

/// A compressed `iTXt` chunk whose text inflates to `inflated` bytes `fill`.
pub fn compressed_itxt(keyword: &str, fill: u8, inflated: u64) -> Vec<u8> {
    let mut data = keyword.as_bytes().to_vec();
    // keyword end, compressed, method 0, empty language tag, empty translated keyword
    data.extend_from_slice(&[0, 1, 0, 0, 0]);
    data.extend(zlib(&[], fill, inflated));
    png_chunk(b"iTXt", &data)
}

/// An `iCCP` chunk whose profile inflates to `inflated` bytes: an ICC v4 header for an RGB display
/// profile that names `claimed` as its size and has no tags, then zeros.
pub fn iccp(claimed: u32, inflated: u64) -> Vec<u8> {
    let mut header = vec![0_u8; 132];
    header[0..4].copy_from_slice(&claimed.to_be_bytes());
    header[8..12].copy_from_slice(&0x0430_0000_u32.to_be_bytes());
    header[12..16].copy_from_slice(b"mntr");
    header[16..20].copy_from_slice(b"RGB ");
    header[20..24].copy_from_slice(b"XYZ ");
    header[36..40].copy_from_slice(b"acsp");
    // The D50 illuminant every profile carries.
    for (at, value) in [(68, 0x0000_F6D6_u32), (72, 0x0001_0000), (76, 0x0000_D32D)] {
        header[at..at + 4].copy_from_slice(&value.to_be_bytes());
    }
    let mut data = b"bomb\0\0".to_vec(); // profile name, its end, compression method 0
    data.extend(zlib(&header, 0, inflated - header.len() as u64));
    png_chunk(b"iCCP", &data)
}

/// The 64x64 picture with `count` `zTXt` chunks that each inflate to `each` bytes `fill`.
pub fn many_ztxt_png(count: usize, fill: u8, each: u64) -> Vec<u8> {
    let chunks: Vec<Vec<u8>> = (0..count)
        .map(|index| ztxt(&format!("Comment{index:04}"), fill, each))
        .collect();
    black_png(64, 64, &chunks)
}

/// A valid HEIC of the host's libheif cut at 60 % of its length.
pub fn truncated_heic(dir: &Path) -> Vec<u8> {
    let whole = pattern_heic(dir, "whole.heic", 1200, 900);
    whole[..whole.len() * 6 / 10].to_vec()
}

/// The head of the sparse video: `ftyp` and a real `moov` of a 2 s H.264 clip whose sample durations
/// (and so the movie, track and media durations) are stretched to [`SPARSE_VIDEO_SECONDS`], then an
/// `mdat` header of size 0, which runs to the end of the file. The file is this head extended to
/// [`SPARSE_VIDEO_BYTES`] with a hole: every sample the tables name reads as zeros.
pub fn sparse_video_head(dir: &Path) -> Vec<u8> {
    let clip = make_clip(
        dir,
        "sparse-base.mp4",
        &["-f", "lavfi", "-i", "testsrc2=s=640x360:r=30:d=2"],
        &[
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-movflags",
            "+faststart",
        ],
    );
    let mut bytes = std::fs::read(clip).expect("read the base clip");
    let mut claim = Claim::default();
    let mdat = claim
        .walk(&mut bytes, 0, None)
        .expect("the base clip has an mdat");
    bytes[mdat..mdat + 4].copy_from_slice(&0_u32.to_be_bytes());
    bytes.truncate(mdat + 8);
    bytes
}

const CONTAINERS: [&[u8; 4]; 6] = [b"moov", b"trak", b"mdia", b"minf", b"stbl", b"edts"];

/// The timescales seen while the boxes are rewritten.
#[derive(Default)]
struct Claim {
    movie_timescale: u64,
    media_timescale: u64,
}

impl Claim {
    /// Rewrites the duration fields of the boxes in `bytes[start..end]` and returns the offset of the
    /// first `mdat`. Only version-0 boxes occur: the base clip is short.
    fn walk(&mut self, bytes: &mut [u8], start: usize, end: Option<usize>) -> Option<usize> {
        let end = end.unwrap_or(bytes.len());
        let mut at = start;
        while at + 8 <= end {
            let size = be32(bytes, at) as usize;
            let kind: [u8; 4] = bytes[at + 4..at + 8].try_into().expect("four bytes");
            assert!(size >= 8, "the base clip has a box of size {size}");
            let versioned = [b"mvhd", b"tkhd", b"elst", b"mdhd", b"stts"];
            if versioned.contains(&&kind) {
                assert_eq!(bytes[at + 8], 0, "version 0 of the base clip's {kind:?}");
            }
            match &kind {
                b"mdat" => return Some(at),
                kind if CONTAINERS.contains(&kind) => {
                    if let Some(mdat) = self.walk(bytes, at + 8, Some(at + size)) {
                        return Some(mdat);
                    }
                }
                b"mvhd" => {
                    self.movie_timescale = u64::from(be32(bytes, at + 20));
                    put32(bytes, at + 24, self.movie_timescale * SPARSE_VIDEO_SECONDS);
                }
                b"tkhd" => put32(bytes, at + 28, self.movie_timescale * SPARSE_VIDEO_SECONDS),
                b"elst" => {
                    for entry in 0..be32(bytes, at + 12) as usize {
                        put32(
                            bytes,
                            at + 16 + 12 * entry,
                            self.movie_timescale * SPARSE_VIDEO_SECONDS,
                        );
                    }
                }
                b"mdhd" => {
                    self.media_timescale = u64::from(be32(bytes, at + 20));
                    put32(bytes, at + 24, self.media_timescale * SPARSE_VIDEO_SECONDS);
                }
                b"stts" => stretch_samples(bytes, at, self.media_timescale),
                _ => {}
            }
            at += size;
        }
        None
    }
}

/// Multiplies every sample duration of an `stts` box so that the samples last the claimed time.
fn stretch_samples(bytes: &mut [u8], at: usize, timescale: u64) {
    let entries = be32(bytes, at + 12) as usize;
    let entry = |index: usize| at + 16 + 8 * index;
    let total: u64 = (0..entries)
        .map(|index| {
            u64::from(be32(bytes, entry(index))) * u64::from(be32(bytes, entry(index) + 4))
        })
        .sum();
    let factor = timescale * SPARSE_VIDEO_SECONDS / total;
    for index in 0..entries {
        let delta = u64::from(be32(bytes, entry(index) + 4));
        put32(bytes, entry(index) + 4, delta * factor);
    }
}

fn be32(bytes: &[u8], at: usize) -> u32 {
    u32::from_be_bytes(bytes[at..at + 4].try_into().expect("four bytes"))
}

fn put32(bytes: &mut [u8], at: usize, value: u64) {
    let value = u32::try_from(value).expect("the claimed duration fits a version-0 box");
    bytes[at..at + 4].copy_from_slice(&value.to_be_bytes());
}
