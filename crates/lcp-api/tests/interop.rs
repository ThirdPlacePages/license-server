//! The material of `.agents/scripts/interop-server.sh`, which runs our server in a container and
//! has EDRLab's `lcpchecker` check the licences it issues: a throwaway chain, key-encryption key,
//! admin token and passphrase, a sample EPUB and the server's configuration with paths under
//! `/work`, written into the directory `LCP_INTEROP_DIR` names. That directory holds throwaway keys
//! and is the script's to remove.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use lcp_crypto::secret::UserKey;
use lcp_service::auth::new_token;
use lcp_test_support::certs;
use lcp_test_support::epub::EpubBuilder;

const PASSPHRASE: &str = "lcp-api interop throwaway passphrase";

fn work_directory() -> PathBuf {
    std::env::var_os("LCP_INTEROP_DIR")
        .expect("LCP_INTEROP_DIR names the work directory")
        .into()
}

fn write(path: &Path, bytes: &[u8]) {
    fs::write(path, bytes).unwrap();
}

/// Writes a new file that holds a secret, readable by its owner only.
fn write_secret(path: &Path, bytes: &[u8]) {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path).unwrap().write_all(bytes).unwrap();
}

fn config(token_sha256: &str) -> String {
    format!(
        "[service]\n\
         public_base_url = \"http://tpp-interop-srv-server:8080\"\n\
         provider = \"https://provider.example\"\n\
         allow_test_profile = true\n\n\
         [database]\n\
         url = \"sqlite:///work/db/lcp.sqlite\"\n\n\
         [storage]\n\
         directory = \"/work/storage\"\n\n\
         [keys]\n\
         current_kek = \"kek-1\"\n\n\
         [[keys.kek]]\n\
         id = \"kek-1\"\n\
         path = \"/work/keys/kek-1.hex\"\n\n\
         [[keys.signing]]\n\
         certificate = \"/work/chain/provider.pem\"\n\
         private_key = \"/work/chain/provider-key.pem\"\n\n\
         [server]\n\
         reader_address = \"0.0.0.0:8080\"\n\
         admin_address = \"0.0.0.0:8081\"\n\
         admin_token_sha256 = [\"{token_sha256}\"]\n\n\
         [log]\n\
         format = \"json\"\n"
    )
}

#[test]
#[ignore = "run by .agents/scripts/interop-server.sh"]
fn write_server_material() {
    let work = work_directory();
    for directory in ["chain", "keys", "input", "db", "storage", "ours"] {
        fs::create_dir_all(work.join(directory)).unwrap();
    }

    let chain = certs::chain();
    write(
        &work.join("chain/root.pem"),
        chain.root.certificate_pem.as_bytes(),
    );
    write(
        &work.join("chain/provider.pem"),
        chain.provider.certificate_pem.as_bytes(),
    );
    write_secret(
        &work.join("chain/provider-key.pem"),
        chain.provider.private_key_pkcs8_pem.as_bytes(),
    );

    let mut kek = [0_u8; 32];
    lcp_crypto::random::fill(&mut kek).unwrap();
    write_secret(&work.join("keys/kek-1.hex"), hex::encode(kek).as_bytes());

    let token = new_token().unwrap();
    write_secret(&work.join("token.txt"), token.token.as_bytes());

    write_secret(&work.join("passphrase.txt"), PASSPHRASE.as_bytes());
    write_secret(
        &work.join("user-key.hex"),
        hex::encode(UserKey::from_passphrase(PASSPHRASE).expose_secret()).as_bytes(),
    );

    write(
        &work.join("input/sample.epub"),
        &EpubBuilder::epub3().build(),
    );
    write(&work.join("lcp.toml"), config(&token.sha256_hex).as_bytes());
}
