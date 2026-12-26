//! A throwaway PostgreSQL 17 for one test, in a container of its own.
//!
//! It needs Docker. The container is removed when its [`TestPostgres`] drops,
//! also while a failing test unwinds. It keeps the image's default
//! credentials, which are harmless because its port is bound to loopback only.

use std::{
    fmt,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use testcontainers::{
    ContainerAsync, ImageExt, bollard::models::PortBinding, runners::AsyncRunner,
};
use testcontainers_modules::postgres::Postgres;

static STARTED: AtomicU64 = AtomicU64::new(0);

/// A running PostgreSQL 17 container, removed when dropped.
///
/// Drop it inside the Tokio runtime that started it, as the body of a
/// `#[tokio::test]` does.
pub struct TestPostgres {
    _container: ContainerAsync<Postgres>,
    name: String,
    url: String,
}

impl TestPostgres {
    /// The URL of the server's `postgres` database, credentials included.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// The name of the container.
    pub fn name(&self) -> &str {
        &self.name
    }
}

impl fmt::Debug for TestPostgres {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TestPostgres")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

/// Starts a new container and waits until PostgreSQL accepts connections.
///
/// # Panics
///
/// When the container cannot be started, as when Docker is not running.
pub async fn start() -> TestPostgres {
    let nanoseconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("a clock set after 1970")
        .as_nanos();
    let name = format!(
        "tpp-lcp-test-{}-{}-{nanoseconds}",
        std::process::id(),
        STARTED.fetch_add(1, Ordering::Relaxed),
    );
    let container = Postgres::default()
        .with_tag("17-alpine")
        .with_container_name(&name)
        .with_host_config_modifier(|config| {
            let loopback = PortBinding {
                host_ip: Some("127.0.0.1".to_owned()),
                host_port: Some(String::new()),
            };
            config.publish_all_ports = Some(false);
            config.port_bindings = Some(
                [("5432/tcp".to_owned(), Some(vec![loopback]))]
                    .into_iter()
                    .collect(),
            );
        })
        .start()
        .await
        .expect("a PostgreSQL container");
    let port = container
        .get_host_port_ipv4(5432)
        .await
        .expect("the host port of PostgreSQL");
    TestPostgres {
        _container: container,
        url: format!("postgres://postgres:postgres@127.0.0.1:{port}/postgres"),
        name,
    }
}
