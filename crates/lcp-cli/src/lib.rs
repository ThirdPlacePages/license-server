//! The `lcp` command: protect publications, inspect and verify licences, check
//! the keys, and run an LCP server's data (architecture proposal, CLI).
//!
//! It parses the arguments, calls the libraries and formats what they return;
//! it holds no rule of its own. A secret is only ever read from a file. A
//! binary registers the encryption profiles it issues and calls [`run`]
//! (record 0009).
//!
//! `docs/crates/lcp-cli.md` lists every command.

#![cfg_attr(test, allow(clippy::string_slice, clippy::unreachable))]

mod admin;
mod cli;
mod keys;
mod offline;
mod output;

use std::io;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{CommandFactory, Parser};
use lcp_crypto::error::CryptoError;
use lcp_crypto::pki::PkiError;
use lcp_crypto::profile::Profiles;
use lcp_protocol::violation::ProtocolError;
use lcp_publication::error::PublicationError;
use lcp_service::config::ConfigError;

use crate::cli::{Cli, Command, KeyCommand, TokenCommand};

const USAGE_EXIT_CODE: u8 = 2;

/// Why a command failed. No message holds a secret.
#[derive(Debug, thiserror::Error)]
pub(crate) enum Failure {
    #[error("{0}")]
    Usage(&'static str),
    #[error("{0}")]
    Refused(&'static str),
    #[error("{what} cannot be read")]
    Read {
        what: &'static str,
        #[source]
        source: io::Error,
    },
    #[error("{what} cannot be written")]
    Write {
        what: &'static str,
        #[source]
        source: io::Error,
    },
    #[error("{what} cannot be created")]
    Create {
        what: &'static str,
        #[source]
        source: io::Error,
    },
    #[error("{what} is incomplete and cannot be removed: it is left behind")]
    Remove {
        what: &'static str,
        #[source]
        source: io::Error,
    },
    #[error("{what} is not a regular file")]
    NotAFile { what: &'static str },
    #[error("{what} is larger than {limit} bytes")]
    TooLarge { what: &'static str, limit: u64 },
    #[error("{0} is not valid Unicode")]
    Variable(String),
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error(transparent)]
    Crypto(#[from] CryptoError),
    #[error(transparent)]
    Pki(#[from] PkiError),
    #[error(transparent)]
    Protocol(#[from] ProtocolError),
    #[error(transparent)]
    Publication(#[from] PublicationError),
    #[error("cannot write to standard output")]
    Output(#[from] io::Error),
}

/// The command tree of `lcp`, so that it can be checked.
pub fn command() -> clap::Command {
    Cli::command()
}

/// Runs `lcp` with the arguments of the process, issuing `profiles`.
///
/// The exit code is 0 on success, 1 when the operation failed or a licence did
/// not verify, and 2 for a usage error. An error is one line on standard error.
pub fn run(profiles: Profiles) -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(error) => return refused_arguments(&error),
    };
    match cli.command {
        Command::Encrypt(args) => finish(offline::encrypt(&args)),
        Command::Inspect { file } => finish(offline::inspect(&file)),
        Command::Verify(args) => match offline::verify(&args, &profiles) {
            Ok(true) => ExitCode::SUCCESS,
            Ok(false) => ExitCode::FAILURE,
            Err(failure) => fail(&failure),
        },
        Command::Key(KeyCommand::Check) => finish(keys::check(cli.config)),
        Command::Token(TokenCommand::New) => finish(keys::new_token()),
        command => with_database(cli.config, command, profiles),
    }
}

fn refused_arguments(error: &clap::Error) -> ExitCode {
    if error.print().is_err() {
        return ExitCode::FAILURE;
    }
    ExitCode::from(u8::try_from(error.exit_code()).unwrap_or(USAGE_EXIT_CODE))
}

fn with_database(config: Option<PathBuf>, command: Command, profiles: Profiles) -> ExitCode {
    match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime.block_on(admin::run(config, command, profiles)),
        Err(source) => fail(&Failure::Create {
            what: "the runtime",
            source,
        }),
    }
}

fn finish(result: Result<(), Failure>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(failure) => fail(&failure),
    }
}

fn fail(failure: &Failure) -> ExitCode {
    output::error(failure);
    match failure {
        Failure::Usage(_) => ExitCode::from(USAGE_EXIT_CODE),
        _ => ExitCode::FAILURE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_removal_names_the_file_left_behind() {
        let failure = Failure::Remove {
            what: "the --key-out file",
            source: io::Error::other("denied"),
        };
        assert_eq!(
            failure.to_string(),
            "the --key-out file is incomplete and cannot be removed: it is left behind"
        );
    }
}
