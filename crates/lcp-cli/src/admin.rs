//! The commands that use the database. None is built yet.

use std::path::PathBuf;
use std::process::ExitCode;

use lcp_crypto::profile::Profiles;

use crate::cli::Command;
use crate::{Failure, output};

pub(crate) async fn run(
    _config: Option<PathBuf>,
    _command: Command,
    _profiles: Profiles,
) -> ExitCode {
    output::error(&Failure::Refused("this command is not built yet"));
    ExitCode::FAILURE
}
