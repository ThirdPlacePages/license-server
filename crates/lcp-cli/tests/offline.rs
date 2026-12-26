//! The commands of `lcp` that need no database, run as processes with no
//! configuration variable and no database (AC6).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::unreachable
)]

mod common;

use std::ffi::OsStr;
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::process::Output;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use common::{TempDir, lcp, run, stderr, stdout, write_secret};
use lcp_crypto::profile::{BASIC_PROFILE_URI, BasicProfile, Profiles};
use lcp_crypto::secret::{ContentKey, UserKey};
use lcp_crypto::signing::SigningCredential;
use lcp_license::issue::{IssueRequest, IssueSettings, UserField, UserRequest, issue};
use lcp_license::lifecycle::{Client, ClientValue, LicenseEvent};
use lcp_license::record::{LicenseKind, LicenseRecord, LoanTerms, PublicationLink, Rights};
use lcp_license::render::render_license;
use lcp_license::status_document::{StatusSettings, render_status};
use lcp_protocol::status::EventType;
use lcp_protocol::timestamp::Timestamp;
use lcp_publication::limits::Limits;
use lcp_test_support::certs::{self, ChainOptions, CrlOptions, TestChain};
use lcp_test_support::epub::{EpubBuilder, Method};
use lcp_test_support::pdf::sample_pdf;
use lcp_test_support::png::png_1x1;
use lcp_test_support::raw_zip::{RawEntry, RawZip};
use sha2::{Digest, Sha256};
use time::{Duration, OffsetDateTime};
use zip::ZipArchive;

const PASSPHRASE: &str = "lcp-cli throwaway passphrase";

fn assert_exit(output: &Output, code: i32) {
    assert_eq!(
        output.status.code(),
        Some(code),
        "standard output:\n{}\nstandard error:\n{}",
        stdout(output),
        stderr(output)
    );
}

fn has_line(output: &Output, line: &str) -> bool {
    stdout(output).lines().any(|found| found == line)
}

fn assert_line(output: &Output, line: &str) {
    assert!(
        has_line(output, line),
        "no line {line:?} in:\n{}",
        stdout(output)
    );
}

fn encrypt(input: &Path, output: &Path, key: &Path, more: &[&dyn AsRef<OsStr>]) -> Output {
    let mut args: Vec<&dyn AsRef<OsStr>> = vec![&"encrypt", &input, &output, &"--key-out", &key];
    args.extend_from_slice(more);
    run(&args)
}

/// The Content Key of the file `--key-out` wrote, after checking its mode and
/// shape.
fn content_key(path: &Path) -> (ContentKey, String) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    let text = fs::read_to_string(path).unwrap();
    let digits = text.strip_suffix('\n').unwrap().to_owned();
    assert_eq!(digits.len(), 64);
    assert!(digits.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')));
    let key = ContentKey::from_slice(&hex::decode(&digits).unwrap()).unwrap();
    (key, digits)
}

fn assert_holds_no(output: &Output, secret: &str) {
    for text in [stdout(output), stderr(output)] {
        assert!(!text.to_lowercase().contains(&secret.to_lowercase()));
    }
}

#[test]
fn encrypt_epub_then_inspect() {
    let dir = TempDir::new();
    let builder = EpubBuilder::epub3();
    let input = dir.write("in.epub", builder.build());
    let (protected, key_file) = (dir.join("out.epub"), dir.join("content.key"));

    let output = encrypt(&input, &protected, &key_file, &[]);
    assert_exit(&output, 0);
    let (key, digits) = content_key(&key_file);
    assert_holds_no(&output, &digits);
    let bytes = fs::read(&protected).unwrap();
    assert_line(&output, "format: EPUB");
    assert_line(&output, &format!("size: {}", bytes.len()));
    assert_line(
        &output,
        &format!("sha256: {}", hex::encode(Sha256::digest(&bytes))),
    );

    let inspection = run(&[&"inspect", &protected]);
    assert_exit(&inspection, 0);
    assert_line(&inspection, "format: EPUB");
    assert_line(&inspection, "lcp protected: yes");
    assert!(stdout(&inspection).lines().any(|line| {
        line.starts_with("entry: OEBPS/text/chapter1.xhtml: ")
            && line.contains("encrypted with LCP")
    }));
    assert_holds_no(&inspection, &digits);

    let mut decrypted = Cursor::new(Vec::new());
    lcp_publication::epub::decrypt(
        Cursor::new(&bytes),
        &key,
        &mut decrypted,
        &Limits::default(),
    )
    .unwrap();
    let mut archive = ZipArchive::new(decrypted).unwrap();
    for (path, expected) in builder.entries() {
        let mut found = Vec::new();
        archive
            .by_name(&path)
            .unwrap()
            .read_to_end(&mut found)
            .unwrap();
        assert!(found == expected, "{path} differs");
    }
}

#[test]
fn encrypt_pdf_with_cover() {
    let dir = TempDir::new();
    let pdf = sample_pdf(2, None);
    let input = dir.write("in.pdf", &pdf);
    let cover = dir.write("cover.png", png_1x1());
    let (protected, key_file) = (dir.join("out.lcpdf"), dir.join("content.key"));

    let output = encrypt(
        &input,
        &protected,
        &key_file,
        &[
            &"--title",
            &"Two pages",
            &"--cover",
            &cover,
            &"--cover-type",
            &"png",
        ],
    );
    assert_exit(&output, 0);
    assert_line(&output, "format: LCP for PDF package");
    assert_line(&output, "pages: 2");
    let (key, digits) = content_key(&key_file);
    assert_holds_no(&output, &digits);

    let inspection = run(&[&"inspect", &protected]);
    assert_exit(&inspection, 0);
    assert_line(&inspection, "format: LCP for PDF package");
    assert_line(&inspection, "title: Two pages");
    assert_line(&inspection, "pages: 2");
    assert_line(&inspection, "cover: cover.png");

    let mut decrypted = Vec::new();
    lcp_publication::pdf::decrypt(
        fs::File::open(&protected).unwrap(),
        &key,
        &mut decrypted,
        &Limits::default(),
    )
    .unwrap();
    assert!(decrypted == pdf);
}

#[test]
fn encrypt_refuses_existing_output_and_hostile_input() {
    let dir = TempDir::new();
    let input = dir.write("in.epub", EpubBuilder::epub3().build());
    let (protected, key_file) = (dir.join("out.epub"), dir.join("content.key"));

    fs::write(&protected, "mine").unwrap();
    let output = encrypt(&input, &protected, &key_file, &[]);
    assert_exit(&output, 1);
    assert!(stderr(&output).starts_with("lcp: the output file cannot be created: "));
    assert_eq!(fs::read_to_string(&protected).unwrap(), "mine");
    assert!(!key_file.exists());
    fs::remove_file(&protected).unwrap();

    fs::write(&key_file, "mine").unwrap();
    let output = encrypt(&input, &protected, &key_file, &[]);
    assert_exit(&output, 1);
    assert!(stderr(&output).starts_with("lcp: the --key-out file cannot be created: "));
    assert_eq!(fs::read_to_string(&key_file).unwrap(), "mine");
    assert!(!protected.exists());
    fs::remove_file(&key_file).unwrap();

    let traversal = RawZip {
        entries: vec![
            RawEntry::stored("mimetype", "application/epub+zip"),
            RawEntry::stored("../escape.txt", "x"),
        ],
        ..RawZip::default()
    };
    let hostile = dir.write("hostile.epub", traversal.build());
    let text = dir.write("notes.txt", "neither");
    let broken = dir.write("broken.pdf", "%PDF-1.7\nnot a PDF");
    for bad in [&hostile, &text, &broken, &dir.join("missing.epub")] {
        let output = encrypt(bad, &protected, &key_file, &[]);
        assert_exit(&output, 1);
        assert!(stderr(&output).starts_with("lcp: "), "{}", stderr(&output));
        assert!(!protected.exists() && !key_file.exists(), "{bad:?}");
    }

    let cover = dir.write("cover.png", png_1x1());
    let output = encrypt(
        &input,
        &protected,
        &key_file,
        &[&"--cover", &cover, &"--cover-type", &"png"],
    );
    assert_exit(&output, 2);
    let output = encrypt(&input, &protected, &key_file, &[&"--cover", &cover]);
    assert_exit(&output, 2);
    let output = encrypt(&input, &protected, &key_file, &[&"--title", &"Mine"]);
    assert_exit(&output, 2);
    assert_eq!(
        stderr(&output),
        "lcp: --title: an EPUB takes its title from its package document\n"
    );
    assert!(!protected.exists() && !key_file.exists());
}

#[test]
fn encrypt_refuses_a_cover_that_is_no_regular_file_or_too_large() {
    let dir = TempDir::new();
    let input = dir.write("in.pdf", sample_pdf(1, None));
    let (protected, key_file) = (dir.join("out.lcpdf"), dir.join("content.key"));
    let large = dir.write("large.png", vec![0; (16 << 20) + 1]);
    for (cover, message) in [
        (
            dir.path().to_path_buf(),
            "lcp: the --cover file is not a regular file\n",
        ),
        (
            large,
            "lcp: the --cover file is larger than 16777216 bytes\n",
        ),
    ] {
        let output = encrypt(
            &input,
            &protected,
            &key_file,
            &[&"--cover", &cover, &"--cover-type", &"png"],
        );
        assert_exit(&output, 1);
        assert_eq!(stderr(&output), message);
        assert!(!protected.exists() && !key_file.exists());
    }
}

/// A summary that cannot be written leaves neither file, so that the same
/// command can be run again.
#[test]
fn encrypt_with_a_closed_standard_output_leaves_no_file() {
    use std::process::Stdio;

    let dir = TempDir::new();
    let input = dir.write("in.epub", EpubBuilder::epub3().build());
    let (protected, key_file) = (dir.join("out.epub"), dir.join("content.key"));
    let mut command = lcp();
    command
        .args(
            [
                &"encrypt" as &dyn AsRef<OsStr>,
                &input,
                &protected,
                &"--key-out",
                &key_file,
            ]
            .map(AsRef::as_ref),
        )
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn().unwrap();
    drop(child.stdout.take());
    let output = child.wait_with_output().unwrap();
    assert_exit(&output, 1);
    assert!(stderr(&output).starts_with("lcp: cannot write to standard output: "));
    assert!(!protected.exists() && !key_file.exists());

    let output = encrypt(&input, &protected, &key_file, &[]);
    assert_exit(&output, 0);
}

/// Hostile archives are refused, and a name a terminal would act on is shown
/// escaped.
#[test]
fn inspect_hostile_zip() {
    let dir = TempDir::new();
    let mimetype = || RawEntry::stored("mimetype", "application/epub+zip");
    let cases = [
        (
            "traversal.epub",
            vec![mimetype(), RawEntry::stored("../escape.txt", "x")],
            "hostile input in entry 1: an unsafe entry name",
        ),
        (
            "absolute.epub",
            vec![mimetype(), RawEntry::stored("/etc/passwd", "x")],
            "hostile input in entry 1: an unsafe entry name",
        ),
        (
            "duplicate.epub",
            vec![
                mimetype(),
                RawEntry::stored("a.txt", "x"),
                RawEntry::stored("A.txt", "y"),
            ],
            "hostile input in entry 2: two entry names that are the same once normalised",
        ),
        (
            "lying-size.epub",
            vec![
                mimetype(),
                RawEntry {
                    uncompressed_size: Some(u32::MAX),
                    ..RawEntry::stored("big.txt", "x")
                },
            ],
            "cannot read entry 1: not a readable ZIP archive or Deflate stream",
        ),
    ];
    for (name, entries, message) in cases {
        let zip = RawZip {
            entries,
            ..RawZip::default()
        };
        let output = run(&[&"inspect", &dir.write(name, zip.build())]);
        assert_exit(&output, 1);
        assert_eq!(stderr(&output), format!("lcp: {message}\n"), "{name}");
    }

    let named = EpubBuilder::epub3().entry("OEBPS/a\u{1b}[31m\u{202e}.txt", "x", Method::Stored);
    let output = run(&[&"inspect", &dir.write("named.epub", named.build())]);
    assert_exit(&output, 0);
    assert_line(
        &output,
        r"entry: OEBPS/a\u{1b}[31m\u{202e}.txt: stored, 1 bytes, 1 compressed, clear",
    );
    assert!(!output.stdout.contains(&0x1b));
    assert!(!stdout(&output).contains('\u{202e}'));
}

struct Licence {
    chain: TestChain,
    record: LicenseRecord,
    bytes: Vec<u8>,
    now: OffsetDateTime,
}

/// A loan that began an hour ago, signed by a throwaway chain.
fn licence() -> Licence {
    let chain = certs::chain();
    let now = OffsetDateTime::now_utc();
    let at = |offset: Duration| Timestamp::from_datetime(now + offset).unwrap();
    let request = IssueRequest {
        publication_id: "pub-1".to_owned(),
        publication: PublicationLink {
            href: "https://provider.example/publications/sample.epub".to_owned(),
            media_type: "application/epub+zip".to_owned(),
            title: Some("Sample".to_owned()),
            length: 4096,
            sha256: lcp_crypto::hash::sha256(b"sample"),
        },
        kind: LicenseKind::Loan(LoanTerms {
            max_end: at(Duration::days(40)),
            renew_period: Duration::days(7),
        }),
        rights: Rights {
            print: Some(10),
            copy: Some(5000),
            start: Some(at(-Duration::hours(1))),
            end: Some(at(Duration::days(14))),
        },
        user: UserRequest {
            id: Some("user-1".to_owned()),
            email: Some(UserField::encrypted("reader@example.org")),
            name: None,
        },
        text_hint: "The throwaway passphrase".to_owned(),
        hint_url: "https://provider.example/hint/{license_id}".to_owned(),
        reference: None,
    };
    let settings = IssueSettings {
        provider: "https://provider.example".to_owned(),
        status_url: Some("https://provider.example/lsd/{license_id}".to_owned()),
        default_profile: BASIC_PROFILE_URI.to_owned(),
        allow_test_profile: true,
    };
    let mut profiles = Profiles::new();
    profiles.register(Box::new(BasicProfile)).unwrap();
    let record = issue(
        request,
        &ContentKey::generate().unwrap(),
        &UserKey::from_passphrase(PASSPHRASE),
        &profiles,
        &settings,
        now,
    )
    .unwrap();
    let credential = SigningCredential::from_pem_or_der(
        chain.provider.certificate_pem.as_bytes(),
        chain.provider.private_key_pkcs8_pem.as_bytes(),
        now,
    )
    .unwrap();
    let bytes = render_license(&record, BASIC_PROFILE_URI, &[credential])
        .unwrap()
        .bytes;
    Licence {
        chain,
        record,
        bytes,
        now,
    }
}

#[test]
fn inspect_licence_and_status() {
    let dir = TempDir::new();
    let licence = licence();
    let file = dir.write("licence.lcpl", &licence.bytes);

    let output = run(&[&"inspect", &file]);
    assert_exit(&output, 0);
    assert_line(&output, "document: License Document");
    assert_line(&output, &format!("id: {}", licence.record.id.as_str()));
    assert_line(&output, "provider: https://provider.example");
    assert_line(&output, "rights.print: 10");
    assert_line(&output, "user id: user-1");
    assert_line(&output, "encrypted user fields: email");
    assert_line(
        &output,
        &format!(
            "certificate sha256: {}",
            hex::encode(Sha256::digest(&licence.chain.provider.certificate_der))
        ),
    );
    assert!(
        stdout(&output).contains("link: rel=publication type=application/epub+zip length=4096")
    );
    assert!(!stdout(&output).contains("reader@example.org"));

    let at = Timestamp::from_datetime(licence.now).unwrap();
    let events = [LicenseEvent {
        event_type: EventType::Register,
        timestamp: at,
        client: Client {
            id: Some(ClientValue::new("device-1").unwrap()),
            name: Some(ClientValue::new("Throwaway Device").unwrap()),
        },
    }];
    let status = render_status(
        &licence.record,
        &events,
        &StatusSettings::new("https://provider.example").unwrap(),
        at,
    )
    .unwrap();
    let file = dir.write("status.json", status.to_json_bytes());
    let output = run(&[&"inspect", &file]);
    assert_exit(&output, 0);
    assert_line(&output, "document: Status Document");
    assert_line(&output, &format!("id: {}", licence.record.id.as_str()));
    assert_line(&output, "status: ready");
    assert_line(&output, "events: 1");
    assert_line(&output, "event: register");
    assert!(!stdout(&output).contains("device-1"));
    assert!(!stdout(&output).contains("Throwaway Device"));

    let hostile = String::from_utf8(licence.bytes)
        .unwrap()
        .replace("\"user-1\"", "\"user\\u001b[31m\\u202e\"");
    let file = dir.write("hostile.lcpl", hostile);
    let output = run(&[&"inspect", &file]);
    assert_exit(&output, 0);
    assert_line(&output, "user id: user\\u{1b}[31m\\u{202e}");
    assert!(!output.stdout.contains(&0x1b));
    assert!(!stdout(&output).contains('\u{202e}'));

    let oversized = format!("{{\"encryption\":\"{}\"}}", "x".repeat(2 << 20));
    for (name, bytes) in [
        ("malformed.json", "{\"id\": "),
        ("oversized.json", oversized.as_str()),
        ("other.json", "{\"id\": \"1\"}"),
        ("bare.pdf", "%PDF-1.7\n"),
        ("notes.txt", "neither"),
        ("empty", ""),
        ("truncated.epub", "PK\u{3}\u{4}"),
    ] {
        let file = dir.write(name, bytes);
        let output = run(&[&"inspect", &file]);
        assert_exit(&output, 1);
        assert!(stderr(&output).starts_with("lcp: "), "{name}");
    }
}

/// Runs `lcp verify` on `licence` against the root in `root`.
fn verify(licence: &Path, root: &Path, more: &[&dyn AsRef<OsStr>]) -> Output {
    let mut args: Vec<&dyn AsRef<OsStr>> = vec![&"verify", &licence, &"--root", &root];
    args.extend_from_slice(more);
    run(&args)
}

/// The licence with the first character of its signature changed.
fn tampered(licence: &[u8]) -> String {
    let text = std::str::from_utf8(licence).unwrap();
    let (before, after) = text.split_once("\"value\":\"").unwrap();
    let other = if after.starts_with('A') { 'B' } else { 'A' };
    format!("{before}\"value\":\"{other}{}", &after[1..])
}

#[test]
fn verify_valid_tampered_and_revoked() {
    let dir = TempDir::new();
    let licence = licence();
    let file = dir.write("licence.lcpl", &licence.bytes);
    let root = dir.write("root.pem", &licence.chain.root.certificate_pem);

    let output = verify(&file, &root, &[]);
    assert_exit(&output, 0);
    for line in [
        "document: read",
        "signature: valid, over the canonical form of the specification",
        "certificate path: valid",
        "certificate date at signing: valid",
        "certificate date at issue: valid",
        "revocation: not checked",
        "rights: within",
        "key check: not checked",
        "valid",
    ] {
        assert_line(&output, line);
    }

    let user_key = UserKey::from_passphrase(PASSPHRASE);
    let hex_key = hex::encode(user_key.expose_secret());
    let base64_key = STANDARD.encode(user_key.expose_secret());
    for (name, text) in [("hex.key", &hex_key), ("base64.key", &base64_key)] {
        let key_file = write_secret(&dir, name, format!("{text}\n"));
        let output = verify(&file, &root, &[&"--user-key-file", &key_file]);
        assert_exit(&output, 0);
        assert_line(&output, "key check: valid");
        assert_holds_no(&output, text);
    }

    let wrong = hex::encode(UserKey::from_passphrase("another").expose_secret());
    let key_file = write_secret(&dir, "wrong.key", &wrong);
    let output = verify(&file, &root, &[&"--user-key-file", &key_file]);
    assert_exit(&output, 1);
    assert_line(&output, "key check: invalid");
    assert_line(&output, "not valid");
    assert_holds_no(&output, &wrong);

    let short = &hex_key[..62];
    let key_file = write_secret(&dir, "short.key", short);
    let output = verify(&file, &root, &[&"--user-key-file", &key_file]);
    assert_exit(&output, 1);
    assert_eq!(
        stderr(&output),
        "lcp: --user-key-file: not a User Key of 64 hex digits or of 32 bytes in Base64\n"
    );
    assert_holds_no(&output, short);

    #[cfg(unix)]
    {
        let key_file = write_secret(&dir, "open.key", &hex_key);
        common::set_mode(&key_file, 0o644);
        let output = verify(&file, &root, &[&"--user-key-file", &key_file]);
        assert_exit(&output, 1);
        assert!(stderr(&output).contains("--user-key-file is unsafe"));
        assert_holds_no(&output, &hex_key);
    }

    let changed = dir.write("tampered.lcpl", tampered(&licence.bytes));
    let output = verify(&changed, &root, &[]);
    assert_exit(&output, 1);
    assert_line(&output, "signature: invalid");
    assert_line(&output, "not valid");

    let crl = |name: &str, revoked: &[&certs::TestCertificate]| -> PathBuf {
        dir.write(
            name,
            certs::crl(&licence.chain.root, revoked, &CrlOptions::default()),
        )
    };
    let empty = crl("empty.crl", &[]);
    let output = verify(&file, &root, &[&"--crl", &empty]);
    assert_exit(&output, 0);
    assert_line(&output, "revocation: not revoked");
    let revoking = crl("revoking.crl", &[&licence.chain.provider]);
    let output = verify(&file, &root, &[&"--crl", &revoking]);
    assert_exit(&output, 1);
    assert_line(&output, "revocation: revoked");

    let before = Timestamp::from_datetime(licence.now - Duration::days(2))
        .unwrap()
        .to_string();
    let output = verify(&file, &root, &[&"--at", &before]);
    assert_exit(&output, 1);
    assert_line(&output, "rights: not started");
    let output = verify(&file, &root, &[&"--at", &"yesterday"]);
    assert_exit(&output, 2);

    let other = certs::chain_with(&ChainOptions::default());
    let other_root = dir.write("other.pem", other.root.certificate_pem);
    let output = verify(&file, &other_root, &[]);
    assert_exit(&output, 1);
    assert!(stdout(&output).contains("certificate path: invalid: "));

    let output = verify(&file, &file, &[]);
    assert_exit(&output, 1);
    assert!(stderr(&output).starts_with("lcp: root certificate 0 "));
    let output = verify(&file, dir.path(), &[]);
    assert_exit(&output, 1);
    assert_eq!(
        stderr(&output),
        "lcp: a --root file is not a regular file\n"
    );
    let output = run(&[&"verify", &file]);
    assert_exit(&output, 2);

    let refused = dir.write("refused.lcpl", "{}");
    let output = verify(&refused, &root, &[]);
    assert_exit(&output, 1);
    assert!(stdout(&output).starts_with("document: refused: "));
    assert_line(&output, "not valid");
}

#[test]
fn token_new_prints_token_and_hash() {
    let new_token = || {
        let output = run(&[&"token", &"new"]);
        assert_exit(&output, 0);
        let value = |label: &str| {
            stdout(&output)
                .lines()
                .find_map(|line| line.strip_prefix(label).map(str::to_owned))
                .unwrap()
        };
        (value("token: "), value("sha256: "))
    };
    let (token, hash) = new_token();
    assert_eq!(token.len(), 64);
    assert_eq!(hash, hex::encode(Sha256::digest(token.as_bytes())));
    assert_ne!(new_token().0, token);
}

const KEK_2: &str = "2222222222222222222222222222222222222222222222222222222222222222";
const KEK_1: &str = "1111111111111111111111111111111111111111111111111111111111111111";

/// A configuration with two key-encryption keys, an active credential and a
/// retired one that expired.
fn configuration(dir: &TempDir, chain: &TestChain, expired: &TestChain) -> PathBuf {
    write_secret(dir, "kek-2.hex", KEK_2);
    write_secret(dir, "kek-1.hex", KEK_1);
    dir.write("provider.pem", &chain.provider.certificate_pem);
    write_secret(
        dir,
        "provider-key.pem",
        &chain.provider.private_key_pkcs8_pem,
    );
    dir.write("expired.pem", &expired.provider.certificate_pem);
    write_secret(
        dir,
        "expired-key.pem",
        &expired.provider.private_key_pkcs8_pem,
    );
    let database = dir.join("missing/lcp.sqlite");
    dir.write(
        "lcp.toml",
        format!(
            r#"
[service]
public_base_url = "https://lcp.example.org"
provider = "https://www.example.org"
allow_test_profile = true

[database]
url = "sqlite://{}"

[storage]
directory = "publications"

[keys]
current_kek = "kek-2"

[[keys.kek]]
id = "kek-2"
path = "kek-2.hex"

[[keys.kek]]
id = "kek-1"
path = "kek-1.hex"

[[keys.signing]]
certificate = "provider.pem"
private_key = "provider-key.pem"

[[keys.signing]]
certificate = "expired.pem"
private_key = "expired-key.pem"
retired = true
"#,
            database.display()
        ),
    )
}

#[test]
fn key_check_reads_configuration() {
    let dir = TempDir::new();
    let chain = certs::chain();
    let now = OffsetDateTime::now_utc();
    let expired = certs::chain_with(&ChainOptions {
        provider_not_before: now - Duration::days(30),
        provider_not_after: now - Duration::days(1),
    });
    let config = configuration(&dir, &chain, &expired);
    let check = || run(&[&"--config", &config, &"key", &"check"]);
    let fingerprint = |chain: &TestChain| {
        format!(
            "  sha256: {}",
            hex::encode(Sha256::digest(&chain.provider.certificate_der))
        )
    };

    let output = check();
    assert_exit(&output, 0);
    for line in [
        "current kek: kek-2",
        "retired kek: kek-1",
        "credential: active",
        "credential: retired",
        "  days left: expired",
        "  key bits: 2048",
    ] {
        assert_line(&output, line);
    }
    assert_line(&output, &fingerprint(&chain));
    assert_line(&output, &fingerprint(&expired));
    assert!(!stdout(&output).contains("warning: "));
    assert_holds_no(&output, KEK_1);
    assert_holds_no(&output, KEK_2);
    assert!(!dir.join("missing").exists());

    let output = lcp()
        .env("LCP_CONFIG", &config)
        .env("LCP_SERVICE_PUBLIC_BASE_URL", "http://lcp.example.org")
        .args(["key", "check"])
        .output()
        .unwrap();
    assert_exit(&output, 0);
    assert!(stdout(&output).contains("warning: service.public_base_url is an http URL"));

    let output = lcp()
        .env("LCP_CONFIG", &config)
        .env("LCP_NOTHING", "1")
        .args(["key", "check"])
        .output()
        .unwrap();
    assert_exit(&output, 1);
    assert_eq!(stderr(&output), "lcp: LCP_NOTHING names no setting\n");

    let output = run(&[&"key", &"check"]);
    assert_exit(&output, 1);
    assert!(stderr(&output).starts_with("lcp: no configuration file"));

    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let not_unicode = OsStr::from_bytes(b"\xff");
        let output = lcp()
            .env("LCP_CONFIG", &config)
            .env("OTHER_VARIABLE", not_unicode)
            .args(["key", "check"])
            .output()
            .unwrap();
        assert_exit(&output, 0);
        let output = lcp()
            .env("LCP_CONFIG", &config)
            .env("LCP_SERVICE_PROVIDER", not_unicode)
            .args(["key", "check"])
            .output()
            .unwrap();
        assert_exit(&output, 1);
        assert_eq!(
            stderr(&output),
            "lcp: LCP_SERVICE_PROVIDER is not valid Unicode\n"
        );

        common::set_mode(&dir.join("provider-key.pem"), 0o644);
        let output = check();
        assert_exit(&output, 1);
        assert!(
            stderr(&output).starts_with("lcp: keys.signing[0]: keys.signing.private_key is unsafe")
        );
        common::set_mode(&dir.join("provider-key.pem"), 0o600);
    }

    // The error and its source, on one line.
    dir.write("provider.pem", &expired.provider.certificate_pem);
    fs::write(
        dir.join("provider-key.pem"),
        &expired.provider.private_key_pkcs8_pem,
    )
    .unwrap();
    let output = check();
    assert_exit(&output, 1);
    assert_eq!(
        stderr(&output),
        "lcp: keys.signing[0]: the signing credential was refused: the certificate has expired\n"
    );
}
