//! Rebuilds the crate when a migration changes, so `sqlx::migrate!` embeds the edit.

fn main() {
    println!("cargo::rerun-if-changed=migrations");
}
