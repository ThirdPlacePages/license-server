//! The commands that use the database (architecture proposal, CLI): each reads
//! its arguments, makes one call of the service method the admin API calls and
//! prints what it returns.

use std::fs::{self, File, OpenOptions};
use std::io::{self, IsTerminal, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use lcp_crypto::profile::Profiles;
use lcp_license::issue::{UserField, UserRequest};
use lcp_license::record::{FieldState, LicenseKind, Rights};
use lcp_license::render::CredentialChoice;
use lcp_protocol::status::Status;
use lcp_protocol::timestamp::{Timestamp, parse_rfc3339};
use lcp_publication::protected::ProtectedPublication;
use lcp_service::config::{self, Config, OpenError};
use lcp_service::error::AdminError;
use lcp_service::licences::{IssueLicense, KindRequest, LicenseView, RenderedDocument};
use lcp_service::publications::{AddPublication, CoverInput, PublicationSource};
use lcp_service::service::{Service, StartError};
use lcp_store::admin::LicenseFilter;
use lcp_store::error::StoreError;
use lcp_store::publication::PublicationRecord;
use time::OffsetDateTime;

use crate::cli::{
    ClearField, Command, DbCommand, KekCommand, Kind, LicenseCommand, LicenseCreate,
    PublicationCommand, Selector, UserCommand,
};
use crate::{Failure, keys, offline, output};

/// SQLite's result code for a database file it cannot open.
const SQLITE_CANNOT_OPEN: &str = "14";
const OUT: &str = "the --out file";

macro_rules! not_a_date {
    ($option:literal) => {
        concat!(
            $option,
            ": not an RFC 3339 date and time, such as 2026-01-31T12:00:00Z"
        )
    };
}

#[derive(Debug, thiserror::Error)]
enum AdminFailure {
    #[error(transparent)]
    Cli(#[from] Failure),
    #[error(transparent)]
    Service(#[from] AdminError),
    #[error(transparent)]
    Open(OpenError),
    #[error("the database is not at the current schema: run `lcp db migrate`")]
    NotMigrated,
    #[error(
        "the SQLite database file cannot be opened; when it does not exist, `lcp db migrate` creates it"
    )]
    NoDatabaseFile(#[source] OpenError),
    #[error("the database cannot be migrated")]
    Migrate(#[source] StoreError),
}

impl From<OpenError> for AdminFailure {
    fn from(error: OpenError) -> Self {
        match &error {
            OpenError::Start(StartError::Store(StoreError::SchemaNotCurrent)) => Self::NotMigrated,
            OpenError::Start(StartError::Store(StoreError::Database {
                code: Some(code), ..
            })) if code == SQLITE_CANNOT_OPEN => Self::NoDatabaseFile(error),
            _ => Self::Open(error),
        }
    }
}

impl From<io::Error> for AdminFailure {
    fn from(source: io::Error) -> Self {
        Self::Cli(Failure::Output(source))
    }
}

/// What a service is opened from.
struct Session {
    config: Config,
    profiles: Profiles,
}

impl Session {
    /// Opens the service, makes `call` and closes the service, whatever the
    /// outcome.
    async fn with_service<T>(
        self,
        call: impl AsyncFnOnce(&Service) -> Result<T, AdminFailure>,
    ) -> Result<T, AdminFailure> {
        let service =
            config::open_service(&self.config, self.profiles, OffsetDateTime::now_utc()).await?;
        let result = call(&service).await;
        service.close().await;
        result
    }
}

pub(crate) async fn run(config: Option<PathBuf>, command: Command, profiles: Profiles) -> ExitCode {
    match execute(config, command, profiles).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(AdminFailure::Cli(failure)) => crate::fail(&failure),
        Err(failure) => {
            output::error(&failure);
            ExitCode::FAILURE
        }
    }
}

async fn execute(
    config: Option<PathBuf>,
    command: Command,
    profiles: Profiles,
) -> Result<(), AdminFailure> {
    let session = Session {
        config: keys::load_config(config)?,
        profiles,
    };
    match command {
        Command::Db(DbCommand::Migrate) => migrate(&session.config).await,
        Command::Kek(KekCommand::Rotate) => rotate_keys(session).await,
        Command::Publication(command) => publication(session, command).await,
        Command::License(command) => license(session, command).await,
        Command::User(UserCommand::Erase { user_id }) => {
            session
                .with_service(async |service| {
                    let report = service.erase_user(&user_id).await?;
                    print_removed(
                        report.licences,
                        report.devices,
                        report.events,
                        report.wal_pending,
                    )?;
                    Ok(())
                })
                .await
        }
        Command::Purge => {
            session
                .with_service(async |service| {
                    let report = service.purge().await?;
                    print_removed(
                        report.licences,
                        report.devices,
                        report.events,
                        report.wal_pending,
                    )?;
                    Ok(())
                })
                .await
        }
        Command::Encrypt(_)
        | Command::Inspect { .. }
        | Command::Verify(_)
        | Command::Key(_)
        | Command::Token(_) => {
            Err(Failure::Refused("this command does not use the database").into())
        }
    }
}

/// Changes the schema, and reads no key file.
async fn migrate(config: &Config) -> Result<(), AdminFailure> {
    lcp_store::schema::migrate(&config.database)
        .await
        .map_err(AdminFailure::Migrate)?;
    output::line("database", "at the current schema")?;
    Ok(())
}

async fn rotate_keys(session: Session) -> Result<(), AdminFailure> {
    let keys = session.config.keys.clone();
    session
        .with_service(async |service| {
            let report = service.rotate_keys().await?;
            output::line("publications resealed", report.publications)?;
            output::line("licence materials resealed", report.materials)?;
            for usage in &report.usage {
                output::line(
                    "kek",
                    format_args!(
                        "{}: publications {}, licence materials {}",
                        usage.key_id, usage.publications, usage.materials
                    ),
                )?;
            }
            for kek in keys.keks.iter().filter(|kek| {
                kek.id != keys.current_kek
                    && report
                        .usage
                        .iter()
                        .all(|usage| usage.key_id != kek.id.as_str())
            }) {
                output::line("removable kek", kek.id.as_str())?;
            }
            Ok(())
        })
        .await
}

async fn publication(session: Session, command: PublicationCommand) -> Result<(), AdminFailure> {
    match command {
        PublicationCommand::Add {
            file,
            reference,
            title,
            cover,
        } => {
            let cover = offline::read_cover(&cover)?
                .map(|(media_type, bytes)| CoverInput { media_type, bytes });
            let request = AddPublication {
                file_name: file
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned()),
                source: PublicationSource::Path(file),
                reference,
                title,
                cover,
            };
            session
                .with_service(async |service| {
                    let added = service.add_publication(request).await?;
                    print_publication(&added.record)?;
                    print_protection(&added.protected)?;
                    Ok(())
                })
                .await
        }
        PublicationCommand::Show(selector) => {
            let Selector { id, reference } = selector;
            session
                .with_service(async |service| {
                    let record = match (id, reference) {
                        (Some(id), _) => service.publication(&id).await?,
                        (None, Some(reference)) => {
                            service.publication_by_reference(&reference).await?
                        }
                        (None, None) => return Err(no_selector()),
                    };
                    print_publication(&record)?;
                    Ok(())
                })
                .await
        }
        PublicationCommand::List(page) => {
            session
                .with_service(async |service| {
                    let records = service.list_publications(page.after, page.limit).await?;
                    for record in &records {
                        print_publication_line(record)?;
                    }
                    let last = records.last().map(|record| record.id.as_str());
                    print_next_page(records.len(), page.limit, last)?;
                    Ok(())
                })
                .await
        }
        PublicationCommand::Withdraw { id } => {
            session
                .with_service(async |service| {
                    print_publication(&service.withdraw_publication(&id).await?)?;
                    Ok(())
                })
                .await
        }
    }
}

async fn license(session: Session, command: LicenseCommand) -> Result<(), AdminFailure> {
    match command {
        LicenseCommand::Create(args) => create_license(session, *args).await,
        LicenseCommand::Show(Selector { id, reference }) => match (id, reference) {
            (Some(id), _) => {
                show_license(session, async |service| service.license(&id).await).await
            }
            (None, Some(reference)) => {
                show_license(session, async |service| {
                    service.license_by_reference(&reference).await
                })
                .await
            }
            (None, None) => Err(no_selector()),
        },
        LicenseCommand::List(list) => {
            let filter = LicenseFilter {
                user_id: list.user,
                publication_id: list.publication,
                status: list.status.map(Status::from),
            };
            let page = list.page;
            session
                .with_service(async |service| {
                    let licences = service
                        .list_licenses(filter, page.after, page.limit)
                        .await?;
                    for licence in &licences {
                        let record = &licence.record;
                        output::line(
                            "licence",
                            format_args!(
                                "{} status={} kind={} publication={} issued={} end={} user={} reference={}",
                                record.id,
                                licence.status.as_str(),
                                kind_name(record.kind),
                                record.publication_id,
                                record.issued,
                                or_dash(record.rights.end),
                                quoted(record.user.id.as_deref()),
                                quoted(record.reference.as_deref()),
                            ),
                        )?;
                    }
                    let last = licences.last().map(|licence| licence.record.id.as_str());
                    print_next_page(licences.len(), page.limit, last)?;
                    Ok(())
                })
                .await
        }
        LicenseCommand::Document { id, out } => {
            with_document(session, out, async |service, out| {
                let document = service.license_document(&id).await?;
                warn_if_signed_late(&document)?;
                out.write(&document.bytes)?;
                Ok(())
            })
            .await
        }
        LicenseCommand::Status { id } => {
            session
                .with_service(async |service| {
                    let status = service.license_status(&id).await?;
                    writeln!(io::stdout(), "{}", terminal_json(&status.status.bytes))?;
                    for device in &status.devices {
                        output::line(
                            "device",
                            format_args!(
                                "id={} name={} first registered={}",
                                quoted(Some(device.id.as_str())),
                                quoted(Some(device.name.as_str())),
                                device.first_registered
                            ),
                        )?;
                    }
                    Ok(())
                })
                .await
        }
        LicenseCommand::Renew {
            id,
            end,
            beyond_maximum,
        } => {
            let end = timestamp(end.as_deref(), not_a_date!("--end"))?;
            show_license(session, async |service| {
                service.admin_renew(&id, end, beyond_maximum).await
            })
            .await
        }
        LicenseCommand::Return { id } => {
            show_license(session, async |service| service.admin_return(&id).await).await
        }
        LicenseCommand::Revoke { id } => {
            show_license(session, async |service| service.revoke(&id).await).await
        }
        LicenseCommand::Cancel { id } => {
            show_license(session, async |service| service.cancel(&id).await).await
        }
    }
}

/// Makes `call`, a lookup or a transition, and prints the licence it gives.
async fn show_license(
    session: Session,
    call: impl AsyncFnOnce(&Service) -> Result<LicenseView, AdminError>,
) -> Result<(), AdminFailure> {
    session
        .with_service(async |service| {
            print_license(&call(service).await?)?;
            Ok(())
        })
        .await
}

async fn create_license(session: Session, args: LicenseCreate) -> Result<(), AdminFailure> {
    let start = timestamp(args.start.as_deref(), not_a_date!("--start"))?;
    let end = timestamp(args.end.as_deref(), not_a_date!("--end"))?;
    let max_end = timestamp(args.max_end.as_deref(), not_a_date!("--max-end"))?;
    let kind = match args.kind {
        Kind::Purchase => {
            if end.is_some() || max_end.is_some() || args.renew_period_days.is_some() {
                return Err(Failure::Usage(
                    "--kind purchase takes no --end, --max-end or --renew-period-days",
                )
                .into());
            }
            KindRequest::Purchase
        }
        Kind::Loan => {
            let (Some(_), Some(max_end), Some(days)) = (end, max_end, args.renew_period_days)
            else {
                return Err(Failure::Usage(
                    "--kind loan needs --end, --max-end and --renew-period-days",
                )
                .into());
            };
            KindRequest::Loan {
                max_end,
                renew_period: time::Duration::days(days.into()),
            }
        }
    };
    let clear_name = args
        .clear
        .iter()
        .any(|field| matches!(field, ClearField::Name));
    let clear_email = args
        .clear
        .iter()
        .any(|field| matches!(field, ClearField::Email));
    let request = IssueLicense {
        publication_id: args.publication,
        kind,
        user_key: keys::read_user_key(&args.user_key_file)?,
        text_hint: args.text_hint,
        hint_url: args.hint_url,
        user: UserRequest {
            id: args.user_id,
            email: args.user_email.map(|value| UserField {
                value,
                clear: clear_email,
            }),
            name: args.user_name.map(|value| UserField {
                value,
                clear: clear_name,
            }),
        },
        rights: Rights {
            print: args.print,
            copy: args.copy,
            start,
            end,
        },
        reference: args.reference,
    };
    with_document(session, args.out, async |service, out| {
        let issued = service.issue_license(request).await?;
        let outcome = if issued.created {
            "created"
        } else {
            "existing"
        };
        writeln!(io::stderr(), "{outcome}: {}", issued.record.id).map_err(|source| {
            Failure::Write {
                what: "standard error",
                source,
            }
        })?;
        warn_if_signed_late(&issued.document)?;
        out.write(&issued.document.bytes)?;
        Ok(())
    })
    .await
}

/// Where a License Document is written: the new file of `--out`, else standard
/// output.
struct DocumentOut {
    file: Option<(File, PathBuf)>,
}

impl DocumentOut {
    fn create(path: Option<PathBuf>) -> Result<Self, Failure> {
        let file = path
            .map(|path| {
                let mut options = OpenOptions::new();
                options.write(true).create_new(true);
                #[cfg(unix)]
                {
                    use std::os::unix::fs::OpenOptionsExt;
                    options.mode(0o600);
                }
                options
                    .open(&path)
                    .map(|file| (file, path))
                    .map_err(|source| Failure::Create { what: OUT, source })
            })
            .transpose()?;
        Ok(Self { file })
    }

    /// The bytes as they were signed, but for what a terminal would act on.
    fn write(&mut self, document: &[u8]) -> Result<(), Failure> {
        if let Some((file, _)) = &mut self.file {
            return file
                .write_all(document)
                .map_err(|source| Failure::Write { what: OUT, source });
        }
        let mut stdout = io::stdout().lock();
        if stdout.is_terminal() {
            stdout.write_all(terminal_json(document).as_bytes())?;
        } else {
            stdout.write_all(document)?;
        }
        stdout.flush()?;
        Ok(())
    }

    fn discard(self) {
        if let Some((file, path)) = self.file {
            drop(file);
            if let Err(source) = fs::remove_file(path) {
                output::error(&Failure::Remove { what: OUT, source });
            }
        }
    }
}

/// Makes `call`, which writes a document. The `--out` file is created first, so
/// that no licence is issued that cannot be written, and removed when the
/// command fails.
async fn with_document(
    session: Session,
    out: Option<PathBuf>,
    call: impl AsyncFnOnce(&Service, &mut DocumentOut) -> Result<(), AdminFailure>,
) -> Result<(), AdminFailure> {
    let mut out = DocumentOut::create(out)?;
    let result = session
        .with_service(async |service| call(service, &mut out).await)
        .await;
    if result.is_err() {
        out.discard();
    }
    result
}

/// A JSON document with each character that [`output::text`] escapes written as
/// a JSON escape, so that a terminal acts on none and the document reads the
/// same. Compact JSON holds such a character only inside a string.
fn terminal_json(document: &[u8]) -> String {
    let mut safe = String::with_capacity(document.len());
    for character in String::from_utf8_lossy(document).chars() {
        let mut buffer = [0; 4];
        let one: &str = character.encode_utf8(&mut buffer);
        if output::text(one) == one {
            safe.push(character);
        } else {
            for unit in character.encode_utf16(&mut [0; 2]) {
                safe.push_str(&format!("\\u{unit:04x}"));
            }
        }
    }
    safe
}

/// Record 0010, step 2: the certificate was not valid when the licence was
/// issued, which the service leaves its caller to say, without the licence id.
fn warn_if_signed_late(document: &RenderedDocument) -> Result<(), Failure> {
    if document.credential != CredentialChoice::UpdatedOnly {
        return Ok(());
    }
    writeln!(
        io::stderr(),
        "lcp: warning: signed by a certificate that was not valid when the licence was issued \
         (record version {}, certificate sha256 {})",
        document.version,
        hex::encode(document.certificate_sha256)
    )
    .map_err(|source| Failure::Write {
        what: "standard error",
        source,
    })
}

fn no_selector() -> AdminFailure {
    Failure::Usage("give an ID or --reference").into()
}

fn timestamp(value: Option<&str>, refusal: &'static str) -> Result<Option<Timestamp>, Failure> {
    value
        .map(|value| {
            parse_rfc3339(value)
                .and_then(|at| Timestamp::from_datetime(at).ok())
                .ok_or(Failure::Usage(refusal))
        })
        .transpose()
}

fn or_dash(value: Option<impl ToString>) -> String {
    value.map_or_else(|| "-".to_owned(), |value| value.to_string())
}

/// Free text in a `key=value` line: in double quotes, with `"` and `\\`
/// escaped, so that a space or an `=` in it is not read as another pair.
fn quoted(value: Option<&str>) -> String {
    value.map_or_else(
        || "-".to_owned(),
        |value| {
            let mut quoted = String::with_capacity(value.len() + 2);
            quoted.push('"');
            for character in value.chars() {
                if matches!(character, '"' | '\\') {
                    quoted.push('\\');
                }
                quoted.push(character);
            }
            quoted.push('"');
            quoted
        },
    )
}

fn kind_name(kind: LicenseKind) -> &'static str {
    match kind {
        LicenseKind::Purchase => "purchase",
        LicenseKind::Loan(_) => "loan",
    }
}

fn print_publication(record: &PublicationRecord) -> io::Result<()> {
    output::line("id", &record.id)?;
    output::line("reference", or_dash(record.reference.as_deref()))?;
    output::line("kind", record.kind.as_str())?;
    output::line("title", or_dash(record.title.as_deref()))?;
    output::line("media type", &record.media_type)?;
    output::line("size", record.size)?;
    output::line("sha256", hex::encode(record.sha256))?;
    output::line("created", record.created_at)?;
    output::line("withdrawn", or_dash(record.withdrawn_at))
}

fn print_publication_line(record: &PublicationRecord) -> io::Result<()> {
    output::line(
        "publication",
        format_args!(
            "{} kind={} created={} withdrawn={} reference={} title={}",
            record.id,
            record.kind.as_str(),
            record.created_at,
            or_dash(record.withdrawn_at),
            quoted(record.reference.as_deref()),
            quoted(record.title.as_deref()),
        ),
    )
}

fn print_protection(publication: &ProtectedPublication) -> io::Result<()> {
    if let Some(pages) = publication.number_of_pages {
        output::line("pages", pages)?;
    }
    output::line("encrypted resources", publication.encrypted_resources)?;
    output::line("clear resources", publication.clear_resources)?;
    output::line(
        "unlisted clear resources",
        publication.unlisted_clear_resources,
    )
}

fn print_license(view: &LicenseView) -> io::Result<()> {
    let record = &view.state.record;
    output::line("id", &record.id)?;
    output::line("publication", &record.publication_id)?;
    output::line("reference", or_dash(record.reference.as_deref()))?;
    output::line("kind", kind_name(record.kind))?;
    output::line("status", view.status.as_str())?;
    output::line("issued", record.issued)?;
    output::line("updated", or_dash(record.updated))?;
    output::line("status updated", view.status_updated)?;
    output::line("rights.print", or_dash(record.rights.print))?;
    output::line("rights.copy", or_dash(record.rights.copy))?;
    output::line("rights.start", or_dash(record.rights.start))?;
    output::line("rights.end", or_dash(record.rights.end))?;
    if let LicenseKind::Loan(terms) = record.kind {
        output::line("renewal.max_end", terms.max_end)?;
        output::line("renewal.period_days", terms.renew_period.whole_days())?;
    }
    output::line("user id", or_dash(record.user.id.as_deref()))?;
    let fields = [("email", &record.user.email), ("name", &record.user.name)];
    let named = |encrypted: bool| {
        let names: Vec<&str> = fields
            .iter()
            .filter(|(_, state)| match state {
                Some(FieldState::Encrypted) => encrypted,
                Some(FieldState::Clear(_)) => !encrypted,
                None => false,
            })
            .map(|(field, _)| *field)
            .collect();
        (!names.is_empty()).then(|| names.join(", "))
    };
    output::line("encrypted user fields", or_dash(named(true)))?;
    output::line("clear user fields", or_dash(named(false)))?;
    output::line("devices", view.state.devices.len())?;
    output::line(
        "certificate sha256",
        or_dash(view.state.certificate_sha256.map(hex::encode)),
    )?;
    output::line("version", record.version)
}

/// Says where the next page starts, when this one is full.
fn print_next_page(count: usize, limit: u32, last: Option<&str>) -> io::Result<()> {
    match last {
        Some(id) if u32::try_from(count).is_ok_and(|count| count == limit) => {
            output::line("next after", id)
        }
        _ => Ok(()),
    }
}

fn print_removed(licences: u64, devices: u64, events: u64, wal_pending: bool) -> io::Result<()> {
    output::line("licences", licences)?;
    output::line("devices", devices)?;
    output::line("events", events)?;
    output::line("wal pending", if wal_pending { "yes" } else { "no" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_json_escapes_without_changing_the_document() {
        let document = "{\"name\":\"a\u{202e}b\u{9b}c\u{7f}é\u{2066}\\\"\"}";
        assert_eq!(
            terminal_json(document.as_bytes()),
            r#"{"name":"a\u202eb\u009bc\u007fé\u2066\""}"#
        );
    }
}
