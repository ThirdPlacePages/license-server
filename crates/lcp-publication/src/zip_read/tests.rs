use std::cell::Cell;
use std::error::Error as _;
use std::io::{self, Cursor, Read, Seek, SeekFrom};
use std::rc::Rc;
use std::sync::OnceLock;

use lcp_test_support::epub::EpubBuilder;
use lcp_test_support::pdf::sample_pdf;
use lcp_test_support::raw_zip::{RawEntry, RawZip, deflate, descriptor, unix_mode};
use proptest::prelude::*;

use super::*;

type Archive = SafeArchive<Cursor<Vec<u8>>>;

fn open(bytes: Vec<u8>) -> Result<Archive, PublicationError> {
    SafeArchive::open(Cursor::new(bytes), &Limits::default())
}

fn open_with(bytes: Vec<u8>, limits: Limits) -> Result<Archive, PublicationError> {
    SafeArchive::open(Cursor::new(bytes), &limits)
}

fn zip_of(entries: Vec<RawEntry>) -> Vec<u8> {
    RawZip {
        entries,
        ..RawZip::default()
    }
    .build()
}

fn read_entry<R: Read + Seek>(
    archive: &mut SafeArchive<R>,
    index: usize,
) -> Result<Vec<u8>, PublicationError> {
    let mut reader = archive.reader(index)?;
    let mut out = Vec::new();
    let mut buf = vec![0; 8192];
    loop {
        match reader.read(&mut buf) {
            Ok(0) => return Ok(out),
            Ok(n) => out.extend_from_slice(&buf[..n]),
            Err(error) => return Err(PublicationError::from_io(error, Some(index))),
        }
    }
}

/// Asserts that `result` is the error `expected`, and that it keeps no source.
#[track_caller]
fn assert_refused<T>(result: Result<T, PublicationError>, expected: PublicationError) {
    let Err(error) = result else {
        panic!("accepted, expected {expected:?}");
    };
    assert_eq!(format!("{error:?}"), format!("{expected:?}"));
    assert!(error.source().is_none(), "{error:?} keeps a source");
}

fn h(kind: Hostile, entry: Option<usize>) -> PublicationError {
    hostile(kind, entry)
}

fn sample() -> &'static (EpubBuilder, Vec<u8>) {
    static SAMPLE: OnceLock<(EpubBuilder, Vec<u8>)> = OnceLock::new();
    SAMPLE.get_or_init(|| {
        let builder = EpubBuilder::epub3();
        let bytes = builder.build();
        (builder, bytes)
    })
}

fn extra(id: u16, data: &[u8]) -> Vec<u8> {
    let mut field = id.to_le_bytes().to_vec();
    field.extend_from_slice(&u16::try_from(data.len()).unwrap().to_le_bytes());
    field.extend_from_slice(data);
    field
}

#[test]
fn opens_sample() {
    let (builder, bytes) = sample();
    let mut archive = open(bytes.clone()).unwrap();
    let expected = builder.entries();
    let names: Vec<&str> = archive.entries().iter().map(|e| e.name.as_str()).collect();
    let expected_names: Vec<&str> = expected.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, expected_names);
    for (index, (name, content)) in expected.iter().enumerate() {
        let entry = archive.entries()[index].clone();
        assert_eq!(entry.index, index);
        assert_eq!(entry.size, u64::try_from(content.len()).unwrap());
        assert_eq!(entry.crc32, crc32fast::hash(content));
        assert!(!entry.is_dir);
        assert_eq!(read_entry(&mut archive, index).unwrap(), *content, "{name}");
        assert_eq!(archive.read_document(index).unwrap(), *content, "{name}");
        assert_eq!(archive.find(name).unwrap().index, index);
        assert_eq!(
            archive.find_caseless(&name.to_uppercase()).unwrap().index,
            index
        );
    }
    let stored = archive.find("mimetype").unwrap();
    assert_eq!(stored.method, EntryMethod::Stored);
    let deflated = archive.find("META-INF/container.xml").unwrap();
    assert_eq!(deflated.method, EntryMethod::Deflated);
    assert!(archive.find("absent").is_none());
}

#[test]
fn caseless_keys() {
    assert_eq!(caseless_key("A.xhtml"), caseless_key("a.xhtml"));
    assert_eq!(caseless_key("\u{e9}"), caseless_key("e\u{301}"));
    assert_eq!(caseless_key("\u{345}"), caseless_key("\u{3b9}"));
    assert_eq!(caseless_key("Stra\u{df}e"), caseless_key("STRASSE"));
    assert_ne!(caseless_key("a"), caseless_key("b"));
}

#[test]
fn refuses_unsafe_names() {
    for name in [
        &b"../x"[..],
        b"a/../../x",
        b"/x",
        b"C:/x",
        b"c:x",
        b"a\\b",
        b"a\0b",
        b"a//b",
        b"./a",
        b"a/.",
        b"",
        b"/",
    ] {
        let bytes = zip_of(vec![RawEntry::stored(name, b"x")]);
        assert_refused(open(bytes), h(Hostile::EntryName, Some(0)));
    }

    let bytes = zip_of(vec![
        RawEntry::stored("dir/", b""),
        RawEntry::stored("dir/a:b.txt", b"x"),
    ]);
    let archive = open(bytes).unwrap();
    assert!(archive.entries()[0].is_dir);
    assert!(!archive.entries()[1].is_dir);
}

#[test]
fn limits_segment_length() {
    let longest = "a".repeat(255);
    let accepted = zip_of(vec![
        RawEntry::stored(&longest, b"x"),
        RawEntry::stored(format!("{}/{longest}", "b".repeat(255)), b"x"),
        RawEntry::stored(format!("{}a", "\u{e9}".repeat(127)), b"x"),
    ]);
    assert!(open(accepted).is_ok());

    for name in [
        "a".repeat(256),
        format!("d/{}", "a".repeat(256)),
        format!("{}/x", "a".repeat(256)),
        format!("{}/", "a".repeat(256)),
        "\u{e9}".repeat(128),
    ] {
        let bytes = zip_of(vec![RawEntry::stored(name, b"")]);
        assert_refused(open(bytes), h(Hostile::EntryName, Some(0)));
    }
}

#[test]
fn finds_names_exactly_and_caselessly() {
    let archive = open(zip_of(vec![
        RawEntry::stored("b/C.xhtml", b"1"),
        RawEntry::stored("a", b"2"),
        RawEntry::stored("\u{e9}", b"3"),
    ]))
    .unwrap();
    for (index, name) in ["b/C.xhtml", "a", "\u{e9}"].into_iter().enumerate() {
        assert_eq!(archive.find(name).unwrap().index, index);
        assert_eq!(archive.find_caseless(name).unwrap().index, index);
    }
    assert!(archive.find("b/c.xhtml").is_none());
    assert_eq!(archive.find_caseless("B/c.XHTML").unwrap().index, 0);
    assert!(archive.find("e\u{301}").is_none());
    assert_eq!(archive.find_caseless("e\u{301}").unwrap().index, 2);
    assert!(archive.find_caseless("b").is_none());
    assert!(archive.find_caseless("b/").is_none());
}

#[test]
fn refuses_non_utf8_names() {
    for flags in [0, 1 << 11] {
        let mut entry = RawEntry::stored([0xff, 0x41], b"x");
        entry.flags = flags;
        let bytes = zip_of(vec![RawEntry::stored("ok.txt", b"y"), entry]);
        assert_refused(open(bytes), h(Hostile::EntryNameNotUtf8, Some(1)));
    }
}

#[test]
fn refuses_alternate_names() {
    let cp437 = b"caf\x82".to_vec();
    let mut path = vec![1];
    path.extend_from_slice(&crc32fast::hash(&cp437).to_le_bytes());
    path.extend_from_slice("caf\u{e9}".as_bytes());
    let mut entry = RawEntry::stored(&cp437, b"x");
    entry.central_extra = extra(EXTRA_UNICODE_PATH, &path);
    assert_refused(
        open(zip_of(vec![entry])),
        h(Hostile::AlternateEntryName, Some(0)),
    );

    let mut comment = vec![1];
    comment.extend_from_slice(&crc32fast::hash(b"").to_le_bytes());
    comment.extend_from_slice(b"note");
    let mut entry = RawEntry::stored("a.txt", b"x");
    entry.central_extra = extra(EXTRA_UNICODE_COMMENT, &comment);
    assert_refused(
        open(zip_of(vec![entry])),
        h(Hostile::AlternateEntryName, Some(0)),
    );

    let mut entry = RawEntry::stored("a.txt", b"x");
    let mut path = vec![1];
    path.extend_from_slice(&crc32fast::hash(b"a.txt").to_le_bytes());
    path.extend_from_slice(b"b.txt");
    entry.local_extra = extra(EXTRA_UNICODE_PATH, &path);
    assert_refused(
        open(zip_of(vec![entry])),
        h(Hostile::AlternateEntryName, Some(0)),
    );
}

#[test]
fn refuses_duplicates() {
    let exact = zip_of(vec![
        RawEntry::stored("a.xhtml", b"1"),
        RawEntry::stored("a.xhtml", b"2"),
    ]);
    assert_refused(open(exact), h(Hostile::DuplicateEntryName, Some(1)));

    for (first, second) in [
        ("A.xhtml", "a.xhtml"),
        ("\u{e9}.xhtml", "e\u{301}.xhtml"),
        ("\u{345}", "\u{3b9}"),
    ] {
        let bytes = zip_of(vec![
            RawEntry::stored(first, b"1"),
            RawEntry::stored(second, b"2"),
        ]);
        assert_refused(open(bytes), h(Hostile::DuplicateEntryName, Some(1)));
    }
}

#[test]
fn refuses_a_name_that_is_a_file_and_a_directory() {
    let stored = |names: &[&str]| {
        zip_of(
            names
                .iter()
                .map(|name| RawEntry::stored(name, b""))
                .collect(),
        )
    };
    for (names, at) in [
        (&["a", "a/"][..], 1),
        (&["a/", "a"], 0),
        (&["a", "a/b"], 1),
        (&["a/b", "a"], 0),
        (&["A", "a/b"], 1),
        (&["x/\u{e9}", "x/e\u{301}/y"], 1),
        (&["a/b", "a!", "a/b/c/d"], 2),
    ] {
        assert_refused(
            open(stored(names)),
            h(Hostile::DuplicateEntryName, Some(at)),
        );
    }
    assert!(
        open(stored(&[
            "a/", "a/b", "a.b", "ab/", "b/a", "c/d/e", "c/d/f"
        ]))
        .is_ok()
    );
}

#[test]
fn refuses_directories_holding_data() {
    let mut disguised = RawEntry::deflated("d/", b"hidden");
    disguised.uncompressed_size = Some(0);
    for entry in [
        RawEntry::stored("d/", b"12345"),
        RawEntry::deflated("d/", b"hidden"),
        disguised,
    ] {
        assert_refused(
            open(zip_of(vec![entry])),
            h(Hostile::DataOutsideEntries, Some(0)),
        );
    }

    let mut empty = RawEntry::deflated("d/", b"");
    assert_eq!(empty.data, [3, 0]);
    empty.flags |= FLAG_DESCRIPTOR;
    empty.data_descriptor = descriptor(0, 2, 0, true);
    assert!(open(zip_of(vec![empty])).unwrap().entries()[0].is_dir);
}

#[test]
fn refuses_inconsistent_headers() {
    let mut entry = RawEntry::stored("a.txt", b"x");
    entry.local_name = Some(b"b.txt".to_vec());
    assert_refused(
        open(zip_of(vec![entry])),
        h(Hostile::InconsistentHeaders, Some(0)),
    );

    let (mut bytes, layout) = RawZip {
        entries: vec![RawEntry::stored("a.txt", b"x")],
        ..RawZip::default()
    }
    .build_with_layout();
    let method = layout.local_headers[0].start + 8;
    bytes[method..method + 2].copy_from_slice(&8u16.to_le_bytes());
    assert_refused(open(bytes), h(Hostile::InconsistentHeaders, Some(0)));

    let overlap = RawZip {
        entries: vec![
            RawEntry::stored("a.txt", b"x"),
            RawEntry::stored("b.txt", b"y"),
        ],
        extra_central_records: vec![(0, b"c.txt".to_vec())],
        ..RawZip::default()
    }
    .build();
    assert_refused(open(overlap), h(Hostile::InconsistentHeaders, Some(2)));

    let same_name = RawZip {
        entries: vec![RawEntry::stored("a.txt", b"x")],
        extra_central_records: vec![(0, b"a.txt".to_vec())],
        ..RawZip::default()
    }
    .build();
    assert_refused(open(same_name), h(Hostile::InconsistentHeaders, Some(1)));

    let mut swallowing = RawEntry::deflated("a.txt", b"some text");
    swallowing.compressed_size = Some(u32::try_from(swallowing.data.len()).unwrap() + 10);
    let inside = zip_of(vec![swallowing, RawEntry::stored("b.txt", b"y")]);
    assert_refused(open(inside), h(Hostile::InconsistentHeaders, Some(1)));
}

/// Pins the `zip` behaviour the second layer of checks relies on.
#[test]
fn zip_crate_checks() {
    let parse = |bytes: Vec<u8>| ZipArchive::with_config(known_offset(), Cursor::new(bytes));

    let mut shifted = b"junk".to_vec();
    shifted.extend(zip_of(vec![RawEntry::stored("a.txt", b"x")]));
    assert!(parse(shifted).is_err());

    let exact = zip_of(vec![
        RawEntry::stored("a.txt", b"1"),
        RawEntry::stored("a.txt", b"2"),
    ]);
    let mut archive = parse(exact).unwrap();
    assert!(archive.has_duplicate_names());
    assert!(archive.validate_header_consistency().is_err());

    let mut renamed = RawEntry::stored("a.txt", b"x");
    renamed.local_name = Some(b"b.txt".to_vec());
    let mut archive = parse(zip_of(vec![renamed])).unwrap();
    assert!(archive.validate_header_consistency().is_err());

    let overlap = RawZip {
        entries: vec![RawEntry::stored("a.txt", b"x")],
        extra_central_records: vec![(0, b"c.txt".to_vec())],
        ..RawZip::default()
    }
    .build();
    let mut archive = parse(overlap).unwrap();
    assert!(archive.validate_header_consistency().is_err());

    let mut archive = parse(sample().1.clone()).unwrap();
    assert!(!archive.has_duplicate_names());
    assert!(archive.validate_header_consistency().is_ok());
}

#[test]
fn refuses_data_outside_entries() {
    let entries = || {
        vec![
            RawEntry::stored("a.txt", b"x"),
            RawEntry::deflated("b.txt", b"yyyy"),
        ]
    };
    let cases = [
        RawZip {
            prefix: b"junk".to_vec(),
            ..RawZip::default()
        },
        RawZip {
            between_entries_and_directory: b"junk".to_vec(),
            ..RawZip::default()
        },
        RawZip {
            between_directory_and_end: b"junk".to_vec(),
            ..RawZip::default()
        },
        RawZip {
            comment: b"a PK\x05\x06 inside".to_vec(),
            ..RawZip::default()
        },
        RawZip {
            comment: b"a PK\x06\x06 inside".to_vec(),
            ..RawZip::default()
        },
        RawZip {
            comment: b"comment".to_vec(),
            suffix: b"junk".to_vec(),
            ..RawZip::default()
        },
        RawZip {
            suffix: b"junk".to_vec(),
            ..RawZip::default()
        },
    ];
    for mut zip in cases {
        zip.entries = entries();
        assert_refused(open(zip.build()), h(Hostile::DataOutsideEntries, None));
    }

    let prefixed_empty = RawZip {
        prefix: b"junk".to_vec(),
        ..RawZip::default()
    };
    assert_refused(
        open(prefixed_empty.build()),
        h(Hostile::DataOutsideEntries, None),
    );

    let commented = RawZip {
        entries: entries(),
        comment: b"a plain comment".to_vec(),
        ..RawZip::default()
    };
    assert!(open(commented.build()).is_ok());
    assert!(
        open(RawZip::default().build())
            .unwrap()
            .entries()
            .is_empty()
    );
}

#[test]
fn refuses_forged_directory() {
    let entries = vec![RawEntry::stored("a.txt", b"x")];
    let many = RawZip {
        entries: entries.clone(),
        total_entries_override: Some(20_000),
        ..RawZip::default()
    }
    .build();
    assert!(many.len() < 200);
    assert_refused(
        open(many),
        PublicationError::LimitExceeded {
            kind: LimitKind::Entries,
        },
    );

    let large = RawZip {
        entries: entries.clone(),
        directory_size_override: Some(1_000_000),
        ..RawZip::default()
    }
    .build();
    assert!(large.len() < 200);
    assert_refused(open(large), h(Hostile::DataOutsideEntries, None));

    let too_few_bytes = RawZip {
        entries,
        total_entries_override: Some(2),
        ..RawZip::default()
    }
    .build();
    assert_refused(open(too_few_bytes), h(Hostile::InconsistentHeaders, None));
}

#[test]
fn refuses_links() {
    let mut link = RawEntry::stored("link", b"target");
    link.version_made_by = 0x031E;
    link.external_attributes = unix_mode(0o120_777);
    assert_refused(open(zip_of(vec![link])), h(Hostile::LinkEntry, Some(0)));

    for (version_made_by, external_attributes) in [
        (0x0014, unix_mode(0o120_777) | 0x8020),
        (0x0a3f, unix_mode(0o120_777)),
        (0x0014, unix_mode(0o010_644)),
        (0x031e, unix_mode(0o020_644)),
        (0x031e, unix_mode(0o060_644)),
        (0x031e, unix_mode(0o140_755)),
    ] {
        let mut special = RawEntry::stored("link", b"target");
        special.version_made_by = version_made_by;
        special.external_attributes = external_attributes;
        assert_refused(open(zip_of(vec![special])), h(Hostile::LinkEntry, Some(0)));
    }

    for (length, refused) in [(12, false), (13, true)] {
        let unix_field = extra(EXTRA_UNIX, &vec![0; length]);
        let mut central = RawEntry::stored("a.txt", b"x");
        central.central_extra = unix_field.clone();
        let mut local = RawEntry::stored("a.txt", b"x");
        local.local_extra = unix_field;
        for entry in [central, local] {
            let result = open(zip_of(vec![entry]));
            if refused {
                assert_refused(result, h(Hostile::LinkEntry, Some(0)));
            } else {
                assert!(result.is_ok());
            }
        }
    }

    let mut file = RawEntry::stored("a.txt", b"x");
    file.version_made_by = 0x031E;
    file.external_attributes = unix_mode(0o100_644);
    let mut dir = RawEntry::stored("d/", b"");
    dir.version_made_by = 0x031E;
    dir.external_attributes = unix_mode(0o040_755);
    assert_eq!(open(zip_of(vec![file, dir])).unwrap().entries().len(), 2);
}

#[test]
fn refuses_unsupported_zip() {
    let mut encrypted = RawEntry::stored("a.txt", b"x");
    encrypted.flags = 1;
    assert_refused(
        open(zip_of(vec![encrypted])),
        h(Hostile::ZipEncryption, Some(0)),
    );

    let mut lzma = RawEntry::stored("a.txt", b"x");
    lzma.method = 12;
    assert_refused(
        open(zip_of(vec![lzma])),
        h(Hostile::CompressionMethod, Some(0)),
    );

    let mut version = RawEntry::stored("a.txt", b"x");
    version.version_needed = 63;
    assert_refused(
        open(zip_of(vec![version])),
        h(Hostile::VersionNeeded, Some(0)),
    );

    let split = RawZip {
        entries: vec![RawEntry::stored("a.txt", b"x")],
        disk_number: 1,
        ..RawZip::default()
    };
    assert_refused(open(split.build()), h(Hostile::SplitArchive, None));
}

#[test]
fn data_descriptors() {
    let plain = b"hello, data descriptor".repeat(20);
    let with = |signature: bool, crc_delta: u32, size_delta: u32| {
        let mut entry = RawEntry::deflated("a.txt", &plain);
        entry.flags |= FLAG_DESCRIPTOR;
        let compressed = u32::try_from(entry.data.len()).unwrap();
        let size = u32::try_from(plain.len()).unwrap();
        entry.data_descriptor = descriptor(
            crc32fast::hash(&plain).wrapping_add(crc_delta),
            compressed,
            size + size_delta,
            signature,
        );
        let mut stored = RawEntry::stored("b.txt", b"next");
        stored.flags |= FLAG_DESCRIPTOR;
        stored.data_descriptor = descriptor(crc32fast::hash(b"next"), 4, 4, signature);
        zip_of(vec![entry, stored])
    };
    for signature in [true, false] {
        let mut archive = open(with(signature, 0, 0)).unwrap();
        assert_eq!(read_entry(&mut archive, 0).unwrap(), plain);
        assert_eq!(read_entry(&mut archive, 1).unwrap(), b"next");
        assert_refused(
            open(with(signature, 1, 0)),
            h(Hostile::InconsistentHeaders, Some(0)),
        );
        assert_refused(
            open(with(signature, 0, 1)),
            h(Hostile::InconsistentHeaders, Some(0)),
        );
    }

    let mut missing = RawEntry::stored("a.txt", b"x");
    missing.flags |= FLAG_DESCRIPTOR;
    assert_refused(
        open(zip_of(vec![missing])),
        h(Hostile::InconsistentHeaders, Some(0)),
    );
}

#[test]
fn enforces_limits() {
    let three = zip_of(vec![
        RawEntry::stored("a", b"1"),
        RawEntry::stored("b", b"2"),
        RawEntry::stored("c", b"3"),
    ]);
    let limits = Limits {
        max_entries: 2,
        ..Limits::default()
    };
    assert_refused(
        open_with(three.clone(), limits),
        PublicationError::LimitExceeded {
            kind: LimitKind::Entries,
        },
    );
    assert_refused(
        open_with(
            three.clone(),
            Limits {
                max_input_bytes: u64::try_from(three.len()).unwrap() - 1,
                ..Limits::default()
            },
        ),
        PublicationError::InputTooLarge {
            limit: u64::try_from(three.len()).unwrap() - 1,
        },
    );
    let at_limit = Limits {
        max_input_bytes: u64::try_from(three.len()).unwrap(),
        max_entries: 3,
        ..Limits::default()
    };
    assert!(open_with(three, at_limit).is_ok());

    let zeros = vec![0u8; 2 << 20];
    let bomb = zip_of(vec![RawEntry::deflated("zeros", &zeros)]);
    let mut archive = open_with(
        bomb.clone(),
        Limits {
            max_ratio: 10,
            ..Limits::default()
        },
    )
    .unwrap();
    assert_refused(
        read_entry(&mut archive, 0),
        PublicationError::LimitExceeded {
            kind: LimitKind::Ratio,
        },
    );
    let mut archive = open_with(
        bomb.clone(),
        Limits {
            max_ratio: 10_000,
            ..Limits::default()
        },
    )
    .unwrap();
    assert_eq!(read_entry(&mut archive, 0).unwrap(), zeros);

    let small_entries = Limits {
        max_entry_bytes: 1000,
        ..Limits::default()
    };
    assert_refused(
        open_with(bomb, small_entries),
        PublicationError::LimitExceeded {
            kind: LimitKind::EntryBytes,
        },
    );
    let mut understated = RawEntry::deflated("zeros", &zeros);
    understated.uncompressed_size = Some(999);
    let mut archive = open_with(
        zip_of(vec![understated]),
        Limits {
            max_ratio: 10_000,
            ..small_entries
        },
    )
    .unwrap();
    assert_refused(
        read_entry(&mut archive, 0),
        PublicationError::LimitExceeded {
            kind: LimitKind::EntryBytes,
        },
    );

    let two = zip_of(vec![
        RawEntry::stored("a", vec![1; 600]),
        RawEntry::stored("b", vec![2; 600]),
    ]);
    let mut archive = open_with(
        two.clone(),
        Limits {
            max_total_bytes: 1000,
            ..Limits::default()
        },
    )
    .unwrap();
    assert_eq!(read_entry(&mut archive, 0).unwrap(), vec![1; 600]);
    assert_refused(
        read_entry(&mut archive, 1),
        PublicationError::LimitExceeded {
            kind: LimitKind::TotalBytes,
        },
    );

    let mut archive = open_with(
        two,
        Limits {
            max_document_bytes: 599,
            ..Limits::default()
        },
    )
    .unwrap();
    assert_refused(
        archive.read_document(0),
        PublicationError::LimitExceeded {
            kind: LimitKind::DocumentBytes,
        },
    );
    assert!(archive.read_document(7).is_err());
    assert!(archive.reader(7).is_err());
}

#[test]
fn refuses_false_sizes() {
    let plain = b"some text to deflate ".repeat(10);
    let falsified = |change: &dyn Fn(&mut RawEntry)| {
        let mut entry = RawEntry::deflated("a.txt", &plain);
        change(&mut entry);
        open(zip_of(vec![entry])).unwrap()
    };
    let size = u32::try_from(plain.len()).unwrap();
    for wrong in [size + 1, size * 2, size - 1, 1] {
        let mut archive = falsified(&|e| e.uncompressed_size = Some(wrong));
        assert_refused(
            read_entry(&mut archive, 0),
            h(Hostile::SizeMismatch, Some(0)),
        );
    }
    let mut archive = falsified(&|e| e.crc32 = Some(crc32fast::hash(&plain) ^ 1));
    assert_refused(
        read_entry(&mut archive, 0),
        h(Hostile::CrcMismatch, Some(0)),
    );

    let mut corrupt = RawEntry::deflated("a.txt", &plain);
    corrupt.data = vec![0xff; corrupt.data.len()];
    let mut archive = open(zip_of(vec![corrupt])).unwrap();
    assert_refused(
        read_entry(&mut archive, 0),
        PublicationError::Unreadable {
            kind: Unreadable::NotZip,
            entry: Some(0),
        },
    );

    let mut stored = RawEntry::stored("a.txt", b"stored data");
    stored.crc32 = Some(1);
    let mut archive = open(zip_of(vec![stored])).unwrap();
    assert_refused(
        read_entry(&mut archive, 0),
        h(Hostile::CrcMismatch, Some(0)),
    );

    let mut short = RawEntry::stored("a.txt", b"stored data");
    short.compressed_size = Some(5);
    assert_refused(open(zip_of(vec![short])), h(Hostile::SizeMismatch, Some(0)));
    let mut long = RawEntry::stored("a.txt", b"stored data");
    long.uncompressed_size = Some(50);
    assert_refused(open(zip_of(vec![long])), h(Hostile::SizeMismatch, Some(0)));
}

fn noise(length: usize) -> Vec<u8> {
    let mut state = 0x2545_f491_4f6c_dd1d_u64;
    (0..length)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state.to_le_bytes()[0]
        })
        .collect()
}

#[test]
fn refuses_bytes_after_the_deflate_stream() {
    for plain in [
        Vec::new(),
        b"x".to_vec(),
        b"hidden ".repeat(20),
        vec![0; 100_000],
        noise(100_000),
    ] {
        let exact = RawEntry::deflated("a.txt", &plain);
        let mut archive = open(zip_of(vec![exact.clone()])).unwrap();
        assert_eq!(read_entry(&mut archive, 0).unwrap(), plain);
        for left in (1..=9).chain([40_000]) {
            let mut entry = exact.clone();
            entry.data.extend(noise(left));
            let mut archive = open(zip_of(vec![entry])).unwrap();
            assert_refused(
                read_entry(&mut archive, 0),
                h(Hostile::SizeMismatch, Some(0)),
            );
            assert_refused(archive.read_document(0), h(Hostile::SizeMismatch, Some(0)));
        }
    }
}

#[test]
fn drops_a_stale_caller_error() {
    let mut corrupt = RawEntry::deflated("a.txt", b"some text");
    corrupt.data = vec![0xff; corrupt.data.len()];
    let mut archive = open(zip_of(vec![corrupt])).unwrap();
    archive.slot.put(io::Error::other("stale"));
    assert_refused(
        read_entry(&mut archive, 0),
        PublicationError::Unreadable {
            kind: Unreadable::NotZip,
            entry: Some(0),
        },
    );
}

const ZIP64_PLAIN: &[u8] = b"an entry behind ZIP64 fields, an entry behind ZIP64 fields";

struct Zip64 {
    entries: u64,
    end_record_entries: u16,
    record_size: u64,
    record_disk: u32,
    locator_disk: u32,
    gap: &'static [u8],
    central_extra: bool,
}

impl Default for Zip64 {
    fn default() -> Self {
        Self {
            entries: 1,
            end_record_entries: u16::MAX,
            record_size: 44,
            record_disk: 0,
            locator_disk: 0,
            gap: b"",
            central_extra: true,
        }
    }
}

impl Zip64 {
    fn build(&self) -> Vec<u8> {
        let size = u64::try_from(ZIP64_PLAIN.len()).unwrap();
        let mut entry = RawEntry::deflated("a.txt", ZIP64_PLAIN);
        let compressed = u64::try_from(entry.data.len()).unwrap();
        entry.version_needed = 45;
        entry.flags |= FLAG_DESCRIPTOR;
        entry.data_descriptor = [
            &DESCRIPTOR_SIGNATURE.to_le_bytes()[..],
            &crc32fast::hash(ZIP64_PLAIN).to_le_bytes(),
            &compressed.to_le_bytes(),
            &size.to_le_bytes(),
        ]
        .concat();
        entry.local_extra = extra(EXTRA_ZIP64, &[0; 16]);
        if self.central_extra {
            let fields = [size, compressed, 0].map(u64::to_le_bytes).concat();
            entry.central_extra = extra(EXTRA_ZIP64, &fields);
        }
        entry.compressed_size = Some(u32::MAX);
        entry.uncompressed_size = Some(u32::MAX);
        let (mut bytes, layout) = RawZip {
            entries: vec![entry],
            ..RawZip::default()
        }
        .build_with_layout();
        let header_start = layout.central_directory.start + 42;
        bytes[header_start..header_start + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        bytes.truncate(layout.end_record.start);

        let record_at = u64::try_from(bytes.len()).unwrap();
        let mut record = [
            &ZIP64_END_SIGNATURE.to_le_bytes()[..],
            &self.record_size.to_le_bytes(),
            &45u16.to_le_bytes(),
            &45u16.to_le_bytes(),
            &self.record_disk.to_le_bytes(),
            &0u32.to_le_bytes(),
            &self.entries.to_le_bytes(),
            &self.entries.to_le_bytes(),
            &u64::try_from(layout.central_directory.len())
                .unwrap()
                .to_le_bytes(),
            &u64::try_from(layout.central_directory.start)
                .unwrap()
                .to_le_bytes(),
        ]
        .concat();
        record.truncate(12 + usize::try_from(self.record_size).unwrap());
        bytes.extend(record);
        bytes.extend_from_slice(self.gap);
        bytes.extend(ZIP64_LOCATOR_SIGNATURE.to_le_bytes());
        bytes.extend(self.locator_disk.to_le_bytes());
        bytes.extend(record_at.to_le_bytes());
        bytes.extend(1u32.to_le_bytes());
        bytes.extend(END_SIGNATURE.to_le_bytes());
        bytes.extend([0; 4]);
        bytes.extend(self.end_record_entries.to_le_bytes());
        bytes.extend(self.end_record_entries.to_le_bytes());
        bytes.extend([0xff; 8]);
        bytes.extend([0; 2]);
        bytes
    }
}

#[test]
fn opens_zip64() {
    let mut archive = open(Zip64::default().build()).unwrap();
    assert_eq!(archive.entries().len(), 1);
    assert_eq!(
        archive.entries()[0].size,
        u64::try_from(ZIP64_PLAIN.len()).unwrap()
    );
    assert_eq!(read_entry(&mut archive, 0).unwrap(), ZIP64_PLAIN);
}

#[test]
fn refuses_forged_zip64() {
    let too_many = || PublicationError::LimitExceeded {
        kind: LimitKind::Entries,
    };
    let not_zip_at = |entry| PublicationError::Unreadable {
        kind: Unreadable::NotZip,
        entry,
    };
    for (zip, expected) in [
        (
            Zip64 {
                entries: 20_000,
                ..Zip64::default()
            },
            too_many(),
        ),
        (
            Zip64 {
                entries: u64::MAX,
                ..Zip64::default()
            },
            too_many(),
        ),
        (
            Zip64 {
                entries: 2,
                ..Zip64::default()
            },
            h(Hostile::InconsistentHeaders, None),
        ),
        (
            Zip64 {
                end_record_entries: 2,
                ..Zip64::default()
            },
            h(Hostile::InconsistentHeaders, None),
        ),
        (
            Zip64 {
                gap: b"junk",
                ..Zip64::default()
            },
            h(Hostile::DataOutsideEntries, None),
        ),
        (
            Zip64 {
                record_disk: 1,
                ..Zip64::default()
            },
            h(Hostile::SplitArchive, None),
        ),
        (
            Zip64 {
                locator_disk: 1,
                ..Zip64::default()
            },
            h(Hostile::SplitArchive, None),
        ),
        (
            Zip64 {
                record_size: 43,
                ..Zip64::default()
            },
            not_zip_at(None),
        ),
        (
            Zip64 {
                record_size: 20,
                ..Zip64::default()
            },
            not_zip_at(None),
        ),
        (
            Zip64 {
                central_extra: false,
                ..Zip64::default()
            },
            not_zip_at(Some(0)),
        ),
    ] {
        assert_refused(open(zip.build()), expected);
    }
}

#[test]
fn refuses_non_zip() {
    for bytes in [
        Vec::new(),
        noise(100),
        sample_pdf(1, None),
        b"PK\x03\x04".to_vec(),
    ] {
        assert_refused(
            open(bytes),
            PublicationError::Unreadable {
                kind: Unreadable::NotZip,
                entry: None,
            },
        );
    }
}

/// A reader that fails every read and seek once `broken` is set.
struct Breaking {
    inner: Cursor<Vec<u8>>,
    broken: Rc<Cell<bool>>,
    after: u64,
}

impl Breaking {
    fn check(&self) -> io::Result<()> {
        if self.broken.get() && self.inner.position() >= self.after {
            Err(io::Error::other("test reader failure"))
        } else {
            Ok(())
        }
    }
}

impl Read for Breaking {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.check()?;
        self.inner.read(buf)
    }
}

impl Seek for Breaking {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        let at = self.inner.seek(position)?;
        self.check()?;
        Ok(at)
    }
}

#[track_caller]
fn assert_caller_error(error: &PublicationError) {
    let PublicationError::Io(io) = error else {
        panic!("expected the caller's error, got {error:?}");
    };
    assert_eq!(io.to_string(), "test reader failure");
    let source = error.source().unwrap();
    assert_eq!(source.to_string(), "test reader failure");
}

#[test]
fn errors_hold_no_zip_text() {
    let (_, bytes) = sample();
    let length = u64::try_from(bytes.len()).unwrap();
    for after in (0..length).step_by(97) {
        let broken = Rc::new(Cell::new(true));
        let input = Breaking {
            inner: Cursor::new(bytes.clone()),
            broken,
            after,
        };
        match SafeArchive::open(input, &Limits::default()) {
            Ok(_) => {}
            Err(error) => assert_caller_error(&error),
        }
    }

    let broken = Rc::new(Cell::new(false));
    let input = Breaking {
        inner: Cursor::new(bytes.clone()),
        broken: broken.clone(),
        after: 0,
    };
    let mut archive = SafeArchive::open(input, &Limits::default()).unwrap();
    broken.set(true);
    for index in 0..archive.entries().len() {
        assert_caller_error(&read_entry(&mut archive, index).unwrap_err());
        assert_caller_error(&archive.read_document(index).unwrap_err());
    }

    let mut archive = open(bytes.clone()).unwrap();
    let index = archive.find("META-INF/container.xml").unwrap().index;
    let mut reader = archive.reader(index).unwrap();
    let mut buf = [0; 4];
    reader.read_exact(&mut buf).unwrap();
    drop(reader);
    assert!(read_entry(&mut archive, index).is_ok());
}

fn exercise(bytes: Vec<u8>) {
    let Ok(mut archive) = open(bytes) else {
        return;
    };
    for index in 0..archive.entries().len() {
        let _ = read_entry(&mut archive, index);
        let _ = archive.read_document(index);
    }
}

fn three_entries() -> &'static (Vec<u8>, Vec<std::ops::Range<usize>>) {
    static ZIP: OnceLock<(Vec<u8>, Vec<std::ops::Range<usize>>)> = OnceLock::new();
    ZIP.get_or_init(|| {
        let mut described = RawEntry::deflated("b/c.xhtml", b"<html>deflated</html>".repeat(8));
        described.flags |= FLAG_DESCRIPTOR;
        described.data_descriptor = descriptor(
            described.crc32.unwrap(),
            u32::try_from(described.data.len()).unwrap(),
            described.uncompressed_size.unwrap(),
            true,
        );
        let (bytes, layout) = RawZip {
            entries: vec![
                RawEntry::stored("mimetype", b"application/epub+zip"),
                described,
                RawEntry::stored("d.png", deflate(b"not really a png")),
            ],
            ..RawZip::default()
        }
        .build_with_layout();
        let mut regions = layout.local_headers.clone();
        regions.push(layout.central_directory.clone());
        regions.push(layout.end_record.clone());
        (bytes, regions)
    })
}

#[test]
fn three_entries_open() {
    let (bytes, _) = three_entries();
    let mut archive = open(bytes.clone()).unwrap();
    for index in 0..3 {
        read_entry(&mut archive, index).unwrap();
    }
}

#[derive(Debug, Clone)]
enum Case {
    Mutated(usize, Vec<(usize, u8)>),
    Truncated(usize),
    Zip64(Vec<(usize, u8)>),
    Random(Vec<u8>),
}

fn case() -> impl Strategy<Value = Case> {
    prop_oneof![
        (
            0usize..5,
            prop::collection::vec((any::<usize>(), any::<u8>()), 1..=8)
        )
            .prop_map(|(region, writes)| Case::Mutated(region, writes)),
        (0usize..64).prop_map(Case::Truncated),
        prop::collection::vec((any::<usize>(), any::<u8>()), 1..=8).prop_map(Case::Zip64),
        prop::collection::vec(any::<u8>(), 0..4096).prop_map(Case::Random),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn never_panics(case in case()) {
        let bytes = match case {
            Case::Mutated(region, writes) => {
                let (bytes, regions) = three_entries();
                let mut bytes = bytes.clone();
                let range = regions[region].clone();
                for (at, byte) in writes {
                    bytes[range.start + at % range.len()] = byte;
                }
                bytes
            }
            Case::Truncated(k) => {
                let (_, bytes) = sample();
                bytes[..bytes.len() * k / 64].to_vec()
            }
            Case::Zip64(writes) => {
                let mut bytes = Zip64::default().build();
                let length = bytes.len();
                for (at, byte) in writes {
                    bytes[at % length] = byte;
                }
                bytes
            }
            Case::Random(bytes) => bytes,
        };
        exercise(bytes);
    }
}

#[test]
fn never_panics_on_any_truncation() {
    let (_, bytes) = sample();
    for k in 0..64 {
        exercise(bytes[..bytes.len() * k / 64].to_vec());
    }
}
