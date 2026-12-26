use std::cell::RefCell;
use std::io::{Cursor, SeekFrom};
use std::rc::Rc;

use aes::Aes256;
use cbc::cipher::block_padding::Pkcs7;
use cbc::cipher::{BlockModeDecrypt, KeyIvInit};
use flate2::read::DeflateDecoder as ReadDeflateDecoder;
use lcp_test_support::epub::EpubBuilder;
use lcp_test_support::raw_zip::{RawEntry, RawZip};
use zip::ZipArchive;

use super::*;

const KEY: [u8; 32] = [0x42; 32];

fn key() -> ContentKey {
    ContentKey::from_bytes(KEY)
}

/// A resource of `len` bytes that compresses, but not to nothing.
fn resource(len: usize) -> Vec<u8> {
    let mut state = 0x1234_5678u32;
    (0..len)
        .map(|i| {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            if i % 3 == 0 {
                (state >> 24) as u8
            } else {
                b'a' + (i % 7) as u8
            }
        })
        .collect()
}

fn writer() -> PackageWriter<Cursor<Vec<u8>>> {
    PackageWriter::new(Cursor::new(Vec::new()))
}

fn archive(bytes: Vec<u8>) -> ZipArchive<Cursor<Vec<u8>>> {
    ZipArchive::new(Cursor::new(bytes)).unwrap()
}

/// The raw bytes and the method of entry `name`.
fn raw_entry(zip: &mut ZipArchive<Cursor<Vec<u8>>>, name: &str) -> (Vec<u8>, CompressionMethod) {
    let mut file = zip.by_name(name).unwrap();
    let method = file.compression();
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).unwrap();
    (bytes, method)
}

/// An independent decryption: RustCrypto CBC with the PKCS#7 check, then
/// `flate2` when `inflate` (plan decision E8).
fn independent_decrypt(encrypted: &[u8], inflate: bool) -> Vec<u8> {
    let (iv, ciphertext) = encrypted.split_at(16);
    let plain = cbc::Decryptor::<Aes256>::new_from_slices(&KEY, iv)
        .unwrap()
        .decrypt_padded_vec::<Pkcs7>(ciphertext)
        .unwrap();
    if !inflate {
        return plain;
    }
    let mut out = Vec::new();
    ReadDeflateDecoder::new(plain.as_slice())
        .read_to_end(&mut out)
        .unwrap();
    out
}

/// The encrypted bytes of `plain` through `encrypt_entry`.
fn encrypted(plain: &[u8], deflate: bool) -> Vec<u8> {
    let mut package = writer();
    package
        .encrypt_entry(
            "r",
            &mut &plain[..],
            plain.len() as u64,
            &key(),
            deflate,
            None,
        )
        .unwrap();
    let bytes = package.finish().unwrap().into_inner();
    raw_entry(&mut archive(bytes), "r").0
}

fn decrypt(
    encrypted: &[u8],
    key: &ContentKey,
    inflate: bool,
    limits: &Limits,
    total: &mut u64,
) -> Result<Vec<u8>, PublicationError> {
    let mut out = Vec::new();
    let written = decrypt_entry(
        &mut &encrypted[..],
        key,
        inflate,
        &mut out,
        limits,
        total,
        Some(3),
    )?;
    assert_eq!(written, out.len() as u64);
    Ok(out)
}

#[test]
fn encrypts_streamed() {
    let plain = resource(300 * 1024);
    for deflate in [true, false] {
        let mut package = writer();
        let read = package
            .encrypt_entry(
                "OEBPS/chapitre 3 é.xhtml",
                &mut plain.as_slice(),
                plain.len() as u64,
                &key(),
                deflate,
                None,
            )
            .unwrap();
        assert_eq!(read, plain.len() as u64);
        let mut zip = archive(package.finish().unwrap().into_inner());
        let (bytes, method) = raw_entry(&mut zip, "OEBPS/chapitre 3 é.xhtml");
        assert_eq!(method, CompressionMethod::Stored);
        if !deflate {
            assert_eq!(bytes.len() as u64, 16 + 16 * (plain.len() as u64 / 16 + 1));
        } else {
            assert!(bytes.len() < plain.len());
        }
        assert_eq!(independent_decrypt(&bytes, deflate), plain);
    }
}

#[test]
fn copies_clear_entries() {
    let sample = EpubBuilder::epub3().build();
    let mut source = SafeArchive::open(Cursor::new(sample.clone()), &Limits::default()).unwrap();
    let entries = source.entries().to_vec();
    let mut package = writer();
    for entry in &entries {
        package.copy_entry(&mut source, entry).unwrap();
    }
    let copied = package.finish().unwrap().into_inner();
    let mut original = archive(sample);
    let mut copy = archive(copied.clone());
    assert_eq!(copy.len(), entries.len());
    let mut methods = Vec::new();
    for (index, entry) in entries.iter().enumerate() {
        let mut theirs = original.by_index(index).unwrap();
        let mut ours = copy.by_index(index).unwrap();
        assert_eq!(ours.name().unwrap(), entry.name);
        assert_eq!(ours.compression(), theirs.compression());
        let (mut a, mut b) = (Vec::new(), Vec::new());
        theirs.read_to_end(&mut a).unwrap();
        ours.read_to_end(&mut b).unwrap();
        assert_eq!(a, b, "{}", entry.name);
        methods.push(ours.compression());
    }
    assert!(methods.contains(&CompressionMethod::Stored));
    assert!(methods.contains(&CompressionMethod::Deflated));
    SafeArchive::open(Cursor::new(copied), &Limits::default()).unwrap();

    let mut package = writer();
    package
        .write_stored("mimetype", b"application/epub+zip", None)
        .unwrap();
    for (name, deflated) in [("stored.txt", false), ("deflated.txt", true)] {
        let content = package.start_entry(name, deflated, 10_009, None).unwrap();
        content.write_all(b"streamed ").unwrap();
        content.write_all(&resource(10_000)).unwrap();
    }
    package
        .write_deflated("META-INF/encryption.xml", b"<encryption/>", None)
        .unwrap();
    package.add_directory("OEBPS/", None).unwrap();
    let bytes = package.finish().unwrap().into_inner();
    assert_eq!(&bytes[0..4], b"PK\x03\x04");
    assert_eq!(&bytes[8..10], &[0, 0], "mimetype is stored");
    assert_eq!(&bytes[28..30], &[0, 0], "mimetype has no extra field");
    assert_eq!(&bytes[30..38], b"mimetype");
    assert_eq!(&bytes[38..58], b"application/epub+zip");
    let mut zip = archive(bytes.clone());
    let mut expected = b"streamed ".to_vec();
    expected.extend(resource(10_000));
    for (name, method) in [
        ("stored.txt", CompressionMethod::Stored),
        ("deflated.txt", CompressionMethod::Deflated),
    ] {
        let mut file = zip.by_name(name).unwrap();
        assert_eq!(file.compression(), method);
        let mut content = Vec::new();
        file.read_to_end(&mut content).unwrap();
        assert_eq!(content, expected);
    }
    assert_eq!(
        zip.by_name("META-INF/encryption.xml")
            .unwrap()
            .compression(),
        CompressionMethod::Deflated
    );
    assert!(zip.by_name("OEBPS/").unwrap().is_dir());
    SafeArchive::open(Cursor::new(bytes), &Limits::default()).unwrap();
}

#[test]
fn copying_deflates_a_deflated_entry_again() {
    let content = resource(64 * 1024);
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::none());
    encoder.write_all(&content).unwrap();
    let uncompressed_blocks = encoder.finish().unwrap();
    let mut entry = RawEntry::deflated("a.txt", &content);
    entry.data.clone_from(&uncompressed_blocks);
    let input = RawZip {
        entries: vec![entry],
        ..RawZip::default()
    }
    .build();

    let mut source = SafeArchive::open(Cursor::new(input), &Limits::default()).unwrap();
    let entry = source.entries()[0].clone();
    let mut package = writer();
    package.copy_entry(&mut source, &entry).unwrap();
    let mut copy = archive(package.finish().unwrap().into_inner());
    let (bytes, method) = raw_entry(&mut copy, "a.txt");
    assert_eq!(method, CompressionMethod::Deflated);
    assert_eq!(bytes, content);
    assert_ne!(
        copy.by_name("a.txt").unwrap().compressed_size(),
        uncompressed_blocks.len() as u64
    );
}

#[test]
fn ratio_of_a_stored_entry_is_taken_against_its_whole_size() {
    let mut plain = vec![0u8; 16 << 20];
    plain.extend(resource(1 << 20));
    let bytes = encrypted(&plain, true);
    let limits = Limits::default();
    assert!(!over_ratio(plain.len() as u64, bytes.len() as u64, &limits));

    let decrypt = |stored| {
        let mut out = Vec::new();
        decrypt_stored_entry(
            &mut bytes.as_slice(),
            &key(),
            Some(stored),
            &mut out,
            &limits,
            &mut 0,
            Some(3),
        )
        .map(|_| out)
    };
    assert_eq!(decrypt(bytes.len() as u64).unwrap(), plain);
    assert!(matches!(
        decrypt(0),
        Err(PublicationError::LimitExceeded {
            kind: LimitKind::Ratio
        })
    ));
}

#[test]
fn measures_what_it_writes() {
    let plain = resource(100 * 1024);
    for deflate in [true, false] {
        let mut package = writer();
        let lengths = package
            .encrypt_entry_measured(
                "r",
                &mut plain.as_slice(),
                plain.len() as u64,
                &key(),
                deflate,
                None,
            )
            .unwrap();
        let mut zip = archive(package.finish().unwrap().into_inner());
        assert_eq!(lengths.original, plain.len() as u64);
        assert_eq!(lengths.encrypted, raw_entry(&mut zip, "r").0.len() as u64);
    }
}

#[test]
fn decrypts_back() {
    let limits = Limits::default();
    let plain = resource(300 * 1024);
    for inflate in [true, false] {
        let bytes = encrypted(&plain, inflate);
        let mut total = 0;
        assert_eq!(
            decrypt(&bytes, &key(), inflate, &limits, &mut total).unwrap(),
            plain
        );
        assert_eq!(total, plain.len() as u64);
    }
    assert_eq!(
        decrypt(&encrypted(b"", false), &key(), false, &limits, &mut 0).unwrap(),
        b""
    );

    for inflate in [true, false] {
        let bytes = encrypted(&plain, inflate);
        for wrong in 0..8u8 {
            let other = ContentKey::from_bytes([wrong; 32]);
            match decrypt(&bytes, &other, inflate, &limits, &mut 0) {
                Err(PublicationError::Decryption {
                    kind: DecryptionFailure::Padding | DecryptionFailure::Inflate,
                    entry: Some(3),
                }) => {}
                Ok(garbage) => assert!(!inflate && garbage != plain),
                other => panic!("{other:?}"),
            }
        }
    }

    for broken in [&[][..], &[0u8; 16][..], &[0u8; 40][..]] {
        assert!(matches!(
            decrypt(broken, &key(), false, &limits, &mut 0),
            Err(PublicationError::Decryption {
                kind: DecryptionFailure::Padding,
                entry: Some(3),
            })
        ));
    }

    let zeros = encrypted(&vec![0u8; 2 << 20], true);
    let tight = Limits {
        max_ratio: 10,
        ..Limits::default()
    };
    assert!(matches!(
        decrypt(&zeros, &key(), true, &tight, &mut 0),
        Err(PublicationError::LimitExceeded {
            kind: LimitKind::Ratio
        })
    ));
    let small = Limits {
        max_entry_bytes: 1000,
        ..Limits::default()
    };
    assert!(matches!(
        decrypt(&encrypted(&plain, true), &key(), true, &small, &mut 0),
        Err(PublicationError::LimitExceeded {
            kind: LimitKind::EntryBytes
        })
    ));

    let budget = Limits {
        max_total_bytes: 400 * 1024,
        ..Limits::default()
    };
    let one = encrypted(&plain, true);
    let mut total = 0;
    decrypt(&one, &key(), true, &budget, &mut total).unwrap();
    assert!(matches!(
        decrypt(&one, &key(), true, &budget, &mut total),
        Err(PublicationError::LimitExceeded {
            kind: LimitKind::TotalBytes
        })
    ));

    let mut stream = Vec::new();
    let mut encoder = DeflateEncoder::new(&mut stream, Compression::default());
    encoder.write_all(b"hello, world").unwrap();
    encoder.finish().unwrap();
    let mut trailing = stream.clone();
    trailing.extend_from_slice(b"0123456789");
    assert_eq!(
        decrypt(&encrypted(&stream, false), &key(), true, &limits, &mut 0).unwrap(),
        b"hello, world"
    );
    assert!(matches!(
        decrypt(&encrypted(&trailing, false), &key(), true, &limits, &mut 0),
        Err(PublicationError::Decryption {
            kind: DecryptionFailure::Inflate,
            entry: Some(3),
        })
    ));
    let truncated = &stream[..stream.len() - 2];
    let not_deflate = resource(5000);
    for bad in [truncated, &not_deflate[..]] {
        assert!(matches!(
            decrypt(&encrypted(bad, false), &key(), true, &limits, &mut 0),
            Err(PublicationError::Decryption {
                kind: DecryptionFailure::Inflate,
                entry: Some(3),
            })
        ));
    }
}

#[test]
fn decryption_keeps_caller_errors() {
    struct Failing;
    impl Read for Failing {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::new(ErrorKind::PermissionDenied, "denied"))
        }
    }
    for inflate in [true, false] {
        let result = decrypt_entry(
            &mut Failing,
            &key(),
            inflate,
            &mut Vec::new(),
            &Limits::default(),
            &mut 0,
            Some(1),
        );
        assert!(matches!(
            result,
            Err(PublicationError::Io(e)) if e.kind() == ErrorKind::PermissionDenied
                && e.to_string() == "denied"
        ));
    }
}

/// An output shared with the test, so the source can look at it.
struct Shared(Rc<RefCell<Cursor<Vec<u8>>>>);

impl Write for Shared {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.borrow_mut().write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Seek for Shared {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        self.0.borrow_mut().seek(position)
    }
}

/// A source of `len` bytes that records the output length once it has given
/// `mark` bytes.
struct Watching {
    output: Rc<RefCell<Cursor<Vec<u8>>>>,
    given: usize,
    len: usize,
    mark: usize,
    seen: Option<usize>,
}

impl Read for Watching {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.given >= self.mark && self.seen.is_none() {
            self.seen = Some(self.output.borrow().get_ref().len());
        }
        let n = buf.len().min(self.len - self.given);
        buf[..n].fill(0x5a);
        self.given += n;
        Ok(n)
    }
}

#[test]
fn encrypt_streams() {
    let output = Rc::new(RefCell::new(Cursor::new(Vec::new())));
    let mut source = Watching {
        output: output.clone(),
        given: 0,
        len: 4 << 20,
        mark: 1 << 20,
        seen: None,
    };
    let mut package = PackageWriter::new(Shared(output.clone()));
    let read = package
        .encrypt_entry("big.bin", &mut source, 4 << 20, &key(), false, None)
        .unwrap();
    package.finish().unwrap();
    assert_eq!(read, 4 << 20);
    let seen = source.seen.unwrap();
    assert!(seen >= (1 << 20) - (64 << 10), "only {seen} bytes written");
}

#[test]
fn zip64_threshold() {
    let threshold = u64::from(u32::MAX);
    assert!(!needs_zip64(0, false, false));
    assert!(!needs_zip64(threshold - 1, false, false));
    assert!(needs_zip64(threshold, false, false));
    assert!(needs_zip64(u64::MAX, true, true));

    let largest_small = 4_294_967_263;
    assert_eq!(encrypted_resource_len(largest_small), Some(threshold - 15));
    assert_eq!(
        encrypted_resource_len(largest_small + 1),
        Some(threshold + 1)
    );
    assert!(!needs_zip64(largest_small, false, true));
    assert!(needs_zip64(largest_small + 1, false, true));

    assert!(!needs_zip64(4_000_000_000, true, false));
    assert!(needs_zip64(4_250_000_000, true, false));
    assert!(needs_zip64(4_250_000_000, true, true));
    assert!(!needs_zip64(1 << 30, true, true));
}

#[test]
fn large_entries_read_back() {
    let plain = resource(5000);
    let mut package = writer();
    package
        .encrypt_entry("e", &mut plain.as_slice(), 5 << 30, &key(), true, None)
        .unwrap();
    package
        .start_entry("s", true, 5 << 30, None)
        .unwrap()
        .write_all(&plain)
        .unwrap();
    let bytes = package.finish().unwrap().into_inner();
    let mut zip = archive(bytes.clone());
    assert_eq!(
        independent_decrypt(&raw_entry(&mut zip, "e").0, true),
        plain
    );
    assert_eq!(raw_entry(&mut zip, "s").0, plain);
    let mut safe = SafeArchive::open(Cursor::new(bytes), &Limits::default()).unwrap();
    let index = safe.find("s").unwrap().index;
    let mut copy = Vec::new();
    safe.reader(index).unwrap().read_to_end(&mut copy).unwrap();
    assert_eq!(copy, plain);
}
