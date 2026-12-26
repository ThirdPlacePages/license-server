//! Small images for sample publications.

use std::io::Write;

use flate2::Compression;
use flate2::write::ZlibEncoder;

const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1A, b'\n'];
/// The end of `IHDR`: bit depth 8, greyscale, Deflate, adaptive filtering, not
/// interlaced.
const HEADER_FORMAT: [u8; 5] = [8, 0, 0, 0, 0];
/// One scanline: filter type "none", then one black pixel.
const SCANLINE: [u8; 2] = [0, 0];

/// A valid 1×1 greyscale PNG (PNG specification, datastream structure and
/// critical chunks).
pub fn png_1x1() -> Vec<u8> {
    let mut header = Vec::new();
    header.extend_from_slice(&1u32.to_be_bytes());
    header.extend_from_slice(&1u32.to_be_bytes());
    header.extend_from_slice(&HEADER_FORMAT);

    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder
        .write_all(&SCANLINE)
        .expect("writing to memory succeeds");
    let data = encoder.finish().expect("writing to memory succeeds");

    let mut png = SIGNATURE.to_vec();
    chunk(&mut png, b"IHDR", &header);
    chunk(&mut png, b"IDAT", &data);
    chunk(&mut png, b"IEND", &[]);
    png
}

/// Bytes that start like a JPEG, with the start and end of image markers. Not
/// a decodable image.
pub fn jpeg_stub() -> Vec<u8> {
    vec![0xFF, 0xD8, 0xFF, 0xD9]
}

fn chunk(png: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    let length = u32::try_from(data.len()).expect("a chunk fits its length field");
    png.extend_from_slice(&length.to_be_bytes());
    png.extend_from_slice(kind);
    png.extend_from_slice(data);
    let mut crc = crc32fast::Hasher::new();
    crc.update(kind);
    crc.update(data);
    png.extend_from_slice(&crc.finalize().to_be_bytes());
}
