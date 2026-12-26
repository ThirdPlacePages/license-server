//! `lcp` with the basic encryption profile, which is for testing only. A
//! provider with a profile of its own builds a binary that registers it and
//! calls [`lcp_cli::run`] (record 0009).

use std::io::{self, Write};
use std::process::ExitCode;

use lcp_crypto::profile::{BasicProfile, Profiles};

fn main() -> ExitCode {
    let mut profiles = Profiles::new();
    match profiles.register(Box::new(BasicProfile)) {
        Ok(()) => lcp_cli::run(profiles),
        Err(error) => {
            // Nothing is left to report a failure to write this on.
            let _ = writeln!(io::stderr(), "lcp: {error}");
            ExitCode::FAILURE
        }
    }
}
