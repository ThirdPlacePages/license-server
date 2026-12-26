//! The command tree of `lcp`: no argument takes a secret (AC6), and it holds
//! the commands of the architecture proposal.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::unreachable
)]

use std::any::TypeId;
use std::path::PathBuf;

use clap::error::ErrorKind;

const SECRET_WORDS: [&str; 6] = ["key", "passphrase", "password", "token", "secret", "kek"];

const COMMANDS: [&str; 22] = [
    "encrypt",
    "inspect",
    "verify",
    "key check",
    "token new",
    "db migrate",
    "kek rotate",
    "publication add",
    "publication show",
    "publication list",
    "publication withdraw",
    "license create",
    "license show",
    "license list",
    "license document",
    "license status",
    "license renew",
    "license return",
    "license revoke",
    "license cancel",
    "user erase",
    "purge",
];

/// Every command of the tree, the root included, with its words.
fn commands(command: &clap::Command, words: &str, found: &mut Vec<(String, clap::Command)>) {
    found.push((words.to_owned(), command.clone()));
    for sub in command.get_subcommands() {
        let words = format!("{words} {}", sub.get_name());
        commands(sub, words.trim_start(), found);
    }
}

fn tree() -> Vec<(String, clap::Command)> {
    let mut found = Vec::new();
    commands(&lcp_cli::command(), "", &mut found);
    found
}

#[test]
fn no_argument_takes_a_secret() {
    let mut secret_files = 0;
    for (words, command) in tree() {
        for argument in command.get_arguments() {
            let id = argument.get_id().as_str();
            let long = argument.get_long().unwrap_or(id);
            let names_a_secret = SECRET_WORDS
                .iter()
                .any(|word| id.contains(word) || long.contains(word));
            if names_a_secret {
                assert!(
                    long.ends_with("-file") || long == "key-out",
                    "{words}: --{long} may take a secret"
                );
                assert_eq!(
                    argument.get_value_parser().type_id(),
                    TypeId::of::<PathBuf>(),
                    "{words}: --{long} is not a path"
                );
                secret_files += 1;
            }
        }
        if words == "token new" {
            assert_eq!(command.get_arguments().count(), 0);
        }
    }
    // `encrypt --key-out`, and `--user-key-file` of `verify` and `license create`.
    assert_eq!(secret_files, 3);
}

#[test]
fn help_lists_every_command() {
    lcp_cli::command().debug_assert();

    let leaves: Vec<String> = tree()
        .into_iter()
        .filter(|(_, command)| !command.has_subcommands())
        .map(|(words, _)| words)
        .collect();
    assert_eq!(leaves, COMMANDS);

    for words in COMMANDS {
        let args = ["lcp"]
            .into_iter()
            .chain(words.split(' '))
            .chain(["--help"]);
        let error = lcp_cli::command().try_get_matches_from(args).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::DisplayHelp, "{words}");
    }
}
