//! The commands of `lcp` that use the database, run as processes against a
//! SQLite file and a PostgreSQL container (AC1). Every run is also checked for
//! secrets on its streams (AC6).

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
use std::path::Path;
use std::process::Output;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use common::{PASSPHRASE, TestConfig, on_both_engines, run, stderr, stdout, write_secret};
use lcp_crypto::secret::UserKey;
use lcp_protocol::json::Limits;
use lcp_protocol::status::{Status, parse_status};
use lcp_protocol::timestamp::{Timestamp, parse_rfc3339};
use lcp_store::store::Engine;
use lcp_test_support::certs::{self, ChainOptions};
use lcp_test_support::epub::EpubBuilder;
use lcp_test_support::pdf::sample_pdf;
use lcp_test_support::png::png_1x1;
use sha2::{Digest, Sha256};
use time::{Duration, OffsetDateTime};

const UNKNOWN_ID: &str = "00000000-0000-4000-8000-000000000000";
const HINT: &str = "The throwaway passphrase";
const HINT_URL: &str = "https://provider.example/hint/{license_id}";

on_both_engines!(
    migrate_then_full_flow,
    user_key_file_rules,
    refuses_unmigrated_database,
    user_erase,
    purge_and_rotate,
    outputs_hold_no_secret,
    late_signature_is_warned,
);

fn ok(output: Output) -> Output {
    assert_eq!(
        output.status.code(),
        Some(0),
        "standard output:\n{}\nstandard error:\n{}",
        stdout(&output),
        stderr(&output)
    );
    output
}

#[track_caller]
fn fails(output: &Output, code: i32, message: &str) {
    let error = stderr(output);
    assert_eq!(output.status.code(), Some(code), "standard error:\n{error}");
    assert!(error.contains(message), "no {message:?} in:\n{error}");
}

/// The value of the first `label: value` line of standard output.
#[track_caller]
fn value(output: &Output, label: &str) -> String {
    let prefix = format!("{label}: ");
    stdout(output)
        .lines()
        .find_map(|line| line.strip_prefix(&prefix).map(str::to_owned))
        .unwrap_or_else(|| panic!("no line {label:?} in:\n{}", stdout(output)))
}

#[track_caller]
fn assert_values(output: &Output, expected: &[(&str, &str)]) {
    for (label, expected) in expected {
        assert_eq!(value(output, label), *expected, "{label}");
    }
}

/// The lines of standard output that begin with `label: `.
fn entries(output: &Output, label: &str) -> Vec<String> {
    let prefix = format!("{label}: ");
    stdout(output)
        .lines()
        .filter_map(|line| line.strip_prefix(&prefix).map(str::to_owned))
        .collect()
}

/// The licence id `license create` says it `outcome`.
#[track_caller]
fn licence_id(output: &Output, outcome: &str) -> String {
    let error = stderr(output);
    error
        .lines()
        .find_map(|line| line.strip_prefix(&format!("{outcome}: ")))
        .unwrap_or_else(|| panic!("no {outcome:?} in:\n{error}"))
        .to_owned()
}

fn date(at: OffsetDateTime) -> String {
    Timestamp::from_datetime(at).unwrap().to_string()
}

fn later(from: &str, by: Duration) -> String {
    date(parse_rfc3339(from).unwrap() + by)
}

/// The dates of a loan that began a day ago and ends in 14 days, renewable up
/// to 40 days from now.
struct Dates {
    start: String,
    end: String,
    max_end: String,
}

impl Dates {
    fn now() -> Self {
        let now = OffsetDateTime::now_utc();
        Self {
            start: date(now - Duration::days(1)),
            end: date(now + Duration::days(14)),
            max_end: date(now + Duration::days(40)),
        }
    }
}

async fn migrated(engine: Engine) -> TestConfig {
    let config = TestConfig::new(engine).await;
    ok(config.run(&[&"db", &"migrate"]));
    config
}

fn add_epub(config: &TestConfig, reference: &str) -> String {
    let epub = config.dir.write("book.epub", EpubBuilder::epub3().build());
    let added = ok(config.run(&[&"publication", &"add", &epub, &"--reference", &reference]));
    value(&added, "id")
}

/// `license create` of `kind` with the User Key file `key`, and `more`.
fn create(
    config: &TestConfig,
    publication: &str,
    kind: &str,
    key: &Path,
    more: &[&dyn AsRef<OsStr>],
) -> Output {
    let mut args: Vec<&dyn AsRef<OsStr>> = vec![
        &"license",
        &"create",
        &"--publication",
        &publication,
        &"--kind",
        &kind,
        &"--user-key-file",
        &key,
        &"--text-hint",
        &HINT,
        &"--hint-url",
        &HINT_URL,
    ];
    args.extend_from_slice(more);
    config.run(&args)
}

fn create_loan(
    config: &TestConfig,
    publication: &str,
    reference: &str,
    dates: &Dates,
    out: &Path,
) -> Output {
    create(
        config,
        publication,
        "loan",
        &config.user_key,
        &[
            &"--user-id",
            &"user-1",
            &"--user-name",
            &"Throwaway Reader",
            &"--user-email",
            &"reader@example.org",
            &"--print",
            &"10",
            &"--copy",
            &"5000",
            &"--start",
            &dates.start,
            &"--end",
            &dates.end,
            &"--max-end",
            &dates.max_end,
            &"--renew-period-days",
            &"7",
            &"--reference",
            &reference,
            &"--out",
            &out,
        ],
    )
}

fn licence(config: &TestConfig, command: &str, id: &str) -> Output {
    config.run(&[&"license", &command, &id])
}

fn verify(config: &TestConfig, licence: &Path) {
    let root = config
        .dir
        .write("root.pem", &config.chain.root.certificate_pem);
    let verified = ok(run(&[
        &"verify",
        &licence,
        &"--root",
        &root,
        &"--user-key-file",
        &config.user_key,
    ]));
    assert_values(&verified, &[("key check", "valid")]);
}

async fn migrate_then_full_flow(engine: Engine) {
    let config = TestConfig::new(engine).await;
    let migrate = || ok(config.run(&[&"db", &"migrate"]));
    assert_values(&migrate(), &[("database", "at the current schema")]);
    migrate();

    let publication = publications(&config);
    let dates = Dates::now();

    let loan_file = config.dir.join("loan.lcpl");
    let created = ok(create_loan(
        &config,
        &publication,
        "order-1",
        &dates,
        &loan_file,
    ));
    let loan = licence_id(&created, "created");
    assert_eq!(stdout(&created), "");
    verify(&config, &loan_file);
    let loan_bytes = fs::read(&loan_file).unwrap();

    let again_file = config.dir.join("again.lcpl");
    let again = ok(create_loan(
        &config,
        &publication,
        "order-1",
        &dates,
        &again_file,
    ));
    assert_eq!(licence_id(&again, "existing"), loan);
    assert_eq!(fs::read(&again_file).unwrap(), loan_bytes);
    fails(
        &create_loan(&config, &publication, "order-9", &dates, &loan_file),
        1,
        "the --out file cannot be created",
    );
    assert_eq!(fs::read(&loan_file).unwrap(), loan_bytes);
    fails(
        &config.run(&[&"license", &"show", &"--reference", &"order-9"]),
        1,
        "the licence does not exist",
    );

    let shown = ok(licence(&config, "show", &loan));
    let fingerprint = hex::encode(Sha256::digest(&config.chain.provider.certificate_der));
    assert_values(
        &shown,
        &[
            ("id", &loan),
            ("publication", &publication),
            ("reference", "order-1"),
            ("kind", "loan"),
            ("status", "ready"),
            ("updated", "-"),
            ("rights.print", "10"),
            ("rights.copy", "5000"),
            ("rights.start", &dates.start),
            ("rights.end", &dates.end),
            ("renewal.max_end", &dates.max_end),
            ("renewal.period_days", "7"),
            ("user id", "user-1"),
            ("encrypted user fields", "email, name"),
            ("clear user fields", "-"),
            ("devices", "0"),
            ("certificate sha256", &fingerprint),
        ],
    );
    let by_reference = ok(config.run(&[&"license", &"show", &"--reference", &"order-1"]));
    assert_eq!(stdout(&by_reference), stdout(&shown));

    let list = |more: &[&str]| {
        let mut args: Vec<&dyn AsRef<OsStr>> = vec![&"license", &"list"];
        args.extend(more.iter().map(|arg| arg as &dyn AsRef<OsStr>));
        entries(&ok(config.run(&args)), "licence")
    };
    for filter in [
        ["--publication", publication.as_str()],
        ["--user", "user-1"],
        ["--status", "ready"],
    ] {
        let found = list(&filter);
        assert_eq!(found.len(), 1, "{filter:?}");
        assert!(found[0].starts_with(&format!("{loan} status=ready kind=loan")));
        assert!(found[0].ends_with(r#" user="user-1" reference="order-1""#));
    }
    assert!(list(&["--status", "revoked"]).is_empty());

    let document_file = config.dir.join("document.lcpl");
    ok(config.run(&[&"license", &"document", &loan, &"--out", &document_file]));
    assert_eq!(fs::read(&document_file).unwrap(), loan_bytes);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&document_file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    assert_eq!(ok(licence(&config, "document", &loan)).stdout, loan_bytes);

    interactions(&config, &publication, &dates, &loan).await;
    purchase_and_withdrawal(&config, &publication);
}

/// Adds an EPUB and a PDF, reads and lists them, and returns the EPUB's id.
fn publications(config: &TestConfig) -> String {
    let publication = add_epub(config, "book-1");
    let shown = ok(config.run(&[&"publication", &"show", &publication]));
    assert_values(
        &shown,
        &[
            ("id", &publication),
            ("reference", "book-1"),
            ("kind", "epub"),
            ("media type", "application/epub+zip"),
            ("withdrawn", "-"),
        ],
    );
    let by_reference = ok(config.run(&[&"publication", &"show", &"--reference", &"book-1"]));
    assert_eq!(stdout(&by_reference), stdout(&shown));

    let pdf = config.dir.write("paper.pdf", sample_pdf(2, None));
    let cover = config.dir.write("cover.png", png_1x1());
    let added = ok(config.run(&[
        &"publication",
        &"add",
        &pdf,
        &"--title",
        &"A throwaway paper",
        &"--cover",
        &cover,
        &"--cover-type",
        &"png",
    ]));
    assert_values(
        &added,
        &[
            ("kind", "pdf"),
            ("reference", "-"),
            ("title", "A throwaway paper"),
            ("pages", "2"),
        ],
    );

    let epub = config.dir.join("book.epub");
    let add = |file: &Path, more: &[&dyn AsRef<OsStr>]| {
        let mut args: Vec<&dyn AsRef<OsStr>> = vec![&"publication", &"add", &file];
        args.extend_from_slice(more);
        config.run(&args)
    };
    fails(
        &add(&epub, &[&"--cover", &cover, &"--cover-type", &"png"]),
        1,
        "cover is not valid",
    );
    fails(
        &add(&epub, &[&"--reference", &"book-1"]),
        1,
        "another publication has this reference",
    );
    let text = config.dir.write("notes.txt", "not a publication");
    fails(&add(&text, &[]), 1, "the publication was refused");
    let broken = config.dir.write("broken.epub", b"PK\x03\x04 broken");
    fails(&add(&broken, &[]), 1, "the publication was refused");
    fails(
        &add(&config.dir.join("absent.epub"), &[]),
        1,
        "file is not valid",
    );

    let first = ok(config.run(&[&"publication", &"list", &"--limit", &"1"]));
    let first_entries = entries(&first, "publication");
    assert_eq!(first_entries.len(), 1);
    let after = value(&first, "next after");
    assert!(first_entries[0].starts_with(&after));
    let rest = ok(config.run(&[&"publication", &"list", &"--after", &after]));
    assert_eq!(entries(&rest, "publication").len(), 1);
    assert!(entries(&rest, "next after").is_empty());
    fails(
        &config.run(&[&"publication", &"list", &"--limit", &"0"]),
        1,
        "limit is not valid",
    );
    fails(
        &config.run(&[&"publication", &"show", &UNKNOWN_ID]),
        1,
        "the publication does not exist",
    );
    publication
}

/// Registers, renews, returns, revokes and cancels.
async fn interactions(config: &TestConfig, publication: &str, dates: &Dates, loan: &str) {
    let status = |id: &str| {
        let output = ok(licence(config, "status", id));
        let document = stdout(&output).lines().next().unwrap().to_owned();
        let parsed = parse_status(document.as_bytes(), Limits::default()).unwrap();
        (parsed.status(), output)
    };
    let (ready, output) = status(loan);
    assert_eq!(ready, Status::Ready);
    assert!(entries(&output, "device").is_empty());

    config.register(loan, "Throwaway%20reader%E2%80%AE").await;
    let (active, output) = status(loan);
    assert_eq!(active, Status::Active);
    let devices = entries(&output, "device");
    assert_eq!(devices.len(), 1);
    assert!(
        devices[0]
            .starts_with(r#"id="device-1" name="Throwaway reader\u{202e}" first registered="#),
        "{}",
        devices[0]
    );
    assert!(!stdout(&output).contains('\u{202e}'));
    assert!(stdout(&output).contains(r"Throwaway reader\u202e"));

    let renew = |more: &[&dyn AsRef<OsStr>]| {
        let mut args: Vec<&dyn AsRef<OsStr>> = vec![&"license", &"renew", &loan];
        args.extend_from_slice(more);
        config.run(&args)
    };
    let extended = later(&dates.end, Duration::days(7));
    assert_values(&ok(renew(&[])), &[("rights.end", &extended)]);
    let asked = later(&extended, Duration::days(2));
    assert_values(&ok(renew(&[&"--end", &asked])), &[("rights.end", &asked)]);
    let beyond = later(&dates.max_end, Duration::days(10));
    assert_values(
        &ok(renew(&[&"--end", &beyond, &"--beyond-maximum"])),
        &[("rights.end", &beyond), ("renewal.max_end", &beyond)],
    );
    fails(&renew(&[]), 1, "the licence refuses the action");
    assert_values(
        &ok(licence(config, "return", loan)),
        &[("status", "returned"), ("devices", "1")],
    );
    fails(
        &licence(config, "return", loan),
        1,
        "the licence refuses the action",
    );

    let other = |reference: &str| {
        let out = config.dir.join(&format!("{reference}.lcpl"));
        let created = ok(create_loan(config, publication, reference, dates, &out));
        licence_id(&created, "created")
    };
    let revoked = other("order-2");
    config.register(&revoked, "Reader").await;
    assert_values(
        &ok(licence(config, "revoke", &revoked)),
        &[("status", "revoked")],
    );
    let cancelled = other("order-3");
    assert_values(
        &ok(licence(config, "cancel", &cancelled)),
        &[("status", "cancelled")],
    );
    fails(
        &licence(config, "cancel", &revoked),
        1,
        "does not allow this action",
    );

    let listed = ok(config.run(&[&"license", &"list", &"--status", &"revoked"]));
    assert_eq!(entries(&listed, "licence").len(), 1);
    let first = ok(config.run(&[&"license", &"list", &"--limit", &"2"]));
    assert_eq!(entries(&first, "licence").len(), 2);
    let after = value(&first, "next after");
    let rest = ok(config.run(&[&"license", &"list", &"--after", &after]));
    assert_eq!(entries(&rest, "licence").len(), 1);

    for command in ["show", "document", "status", "return", "revoke", "cancel"] {
        for id in [UNKNOWN_ID, "not-an-id"] {
            fails(
                &licence(config, command, id),
                1,
                "the licence does not exist",
            );
        }
    }
    let out = config.dir.join("unknown.lcpl");
    fails(
        &config.run(&[&"license", &"document", &UNKNOWN_ID, &"--out", &out]),
        1,
        "the licence does not exist",
    );
    assert!(!out.exists());
}

fn purchase_and_withdrawal(config: &TestConfig, publication: &str) {
    let created = ok(create(
        config,
        publication,
        "purchase",
        &config.user_key,
        &[
            &"--user-id",
            &"user-2",
            &"--user-name",
            &"Throwaway Buyer",
            &"--user-email",
            &"buyer@example.org",
            &"--clear",
            &"email",
        ],
    ));
    let purchase = licence_id(&created, "created");
    let file = config.dir.write("purchase.lcpl", &created.stdout);
    verify(config, &file);
    let shown = ok(licence(config, "show", &purchase));
    assert_values(
        &shown,
        &[
            ("kind", "purchase"),
            ("rights.end", "-"),
            ("encrypted user fields", "name"),
            ("clear user fields", "email"),
        ],
    );
    assert!(entries(&shown, "renewal.max_end").is_empty());

    let withdrawn = ok(config.run(&[&"publication", &"withdraw", &publication]));
    assert_ne!(value(&withdrawn, "withdrawn"), "-");
    let out = config.dir.join("late.lcpl");
    fails(
        &create(
            config,
            publication,
            "purchase",
            &config.user_key,
            &[&"--out", &out],
        ),
        1,
        "the publication is withdrawn",
    );
    assert!(!out.exists());
}

async fn user_key_file_rules(engine: Engine) {
    let config = migrated(engine).await;
    let publication = add_epub(&config, "book-1");
    let key = UserKey::from_passphrase(PASSPHRASE);
    let purchase = |key: &Path| create(&config, &publication, "purchase", key, &[]);

    #[cfg(unix)]
    {
        let open = write_secret(&config.dir, "open.key", hex::encode(key.expose_secret()));
        common::set_mode(&open, 0o644);
        fails(&purchase(&open), 1, "--user-key-file is unsafe");
    }
    let short = write_secret(
        &config.dir,
        "short.key",
        hex::encode(&key.expose_secret()[..31]),
    );
    fails(&purchase(&short), 1, "--user-key-file");
    fails(
        &purchase(&config.dir.join("absent.key")),
        1,
        "--user-key-file",
    );

    let base64 = write_secret(
        &config.dir,
        "base64.key",
        format!("{}\n", STANDARD.encode(key.expose_secret())),
    );
    let created = ok(purchase(&base64));
    let file = config.dir.write("base64.lcpl", &created.stdout);
    verify(&config, &file);
}

async fn refuses_unmigrated_database(engine: Engine) {
    let config = TestConfig::new(engine).await;
    let commands: [&[&str]; 6] = [
        &["publication", "list"],
        &["license", "show", UNKNOWN_ID],
        &["license", "list"],
        &["user", "erase", "user-1"],
        &["kek", "rotate"],
        &["purge"],
    ];
    let refused = |message: &str| {
        for command in commands {
            let args: Vec<&dyn AsRef<OsStr>> =
                command.iter().map(|arg| arg as &dyn AsRef<OsStr>).collect();
            fails(&config.run(&args), 1, message);
        }
    };
    refused("`lcp db migrate`");
    if engine == Engine::Sqlite {
        refused("cannot be opened; when it does not exist, `lcp db migrate` creates it: ");
        refused("(code 14)");
        let file = config.dir.join("lcp.sqlite");
        assert!(!file.exists());
        fs::write(&file, "").unwrap();
        refused("the database is not at the current schema: run `lcp db migrate`");
    }
}

async fn user_erase(engine: Engine) {
    let config = migrated(engine).await;
    let publication = add_epub(&config, "book-1");
    let dates = Dates::now();
    let out = config.dir.join("loan.lcpl");
    let loan = licence_id(
        &ok(create_loan(&config, &publication, "order-1", &dates, &out)),
        "created",
    );
    config.register(&loan, "Reader").await;
    ok(licence(&config, "return", &loan));
    let other = licence_id(
        &ok(create(
            &config,
            &publication,
            "purchase",
            &config.user_key,
            &[&"--user-id", &"user-2"],
        )),
        "created",
    );

    let erased = ok(config.run(&[&"user", &"erase", &"user-1"]));
    assert_values(
        &erased,
        &[("licences", "1"), ("devices", "1"), ("wal pending", "no")],
    );
    assert_ne!(value(&erased, "events"), "0");
    assert_values(
        &ok(licence(&config, "show", &loan)),
        &[
            ("user id", "-"),
            ("encrypted user fields", "-"),
            ("clear user fields", "-"),
            ("devices", "0"),
        ],
    );
    assert_values(
        &ok(licence(&config, "show", &other)),
        &[("user id", "user-2")],
    );
    assert_values(
        &ok(config.run(&[&"user", &"erase", &"nobody"])),
        &[("licences", "0"), ("devices", "0"), ("events", "0")],
    );
    fails(
        &config.run(&[&"user", &"erase", &""]),
        1,
        "user_id is not valid",
    );
}

async fn purge_and_rotate(engine: Engine) {
    let config = migrated(engine).await;
    let publication = add_epub(&config, "book-1");
    let out = config.dir.join("loan.lcpl");
    let loan = licence_id(
        &ok(create_loan(
            &config,
            &publication,
            "order-1",
            &Dates::now(),
            &out,
        )),
        "created",
    );
    let bytes = fs::read(&out).unwrap();

    assert_values(
        &ok(config.run(&[&"purge"])),
        &[
            ("licences", "0"),
            ("devices", "0"),
            ("events", "0"),
            ("wal pending", "no"),
        ],
    );
    let rotate = || ok(config.run(&[&"kek", &"rotate"]));
    let unchanged = rotate();
    assert_values(
        &unchanged,
        &[
            ("publications resealed", "0"),
            ("licence materials resealed", "0"),
            ("kek", "kek-1: publications 1, licence materials 1"),
        ],
    );
    assert!(entries(&unchanged, "removable kek").is_empty());

    config.configure("kek-2", &["kek-2", "kek-1"]);
    let rotated = rotate();
    assert_values(
        &rotated,
        &[
            ("publications resealed", "1"),
            ("licence materials resealed", "1"),
            ("kek", "kek-2: publications 1, licence materials 1"),
            ("removable kek", "kek-1"),
        ],
    );
    assert_eq!(entries(&rotated, "kek").len(), 1);

    config.configure("kek-2", &["kek-2"]);
    assert_eq!(ok(licence(&config, "document", &loan)).stdout, bytes);
}

/// The errors of files that hold, or nearly hold, a secret.
async fn outputs_hold_no_secret(engine: Engine) {
    let config = migrated(engine).await;
    let publication = add_epub(&config, "book-1");
    let digits = hex::encode(UserKey::from_passphrase(PASSPHRASE).expose_secret());

    for (name, contents) in [
        ("passphrase.key", PASSPHRASE.to_owned()),
        ("nearly.key", format!("{}g", &digits[..63])),
        ("twice.key", format!("{digits}{digits}")),
    ] {
        let key = write_secret(&config.dir, name, contents);
        fails(
            &create(&config, &publication, "purchase", &key, &[]),
            1,
            "--user-key-file",
        );
    }

    let kek = config.dir.join("kek-1.hex");
    let valid = fs::read_to_string(&kek).unwrap();
    fs::write(&kek, format!("{valid}zz")).unwrap();
    fails(&config.run(&[&"publication", &"list"]), 1, "keys.kek[0]");
    fs::write(&kek, &valid).unwrap();

    if engine == Engine::Postgres {
        let file = config.dir.join("database-url");
        let url = fs::read_to_string(&file).unwrap();
        fs::write(&file, url.replace(":postgres@", ":wrong-password@")).unwrap();
        let output = config.run(&[&"publication", &"list"]);
        fails(&output, 1, "the database cannot be opened");
        assert!(!stderr(&output).contains("wrong-password"));
        let output = config.run(&[&"db", &"migrate"]);
        fails(&output, 1, "the database cannot be migrated");
        assert!(!stderr(&output).contains("wrong-password"));
    }
}

/// Record 0010, step 2: a licence signed by a certificate that was not valid
/// when it was issued is said to be so, without its id.
async fn late_signature_is_warned(engine: Engine) {
    let config = migrated(engine).await;
    let publication = add_epub(&config, "book-1");
    let out = config.dir.join("loan.lcpl");
    let created = ok(create_loan(
        &config,
        &publication,
        "order-1",
        &Dates::now(),
        &out,
    ));
    let loan = licence_id(&created, "created");
    assert!(!stderr(&created).contains("warning"));

    std::thread::sleep(std::time::Duration::from_secs(2));
    let now = OffsetDateTime::now_utc();
    config.use_credential(&certs::chain_with(&ChainOptions {
        provider_not_before: now,
        provider_not_after: now + Duration::days(365),
    }));
    ok(licence(&config, "renew", &loan));

    let document = ok(licence(&config, "document", &loan));
    let warning = stderr(&document);
    assert!(
        warning.starts_with("lcp: warning: signed by a certificate"),
        "{warning}"
    );
    assert!(!warning.contains(&loan));
}

/// A failed call prints the store's failure as its cause, which holds neither
/// the licence id nor the user id of the request.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_call_prints_its_cause() {
    let config = migrated(Engine::Sqlite).await;
    let publication = add_epub(&config, "book-1");
    let purchase = licence_id(
        &ok(create(
            &config,
            &publication,
            "purchase",
            &config.user_key,
            &[&"--user-id", &"user-to-keep-private"],
        )),
        "created",
    );
    common::set_mode(&config.dir.join("lcp.sqlite"), 0o444);
    for args in [
        [&"license" as &dyn AsRef<OsStr>, &"revoke", &purchase],
        [&"user", &"erase", &"user-to-keep-private"],
    ] {
        let output = config.run(&args);
        let error = stderr(&output);
        assert_eq!(output.status.code(), Some(1), "{error}");
        assert!(
            error.starts_with("lcp: an internal failure of the database: the database failed: "),
            "{error}"
        );
        assert!(!error.contains(&purchase) && !error.contains("user-to-keep-private"));
    }
    common::set_mode(&config.dir.join("lcp.sqlite"), 0o644);
}

#[tokio::test(flavor = "multi_thread")]
async fn bad_arguments_are_usage_errors_before_the_database() {
    let config = TestConfig::new(Engine::Sqlite).await;
    let loan =
        |more: &[&dyn AsRef<OsStr>]| create(&config, UNKNOWN_ID, "loan", &config.user_key, more);
    let purchase = |more: &[&dyn AsRef<OsStr>]| {
        create(&config, UNKNOWN_ID, "purchase", &config.user_key, more)
    };
    let end = "2030-01-01T00:00:00Z";

    fails(&loan(&[]), 2, "--kind loan needs");
    fails(
        &loan(&[&"--end", &end, &"--max-end", &end]),
        2,
        "--kind loan needs",
    );
    for option in ["--end", "--max-end"] {
        fails(&purchase(&[&option, &end]), 2, "--kind purchase takes no");
    }
    fails(
        &purchase(&[&"--renew-period-days", &"7"]),
        2,
        "--kind purchase takes no",
    );
    for option in ["--start", "--end", "--max-end"] {
        fails(
            &purchase(&[&option, &"tomorrow"]),
            2,
            &format!("{option}: not an RFC 3339 date and time"),
        );
    }
    fails(
        &config.run(&[&"license", &"renew", &UNKNOWN_ID, &"--end", &"2030-01-01"]),
        2,
        "--end: not an RFC 3339 date and time",
    );
    assert_eq!(config.run(&[&"license", &"show"]).status.code(), Some(2));
    assert!(!config.dir.join("lcp.sqlite").exists());
}
