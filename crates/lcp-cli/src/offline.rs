//! The commands that need no database: `encrypt`, `inspect` and `verify`.

use std::fs::{self, File, OpenOptions};
use std::io::{self, BufReader, BufWriter, Read, Seek, Write};
use std::path::{Path, PathBuf};

use lcp_crypto::hash::Sha256;
use lcp_crypto::pki::{CertificateCheck, RevocationStatus, certificate_validity};
use lcp_crypto::profile::Profiles;
use lcp_crypto::secret::ContentKey;
use lcp_license::verify::{
    DateCheck, DocumentCheck, KeyCheck, PathCheck, RevocationCheck, RightsCheck, SignatureCheck,
    VerificationReport, VerifyOptions, verify_license,
};
use lcp_protocol::canonical::CanonicalForm;
use lcp_protocol::json;
use lcp_protocol::license::{LicenseDocument, parse_license};
use lcp_protocol::link::Link;
use lcp_protocol::status::{StatusDocument, parse_status};
use lcp_protocol::timestamp::parse_rfc3339;
use lcp_protocol::violation::{ProtocolError, Violations};
use lcp_publication::epub::{self, EntryInspection, EntryState, EpubInspection, ZipMethod};
use lcp_publication::inspect::Inspection;
use lcp_publication::limits::Limits;
use lcp_publication::pdf::{self, Cover, PdfInspection, PdfOptions};
use lcp_publication::protected::{ProtectedPublication, PublicationFormat};
use lcp_service::publications::detect_format;
use time::OffsetDateTime;
use zeroize::Zeroizing;

use crate::cli::{CoverArgs, Encrypt, Verify};
use crate::keys::read_user_key;
use crate::output::date;
use crate::{Failure, output};

const INPUT: &str = "the input file";
const OUTPUT: &str = "the output file";
const KEY_OUT: &str = "the --key-out file";
/// The largest cover, certificate or revocation list read.
const MAX_SIDE_FILE_BYTES: u64 = 16 << 20;

/// Protects a publication into a new file, and writes its Content Key to
/// another one only its owner can use. Both are synced before the summary is
/// printed. When it fails, the summary included, neither file is left.
pub(crate) fn encrypt(args: &Encrypt) -> Result<(), Failure> {
    let mut input = File::open(&args.input).map_err(read(INPUT))?;
    let format = format_of(&mut input)?.ok_or(Failure::Refused(
        "the input file is neither an EPUB nor a PDF",
    ))?;
    if format == PublicationFormat::Epub && args.cover.cover.is_some() {
        return Err(Failure::Usage("--cover: an EPUB takes no cover"));
    }
    if format == PublicationFormat::Epub && args.title.is_some() {
        return Err(Failure::Usage(
            "--title: an EPUB takes its title from its package document",
        ));
    }
    let cover = read_cover(&args.cover)?;
    let key = ContentKey::generate()?;

    let output = create(&args.output, false).map_err(not_created(OUTPUT))?;
    let written = write_files(args, format, input, cover.as_ref(), &key, output)
        .inspect_err(|_| remove(&args.output, OUTPUT))?;
    print_written(&written).map_err(|error| {
        remove(&args.key_out, KEY_OUT);
        remove(&args.output, OUTPUT);
        Failure::from(error)
    })
}

struct Written {
    publication: ProtectedPublication,
    size: u64,
    sha256: [u8; 32],
}

/// Writes the publication and, once it is complete, its Content Key.
fn write_files(
    args: &Encrypt,
    format: PublicationFormat,
    input: File,
    cover: Option<&(pdf::CoverType, Vec<u8>)>,
    key: &ContentKey,
    output: File,
) -> Result<Written, Failure> {
    let key_file = create(&args.key_out, true).map_err(not_created(KEY_OUT))?;
    write_publication(args, format, input, cover, key, output)
        .and_then(|written| write_key(key_file, key).map(|()| written))
        .inspect_err(|_| remove(&args.key_out, KEY_OUT))
}

fn write_publication(
    args: &Encrypt,
    format: PublicationFormat,
    input: File,
    cover: Option<&(pdf::CoverType, Vec<u8>)>,
    key: &ContentKey,
    output: File,
) -> Result<Written, Failure> {
    let limits = Limits::default();
    let mut writer = BufWriter::new(output);
    let input = BufReader::new(input);
    let publication = match format {
        PublicationFormat::Epub => epub::protect(input, &mut writer, key, &limits)?,
        PublicationFormat::Pdf => {
            let file_name = args
                .input
                .file_name()
                .map(|name| name.to_string_lossy())
                .unwrap_or_default();
            let options = PdfOptions {
                title: args.title.as_deref(),
                file_name: &file_name,
                cover: cover.map(|(media_type, bytes)| Cover {
                    media_type: *media_type,
                    bytes,
                }),
            };
            pdf::protect(input, &mut writer, key, &options, &limits)?
        }
        _ => return Err(Failure::Refused("the input format is not supported")),
    };
    let mut output = writer.into_inner().map_err(|error| Failure::Write {
        what: OUTPUT,
        source: error.into_error(),
    })?;
    output.sync_all().map_err(|source| Failure::Write {
        what: OUTPUT,
        source,
    })?;
    output.rewind().map_err(read(OUTPUT))?;
    let mut hash = Sha256::new();
    let size = io::copy(&mut output, &mut hash).map_err(read(OUTPUT))?;
    Ok(Written {
        publication,
        size,
        sha256: hash.finalize(),
    })
}

/// A new file, never one that exists; for its owner only when `secret`.
fn create(path: &Path, secret: bool) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true).write(true).create_new(true);
    #[cfg(unix)]
    if secret {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    #[cfg(not(unix))]
    let _ = secret;
    options.open(path)
}

fn not_created(what: &'static str) -> impl FnOnce(io::Error) -> Failure {
    move |source| Failure::Create { what, source }
}

fn write_key(mut file: File, key: &ContentKey) -> Result<(), Failure> {
    let digits = Zeroizing::new(hex::encode(key.expose_secret()));
    file.write_all(digits.as_bytes())
        .and_then(|()| file.write_all(b"\n"))
        .and_then(|()| file.sync_all())
        .map_err(|source| Failure::Write {
            what: KEY_OUT,
            source,
        })
}

/// Removes a file this command made, and says when it could not.
fn remove(path: &Path, what: &'static str) {
    if let Err(source) = fs::remove_file(path) {
        output::error(&Failure::Remove { what, source });
    }
}

fn print_written(written: &Written) -> io::Result<()> {
    let publication = &written.publication;
    output::line("format", format_name(publication.format))?;
    if let Some(pages) = publication.number_of_pages {
        output::line("pages", pages)?;
    }
    output::line("encrypted resources", publication.encrypted_resources)?;
    output::line("clear resources", publication.clear_resources)?;
    output::line(
        "unlisted clear resources",
        publication.unlisted_clear_resources,
    )?;
    output::line("size", written.size)?;
    output::line("sha256", hex::encode(written.sha256))
}

fn format_name(format: PublicationFormat) -> &'static str {
    match format {
        PublicationFormat::Epub => "EPUB",
        PublicationFormat::Pdf => "LCP for PDF package",
        _ => "unknown",
    }
}

/// The format of the publication `file`, left at its start.
fn format_of(file: &mut File) -> Result<Option<PublicationFormat>, Failure> {
    let mut first = Vec::new();
    Read::by_ref(file)
        .take(8)
        .read_to_end(&mut first)
        .map_err(read(INPUT))?;
    file.rewind().map_err(read(INPUT))?;
    Ok(detect_format(&first))
}

/// The cover named by `--cover` and `--cover-type`, which come together.
pub(crate) fn read_cover(args: &CoverArgs) -> Result<Option<(pdf::CoverType, Vec<u8>)>, Failure> {
    let (Some(path), Some(kind)) = (&args.cover, args.cover_type) else {
        return Ok(None);
    };
    let bytes = read_side_file(path, "the --cover file")?;
    Ok(Some((kind.into(), bytes)))
}

/// A regular file of at most [`MAX_SIDE_FILE_BYTES`]: opening a FIFO would
/// block, and a device could be endless.
fn read_side_file(path: &Path, what: &'static str) -> Result<Vec<u8>, Failure> {
    if !fs::metadata(path).map_err(read(what))?.is_file() {
        return Err(Failure::NotAFile { what });
    }
    let file = File::open(path).map_err(read(what))?;
    if !file.metadata().map_err(read(what))?.is_file() {
        return Err(Failure::NotAFile { what });
    }
    let mut bytes = Vec::new();
    file.take(MAX_SIDE_FILE_BYTES.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(read(what))?;
    if u64::try_from(bytes.len()).map_or(true, |length| length > MAX_SIDE_FILE_BYTES) {
        return Err(Failure::TooLarge {
            what,
            limit: MAX_SIDE_FILE_BYTES,
        });
    }
    Ok(bytes)
}

fn read(what: &'static str) -> impl FnOnce(io::Error) -> Failure {
    move |source| Failure::Read { what, source }
}

/// The first bytes of `file`, at most one more than the largest document, so
/// that a larger one is refused as such.
fn read_document(file: &mut File, what: &'static str) -> Result<Vec<u8>, Failure> {
    let limit = u64::try_from(json::Limits::DEFAULT.max_bytes).unwrap_or(u64::MAX);
    let mut bytes = Vec::new();
    Read::by_ref(file)
        .take(limit.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(read(what))?;
    Ok(bytes)
}

/// Shows what a publication, a licence or a Status Document holds, without a
/// key: nothing is decrypted.
pub(crate) fn inspect(path: &Path) -> Result<(), Failure> {
    let mut file = File::open(path).map_err(read(INPUT))?;
    let head = read_document(&mut file, INPUT)?;
    if head.trim_ascii_start().first() == Some(&b'{') {
        return inspect_document(&head);
    }
    match detect_format(&head) {
        Some(PublicationFormat::Pdf) => {
            Err(Failure::Refused("a PDF file, not an LCP for PDF package"))
        }
        Some(PublicationFormat::Epub) => {
            file.rewind().map_err(read(INPUT))?;
            let inspection = lcp_publication::inspect::inspect(file, &Limits::default())?;
            match inspection {
                Inspection::Epub(epub) => print_epub(&epub)?,
                Inspection::Pdf(package) => print_package(&package)?,
                _ => return Err(Failure::Refused("the publication cannot be shown")),
            }
            Ok(())
        }
        _ => Err(Failure::Refused(
            "not a publication, a License Document or a Status Document",
        )),
    }
}

fn inspect_document(input: &[u8]) -> Result<(), Failure> {
    let limits = json::Limits::default();
    let value = json::parse(input, limits).map_err(ProtocolError::from)?;
    let has = |member| value.as_object().and_then(|o| o.get(member)).is_some();
    if has("encryption") {
        print_license(&parse_license(input, limits)?)?;
    } else if has("status") {
        print_status(&parse_status(input, limits)?)?;
    } else {
        return Err(Failure::Refused(
            "not a License Document or a Status Document",
        ));
    }
    Ok(())
}

fn or_dash(value: Option<impl ToString>) -> String {
    value.map_or_else(|| "-".to_owned(), |value| value.to_string())
}

fn print_license(document: &LicenseDocument) -> io::Result<()> {
    output::line("document", "License Document")?;
    output::line("id", document.id())?;
    output::line("provider", document.provider())?;
    output::line("issued", date(document.issued()))?;
    output::line("updated", or_dash(document.updated().map(date)))?;
    output::line("profile", document.encryption().profile())?;
    let rights = document.rights();
    output::line("rights.print", or_dash(rights.and_then(|r| r.print())))?;
    output::line("rights.copy", or_dash(rights.and_then(|r| r.copy())))?;
    output::line(
        "rights.start",
        or_dash(rights.and_then(|r| r.start()).map(date)),
    )?;
    output::line(
        "rights.end",
        or_dash(rights.and_then(|r| r.end()).map(date)),
    )?;
    let user = document.user();
    output::line("user id", or_dash(user.and_then(|u| u.id())))?;
    let encrypted = user
        .map(|u| u.encrypted().join(", "))
        .filter(|fields| !fields.is_empty());
    output::line("encrypted user fields", or_dash(encrypted))?;
    print_links(document.links())?;
    let signature = document.signature();
    output::line("signature algorithm", signature.algorithm())?;
    output::line(
        "certificate sha256",
        hex::encode(lcp_crypto::hash::sha256(signature.certificate())),
    )?;
    match certificate_validity(signature.certificate()) {
        Ok(validity) => {
            output::line("certificate not before", date(validity.not_before))?;
            output::line("certificate not after", date(validity.not_after))?;
        }
        Err(error) => output::line("certificate validity", error)?,
    }
    print_warnings(document.warnings())
}

fn print_links(links: &[Link]) -> io::Result<()> {
    for link in links {
        output::line(
            "link",
            format_args!(
                "rel={} type={} length={} hash={}",
                link.rel().join(","),
                or_dash(link.media_type()),
                or_dash(link.length()),
                or_dash(link.hash().map(hex::encode)),
            ),
        )?;
    }
    Ok(())
}

fn print_warnings(warnings: &Violations) -> io::Result<()> {
    for violation in warnings.iter() {
        output::line("warning", violation)?;
    }
    if warnings.omitted() > 0 {
        output::line("warnings omitted", warnings.omitted())?;
    }
    Ok(())
}

fn print_status(document: &StatusDocument) -> io::Result<()> {
    output::line("document", "Status Document")?;
    output::line("id", document.id())?;
    output::line("status", document.status().as_str())?;
    output::line("message", document.message())?;
    output::line("updated.license", date(document.updated().license()))?;
    output::line("updated.status", date(document.updated().status()))?;
    print_links(document.links())?;
    output::line(
        "potential_rights.end",
        or_dash(document.potential_rights_end().map(date)),
    )?;
    output::line("events", document.events().len())?;
    for event in document.events() {
        output::line(
            "event",
            event.event_type().map_or("unknown", |kind| kind.as_str()),
        )?;
    }
    print_warnings(document.warnings())
}

fn yes_no(value: bool) -> &'static str {
    if value { "yes" } else { "no" }
}

fn print_epub(inspection: &EpubInspection) -> io::Result<()> {
    output::line("format", format_name(PublicationFormat::Epub))?;
    output::line("title", or_dash(inspection.title.as_deref()))?;
    for rendition in &inspection.renditions {
        output::line("rendition", rendition)?;
    }
    output::line("licence inside", yes_no(inspection.has_license))?;
    output::line("lcp protected", yes_no(inspection.lcp_protected))?;
    output::line("remote resources", inspection.remote_resources)?;
    output::line(
        "invalid original lengths",
        inspection.invalid_original_lengths,
    )?;
    output::line(
        "unmatched encrypted data",
        inspection.unmatched_encrypted_data,
    )?;
    for entry in &inspection.entries {
        print_entry(entry)?;
    }
    Ok(())
}

fn print_entry(entry: &EntryInspection) -> io::Result<()> {
    let method = match entry.zip_method {
        ZipMethod::Stored => "stored",
        ZipMethod::Deflated => "deflated",
        _ => "unknown method",
    };
    let state = match &entry.state {
        EntryState::Clear => "clear".to_owned(),
        EntryState::Directory => "directory".to_owned(),
        EntryState::Obfuscated { algorithm } => format!("obfuscated, algorithm {algorithm}"),
        EntryState::Encrypted(resource) => format!(
            "encrypted {}, algorithm {}, compression {}, original length {}",
            if resource.lcp {
                "with LCP"
            } else {
                "not with LCP"
            },
            or_dash(resource.algorithm.as_deref()),
            or_dash(resource.compression_method.as_deref()),
            or_dash(resource.original_length),
        ),
        _ => "unknown".to_owned(),
    };
    output::line(
        "entry",
        format_args!(
            "{}: {method}, {} bytes, {} compressed, {state}",
            entry.path, entry.size, entry.compressed_size
        ),
    )
}

fn print_package(inspection: &PdfInspection) -> io::Result<()> {
    output::line("format", format_name(PublicationFormat::Pdf))?;
    output::line("title", or_dash(inspection.title.as_deref()))?;
    output::line("pages", or_dash(inspection.number_of_pages))?;
    output::line("cover", or_dash(inspection.cover.as_deref()))?;
    output::line("licence inside", yes_no(inspection.has_license))?;
    for document in &inspection.documents {
        output::line(
            "document",
            format_args!(
                "{}: type {}, size {}, scheme {}, algorithm {}, original length {}, entry {}, {}",
                document.href,
                or_dash(document.media_type.as_deref()),
                or_dash(document.size),
                or_dash(document.scheme.as_deref()),
                or_dash(document.algorithm.as_deref()),
                or_dash(document.original_length),
                or_dash(document.entry),
                if document.stored {
                    "stored"
                } else {
                    "not stored"
                },
            ),
        )?;
    }
    Ok(())
}

fn read_files(paths: &[PathBuf], what: &'static str) -> Result<Vec<Vec<u8>>, Failure> {
    paths
        .iter()
        .map(|path| read_side_file(path, what))
        .collect()
}

fn slices(files: &[Vec<u8>]) -> Vec<&[u8]> {
    files.iter().map(Vec::as_slice).collect()
}

/// Verifies a licence against the roots given, prints each check, and returns
/// whether the licence is valid.
pub(crate) fn verify(args: &Verify, profiles: &Profiles) -> Result<bool, Failure> {
    let at = match &args.at {
        Some(at) => parse_rfc3339(at).ok_or(Failure::Usage(
            "--at: not an RFC 3339 date and time, such as 2026-01-31T12:00:00Z",
        ))?,
        None => OffsetDateTime::now_utc(),
    };
    let mut file = File::open(&args.licence).map_err(read("the licence file"))?;
    let licence = read_document(&mut file, "the licence file")?;
    let roots = read_files(&args.root, "a --root file")?;
    let intermediates = read_files(&args.intermediate, "an --intermediate file")?;
    let crls = read_files(&args.crl, "a --crl file")?;
    let certificates =
        CertificateCheck::new(&slices(&roots), &slices(&intermediates), &slices(&crls))?;
    let user_key = args
        .user_key_file
        .as_deref()
        .map(read_user_key)
        .transpose()?;
    let report = verify_license(
        &licence,
        &VerifyOptions {
            at,
            certificates: Some(&certificates),
            user_key: user_key.as_ref(),
            profiles,
            limits: json::Limits::default(),
        },
    );
    print_report(&report)?;
    Ok(report.is_valid())
}

fn print_report(report: &VerificationReport) -> io::Result<()> {
    match &report.document {
        DocumentCheck::Read { warnings } => {
            output::line("document", "read")?;
            print_warnings(warnings)?;
        }
        DocumentCheck::Refused(error) => {
            output::line("document", format_args!("refused: {error}"))?;
            if let ProtocolError::Invalid(violations) = error {
                for violation in violations.iter() {
                    output::line("error", violation)?;
                }
            }
        }
        _ => output::line("document", "unknown result")?,
    }
    output::line("signature", signature_result(&report.signature))?;
    output::line("certificate path", path_result(&report.certificate_path))?;
    output::line(
        "certificate date at signing",
        date_result(&report.certificate_at_signing),
    )?;
    output::line(
        "certificate date at issue",
        date_result(&report.certificate_at_issue),
    )?;
    output::line("revocation", revocation_result(&report.revocation))?;
    output::line("rights", rights_result(&report.rights))?;
    output::line("key check", key_result(&report.key_check))?;
    writeln!(
        io::stdout(),
        "{}",
        if report.is_valid() {
            "valid"
        } else {
            "not valid"
        }
    )
}

fn signature_result(check: &SignatureCheck) -> String {
    match check {
        SignatureCheck::Valid(CanonicalForm::Specification) => {
            "valid, over the canonical form of the specification".to_owned()
        }
        SignatureCheck::Valid(CanonicalForm::ObservedServer) => {
            "valid, over the canonical form of the observed server".to_owned()
        }
        SignatureCheck::Invalid => "invalid".to_owned(),
        SignatureCheck::UnsupportedAlgorithm => "unsupported algorithm".to_owned(),
        SignatureCheck::CertificateUnusable(problem) => {
            format!("certificate unusable: {problem:?}")
        }
        SignatureCheck::NoCanonicalForm => "no canonical form".to_owned(),
        SignatureCheck::NotRun => "not run".to_owned(),
        _ => "unknown result".to_owned(),
    }
}

fn path_result(check: &PathCheck) -> String {
    match check {
        PathCheck::Valid => "valid".to_owned(),
        PathCheck::Invalid(error) => format!("invalid: {error}"),
        PathCheck::NotChecked => "not checked".to_owned(),
        PathCheck::NotRun => "not run".to_owned(),
        _ => "unknown result".to_owned(),
    }
}

fn date_result(check: &DateCheck) -> &'static str {
    match check {
        DateCheck::Valid => "valid",
        DateCheck::NotYetValid => "not yet valid",
        DateCheck::Expired => "expired",
        DateCheck::CertificateUnreadable => "unreadable certificate",
        DateCheck::InvertedValidity => "inverted validity",
        DateCheck::NotRun => "not run",
        _ => "unknown result",
    }
}

fn revocation_result(check: &RevocationCheck) -> &'static str {
    match check {
        RevocationCheck::Checked(status) => match status {
            RevocationStatus::NotRevoked => "not revoked",
            RevocationStatus::Revoked => "revoked",
            RevocationStatus::IssuerRevoked => "issuer revoked",
            RevocationStatus::NotCovered => "not covered by a list given",
            RevocationStatus::ListExpired => "list expired",
            RevocationStatus::ListUnusable => "list unusable",
            _ => "unknown result",
        },
        RevocationCheck::NotChecked => "not checked",
        RevocationCheck::NotRun => "not run",
        _ => "unknown result",
    }
}

fn rights_result(check: &RightsCheck) -> &'static str {
    match check {
        RightsCheck::Unconstrained => "unconstrained",
        RightsCheck::Within => "within",
        RightsCheck::NotStarted => "not started",
        RightsCheck::Ended => "ended",
        RightsCheck::NotRun => "not run",
        _ => "unknown result",
    }
}

fn key_result(check: &KeyCheck) -> &'static str {
    match check {
        KeyCheck::Valid => "valid",
        KeyCheck::Invalid => "invalid",
        KeyCheck::UnknownProfile => "unknown profile",
        KeyCheck::NotChecked => "not checked",
        KeyCheck::NotRun => "not run",
        _ => "unknown result",
    }
}
