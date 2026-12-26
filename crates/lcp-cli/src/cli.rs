//! The command tree of `lcp` (architecture proposal, CLI). A secret is only
//! ever the path of a file that holds it.

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};
use lcp_protocol::status::Status;
use lcp_publication::pdf::CoverType;

const DEFAULT_PAGE_LIMIT: u32 = 100;

/// Protect publications, verify licences and run an LCP server's data.
#[derive(Parser)]
#[command(name = "lcp")]
pub(crate) struct Cli {
    /// The configuration file; else the one LCP_CONFIG names.
    #[arg(long, global = true, value_name = "FILE")]
    pub(crate) config: Option<PathBuf>,
    #[command(subcommand)]
    pub(crate) command: Command,
}

#[derive(Subcommand)]
pub(crate) enum Command {
    /// Protect an EPUB or a PDF, without a database.
    Encrypt(Encrypt),
    /// Show what a publication, a licence or a Status Document holds.
    Inspect {
        /// The file to inspect.
        file: PathBuf,
    },
    /// Verify a licence.
    Verify(Verify),
    /// Check the configured keys.
    #[command(subcommand)]
    Key(KeyCommand),
    /// Make admin tokens.
    #[command(subcommand)]
    Token(TokenCommand),
    /// Manage the database.
    #[command(subcommand)]
    Db(DbCommand),
    /// Manage key-encryption keys.
    #[command(subcommand)]
    Kek(KekCommand),
    /// Add and manage publications.
    #[command(subcommand)]
    Publication(PublicationCommand),
    /// Create and manage licences.
    #[command(subcommand)]
    License(LicenseCommand),
    /// Manage the data of users.
    #[command(subcommand)]
    User(UserCommand),
    /// Delete the device data kept longer than the retention period.
    Purge,
}

#[derive(Args)]
pub(crate) struct Encrypt {
    /// The EPUB or PDF to protect.
    pub(crate) input: PathBuf,
    /// The protected publication to write, which must not exist.
    pub(crate) output: PathBuf,
    /// The new file the Content Key is written to, for its owner only.
    #[arg(long, value_name = "FILE")]
    pub(crate) key_out: PathBuf,
    /// The title of a PDF.
    #[arg(long, value_name = "T")]
    pub(crate) title: Option<String>,
    #[command(flatten)]
    pub(crate) cover: CoverArgs,
}

#[derive(Args)]
pub(crate) struct CoverArgs {
    /// The cover image of a PDF.
    #[arg(long, value_name = "FILE", requires = "cover_type")]
    pub(crate) cover: Option<PathBuf>,
    /// The format of the cover image.
    #[arg(long, value_name = "TYPE", value_enum, requires = "cover")]
    pub(crate) cover_type: Option<CoverKind>,
}

#[derive(Clone, Copy, ValueEnum)]
pub(crate) enum CoverKind {
    Jpeg,
    Png,
    Webp,
    Avif,
}

impl From<CoverKind> for CoverType {
    fn from(kind: CoverKind) -> Self {
        match kind {
            CoverKind::Jpeg => Self::Jpeg,
            CoverKind::Png => Self::Png,
            CoverKind::Webp => Self::Webp,
            CoverKind::Avif => Self::Avif,
        }
    }
}

#[derive(Args)]
pub(crate) struct Verify {
    /// The licence to verify.
    pub(crate) licence: PathBuf,
    /// A root certificate to trust, PEM or DER.
    #[arg(long, value_name = "FILE", required = true)]
    pub(crate) root: Vec<PathBuf>,
    /// An intermediate certificate, PEM or DER.
    #[arg(long, value_name = "FILE")]
    pub(crate) intermediate: Vec<PathBuf>,
    /// A certificate revocation list, PEM or DER.
    #[arg(long, value_name = "FILE")]
    pub(crate) crl: Vec<PathBuf>,
    /// The time to verify at; else now.
    #[arg(long, value_name = "RFC3339")]
    pub(crate) at: Option<String>,
    /// A file holding the User Key as hex or Base64, for its owner only.
    #[arg(long, value_name = "FILE")]
    pub(crate) user_key_file: Option<PathBuf>,
}

#[derive(Subcommand)]
pub(crate) enum KeyCommand {
    /// Load the configured keys and certificates, and show them.
    Check,
}

#[derive(Subcommand)]
pub(crate) enum TokenCommand {
    /// Print a new admin token once, and its SHA-256 for the settings.
    New,
}

#[derive(Subcommand)]
pub(crate) enum DbCommand {
    /// Create or update the database schema.
    Migrate,
}

#[derive(Subcommand)]
pub(crate) enum KekCommand {
    /// Seal again, under the current key, what a retired key sealed.
    Rotate,
}

#[derive(Subcommand)]
#[allow(
    dead_code,
    reason = "read by the handlers of the commands with a database"
)]
pub(crate) enum PublicationCommand {
    /// Protect and store a publication.
    Add {
        /// The EPUB or PDF to add.
        file: PathBuf,
        /// Your own reference of the publication.
        #[arg(long, value_name = "R")]
        reference: Option<String>,
        /// The title of a PDF.
        #[arg(long, value_name = "T")]
        title: Option<String>,
        #[command(flatten)]
        cover: CoverArgs,
    },
    /// Show a publication.
    Show(Selector),
    /// List publications.
    List(Paging),
    /// Withdraw a publication.
    Withdraw {
        /// The ID of the publication.
        id: String,
    },
}

#[derive(Args)]
#[group(required = true, multiple = false)]
#[allow(
    dead_code,
    reason = "read by the handlers of the commands with a database"
)]
pub(crate) struct Selector {
    /// The ID.
    pub(crate) id: Option<String>,
    /// Your own reference.
    #[arg(long, value_name = "R")]
    pub(crate) reference: Option<String>,
}

#[derive(Args)]
#[allow(
    dead_code,
    reason = "read by the handlers of the commands with a database"
)]
pub(crate) struct Paging {
    /// List what comes after this ID.
    #[arg(long, value_name = "ID")]
    pub(crate) after: Option<String>,
    /// The most entries to list.
    #[arg(long, value_name = "N", default_value_t = DEFAULT_PAGE_LIMIT)]
    pub(crate) limit: u32,
}

#[derive(Subcommand)]
#[allow(
    dead_code,
    reason = "read by the handlers of the commands with a database"
)]
pub(crate) enum LicenseCommand {
    /// Issue a licence.
    Create(Box<LicenseCreate>),
    /// Show a licence.
    Show(Selector),
    /// List licences.
    List(LicenseList),
    /// Write the License Document.
    Document {
        /// The ID of the licence.
        id: String,
        /// The new file to write it to; else standard output.
        #[arg(long, value_name = "FILE")]
        out: Option<PathBuf>,
    },
    /// Show the Status Document and the devices.
    Status {
        /// The ID of the licence.
        id: String,
    },
    /// Renew a loan.
    Renew {
        /// The ID of the licence.
        id: String,
        /// The new end.
        #[arg(long, value_name = "RFC3339")]
        end: Option<String>,
        /// Allow an end after the maximum of the loan.
        #[arg(long)]
        beyond_maximum: bool,
    },
    /// Return a loan.
    Return {
        /// The ID of the licence.
        id: String,
    },
    /// Revoke a licence.
    Revoke {
        /// The ID of the licence.
        id: String,
    },
    /// Cancel a licence that no device has registered.
    Cancel {
        /// The ID of the licence.
        id: String,
    },
}

#[derive(Args)]
#[allow(
    dead_code,
    reason = "read by the handlers of the commands with a database"
)]
pub(crate) struct LicenseCreate {
    /// The ID of the publication.
    #[arg(long, value_name = "ID")]
    pub(crate) publication: String,
    /// A permanent purchase or a loan.
    #[arg(long, value_enum)]
    pub(crate) kind: Kind,
    /// A file holding the User Key as hex or Base64, for its owner only.
    #[arg(long, value_name = "FILE")]
    pub(crate) user_key_file: PathBuf,
    /// The hint that helps the user remember the passphrase.
    #[arg(long, value_name = "T")]
    pub(crate) text_hint: String,
    /// The page that helps the user with the passphrase.
    #[arg(long, value_name = "URL")]
    pub(crate) hint_url: String,
    /// Your own ID of the user.
    #[arg(long, value_name = "ID")]
    pub(crate) user_id: Option<String>,
    /// The name of the user: personal data, visible in the process list.
    #[arg(long, value_name = "NAME")]
    pub(crate) user_name: Option<String>,
    /// The e-mail of the user: personal data, visible in the process list.
    #[arg(long, value_name = "EMAIL")]
    pub(crate) user_email: Option<String>,
    /// A user field to write in clear; else it is encrypted.
    #[arg(long, value_name = "FIELD", value_enum)]
    pub(crate) clear: Vec<ClearField>,
    /// The most pages that can be printed.
    #[arg(long, value_name = "N")]
    pub(crate) print: Option<u64>,
    /// The most characters that can be copied.
    #[arg(long, value_name = "N")]
    pub(crate) copy: Option<u64>,
    /// When the licence begins.
    #[arg(long, value_name = "RFC3339")]
    pub(crate) start: Option<String>,
    /// When a loan ends.
    #[arg(long, value_name = "RFC3339")]
    pub(crate) end: Option<String>,
    /// The latest end a renewal of a loan can give.
    #[arg(long, value_name = "RFC3339")]
    pub(crate) max_end: Option<String>,
    /// The days a renewal adds to a loan.
    #[arg(long, value_name = "N")]
    pub(crate) renew_period_days: Option<u32>,
    /// Your own reference of the licence, such as the order.
    #[arg(long, value_name = "R")]
    pub(crate) reference: Option<String>,
    /// The new file to write the licence to; else standard output.
    #[arg(long, value_name = "FILE")]
    pub(crate) out: Option<PathBuf>,
}

#[derive(Clone, Copy, ValueEnum)]
pub(crate) enum Kind {
    Purchase,
    Loan,
}

#[derive(Clone, Copy, ValueEnum)]
pub(crate) enum ClearField {
    Name,
    Email,
}

#[derive(Args)]
#[allow(
    dead_code,
    reason = "read by the handlers of the commands with a database"
)]
pub(crate) struct LicenseList {
    /// Only the licences of this user.
    #[arg(long, value_name = "ID")]
    pub(crate) user: Option<String>,
    /// Only the licences of this publication.
    #[arg(long, value_name = "ID")]
    pub(crate) publication: Option<String>,
    /// Only the licences with this status.
    #[arg(long, value_name = "STATUS", value_enum)]
    pub(crate) status: Option<StatusKind>,
    #[command(flatten)]
    pub(crate) page: Paging,
}

#[derive(Clone, Copy, ValueEnum)]
pub(crate) enum StatusKind {
    Ready,
    Active,
    Revoked,
    Returned,
    Cancelled,
    Expired,
}

impl From<StatusKind> for Status {
    fn from(kind: StatusKind) -> Self {
        match kind {
            StatusKind::Ready => Self::Ready,
            StatusKind::Active => Self::Active,
            StatusKind::Revoked => Self::Revoked,
            StatusKind::Returned => Self::Returned,
            StatusKind::Cancelled => Self::Cancelled,
            StatusKind::Expired => Self::Expired,
        }
    }
}

#[derive(Subcommand)]
#[allow(
    dead_code,
    reason = "read by the handlers of the commands with a database"
)]
pub(crate) enum UserCommand {
    /// Erase the personal data of a user.
    Erase {
        /// Your own ID of the user.
        user_id: String,
    },
}
