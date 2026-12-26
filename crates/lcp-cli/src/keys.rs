//! `lcp key check` and `lcp token new`, with the readers of the configuration
//! and of the User Key file that other commands use too.

use std::io::{self, Write};
use std::path::{Path, PathBuf};

use lcp_crypto::secret::UserKey;
use lcp_crypto::signing::SigningCredential;
use lcp_service::auth;
use lcp_service::config::{self, Config};
use time::OffsetDateTime;

use crate::{Failure, output};

const VARIABLE_PREFIX: &str = "LCP_";
const HEX_KEY_LENGTH: usize = 2 * UserKey::LEN;

/// The configuration named by `argument`, else by `LCP_CONFIG`, with the
/// `LCP_` variables over its values.
pub(crate) fn load_config(argument: Option<PathBuf>) -> Result<Config, Failure> {
    let env = environment()?;
    let path = config::config_path(argument, &env)?;
    Ok(config::load(&path, &env)?)
}

/// The `LCP_` variables. `std::env::vars` would panic on any variable that is
/// not Unicode.
fn environment() -> Result<Vec<(String, String)>, Failure> {
    std::env::vars_os()
        .filter(|(name, _)| name.to_string_lossy().starts_with(VARIABLE_PREFIX))
        .map(|(name, value)| {
            let name = name
                .into_string()
                .map_err(|name| Failure::Variable(name.to_string_lossy().into_owned()))?;
            let value = value
                .into_string()
                .map_err(|_| Failure::Variable(name.clone()))?;
            Ok((name, value))
        })
        .collect()
}

/// The User Key of `--user-key-file`: 64 hex digits, else Base64, of 32 bytes
/// (record 0012), in a file only its owner can use.
pub(crate) fn read_user_key(path: &Path) -> Result<UserKey, Failure> {
    let contents = config::read_secret_file(path, "--user-key-file")?;
    let refused = Failure::Refused(
        "--user-key-file: not a User Key of 64 hex digits or of 32 bytes in Base64",
    );
    let Ok(text) = std::str::from_utf8(contents.trim_ascii()) else {
        return Err(refused);
    };
    let key = if text.len() == HEX_KEY_LENGTH {
        UserKey::from_hex(text)
    } else {
        UserKey::from_base64(text)
    };
    key.map_err(|_| refused)
}

/// Loads the keys and credentials as the server does at its start, and shows
/// them. No database is opened.
pub(crate) fn check(argument: Option<PathBuf>) -> Result<(), Failure> {
    let config = load_config(argument)?;
    let sealing = config::load_sealing_keys(&config.keys)?;
    let now = OffsetDateTime::now_utc();
    let credentials = config::load_credentials(&config.keys, now)?;

    let current = sealing.current_id();
    output::line("current kek", current.as_str())?;
    for id in sealing.ids().filter(|id| *id != current) {
        output::line("retired kek", id.as_str())?;
    }
    for (state, credential) in credentials
        .active
        .iter()
        .map(|credential| ("active", credential))
        .chain(
            credentials
                .retired
                .iter()
                .map(|credential| ("retired", credential)),
        )
    {
        print_credential(state, credential, now)?;
    }
    for warning in &config.warnings {
        output::line("warning", warning)?;
    }
    Ok(())
}

fn print_credential(
    state: &str,
    credential: &SigningCredential,
    now: OffsetDateTime,
) -> io::Result<()> {
    output::line("credential", state)?;
    output::line("  sha256", hex::encode(credential.certificate_sha256()))?;
    output::line("  not before", output::date(credential.not_before()))?;
    output::line("  not after", output::date(credential.not_after()))?;
    if credential.not_after() < now {
        output::line("  days left", "expired")?;
    } else {
        output::line("  days left", (credential.not_after() - now).whole_days())?;
    }
    output::line("  key bits", credential.key_bits())
}

/// Prints a new admin token once, and the hash that goes into the settings
/// (record 0015).
pub(crate) fn new_token() -> Result<(), Failure> {
    let token = auth::new_token()?;
    let mut out = io::stdout().lock();
    writeln!(out, "token: {}", token.token.as_str())?;
    writeln!(out, "sha256: {}", token.sha256_hex)?;
    writeln!(
        out,
        "Put only the hash in server.admin_token_sha256. The token is not shown again."
    )?;
    Ok(())
}
