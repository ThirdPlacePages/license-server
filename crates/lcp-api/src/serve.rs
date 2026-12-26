//! The server: its start, its two listeners, its logs and its shutdown.

use std::future::{Future, IntoFuture};
use std::io::{self, Write};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use axum::Router;
use axum::routing::get;
use clap::{Parser, Subcommand};
use lcp_crypto::profile::Profiles;
use lcp_service::config::{self, Config, ConfigError, ConfigWarning, OpenError};
use lcp_service::service::{Readiness, Service};
use lcp_service::settings::{ApiSettings, LogFormat, LogLevel, LogSettings};
use time::OffsetDateTime;
use tokio::net::TcpListener;
use tokio::sync::watch;
use tracing_subscriber::filter::{LevelFilter, Targets};
use tracing_subscriber::layer::SubscriberExt;

use crate::health::health;
use crate::middleware::{
    RateLimiterState, catch_panic, log_requests, rate_limit, reader_limits, request_timeout,
};
use crate::problem::{method_not_allowed, not_found};

const VARIABLE_PREFIX: &str = "LCP_";

/// The command line of `lcp-api`.
#[derive(Debug, Parser)]
#[command(name = "lcp-api", about = "The LCP and LSD server")]
struct Args {
    /// The configuration file; else the `LCP_CONFIG` variable.
    #[arg(long)]
    config: Option<PathBuf>,
    #[command(subcommand)]
    command: Option<Sub>,
}

#[derive(Debug, Subcommand)]
enum Sub {
    /// Prints the OpenAPI document of the admin API.
    Openapi,
}

/// Why the server did not start, or stopped. Every message names the
/// setting or the listener, and none holds a secret.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ServeError {
    /// A variable whose name starts with `LCP_` is not Unicode.
    #[error("{name}: the variable is not valid Unicode")]
    Variable {
        /// The name of the variable, its invalid bytes replaced.
        name: String,
    },
    /// The configuration was refused.
    #[error(transparent)]
    Config(#[from] ConfigError),
    /// The configuration has no `[server]` table.
    #[error("the configuration has no [server] table")]
    NoServerTable,
    /// The service did not open.
    #[error(transparent)]
    Open(#[from] OpenError),
    /// A listener could not be bound.
    #[error("{setting}: the address cannot be listened on")]
    Bind {
        /// The setting of the address.
        setting: &'static str,
        /// Why.
        #[source]
        source: io::Error,
    },
    /// A listener failed while serving.
    #[error("{setting}: the listener failed")]
    Serve {
        /// The setting of the address.
        setting: &'static str,
        /// Why.
        #[source]
        source: io::Error,
    },
    /// A global logger is already set.
    #[error("the logger cannot be set: another one is")]
    Logging,
    /// The termination signal cannot be watched, or the runtime not built.
    #[error("the runtime cannot be started")]
    Runtime(#[source] io::Error),
}

/// Runs `lcp-api` with `profiles` registered: reads the arguments and the
/// configuration, opens the service and serves both listeners until
/// `SIGINT` or `SIGTERM`.
///
/// Every failure to start ends the process with code 1 and one line on
/// standard error that names the setting.
pub fn run(profiles: Profiles) -> ExitCode {
    let args = match Args::try_parse() {
        Ok(args) => args,
        Err(error) => {
            // Nothing is left to report a failure to write this on.
            let _ = error.print();
            return if error.use_stderr() {
                ExitCode::from(2)
            } else {
                ExitCode::SUCCESS
            };
        }
    };
    if let Some(Sub::Openapi) = args.command {
        return match writeln!(io::stdout(), "{}", crate::openapi::json()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(_) => ExitCode::FAILURE,
        };
    }
    match start(args.config, profiles) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            report(&error);
            ExitCode::FAILURE
        }
    }
}

fn start(argument: Option<PathBuf>, profiles: Profiles) -> Result<(), ServeError> {
    let env = environment()?;
    let path = config::config_path(argument, &env)?;
    let config = config::load(&path, &env)?;
    if config.api.is_none() {
        return Err(ServeError::NoServerTable);
    }
    init_logging(&config.log)?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(ServeError::Runtime)?;
    runtime.block_on(serve_until_signal(&config, profiles))
}

async fn serve_until_signal(config: &Config, profiles: Profiles) -> Result<(), ServeError> {
    let stop = signal()?;
    let server = Server::bind(config, profiles).await?;
    let readiness = server.service.readiness(OffsetDateTime::now_utc()).await;
    log_start(config, &readiness);
    server.run(stop).await
}

#[cfg(unix)]
fn signal() -> Result<impl Future<Output = ()> + Send + 'static, ServeError> {
    use tokio::signal::unix::{SignalKind, signal};
    let mut terminate = signal(SignalKind::terminate()).map_err(ServeError::Runtime)?;
    Ok(async move {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = terminate.recv() => {}
        }
        tracing::info!("shutting down");
    })
}

#[cfg(not(unix))]
fn signal() -> Result<impl Future<Output = ()> + Send + 'static, ServeError> {
    Ok(async {
        match tokio::signal::ctrl_c().await {
            Ok(()) | Err(_) => tracing::info!("shutting down"),
        }
    })
}

/// The `LCP_` variables. `std::env::vars` would panic on any variable that is
/// not Unicode.
fn environment() -> Result<Vec<(String, String)>, ServeError> {
    std::env::vars_os()
        .filter(|(name, _)| name.to_string_lossy().starts_with(VARIABLE_PREFIX))
        .map(|(name, value)| {
            let name = name.into_string().map_err(|name| ServeError::Variable {
                name: name.to_string_lossy().into_owned(),
            })?;
            let value = value
                .into_string()
                .map_err(|_| ServeError::Variable { name: name.clone() })?;
            Ok((name, value))
        })
        .collect()
}

/// Writes `error` and its sources on one line to standard error, control
/// characters escaped.
fn report(error: &dyn std::error::Error) {
    let mut message = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        message.push_str(": ");
        message.push_str(&cause.to_string());
        source = cause.source();
    }
    let escaped: String = message
        .chars()
        .map(|c| {
            if c.is_control() {
                c.escape_unicode().to_string()
            } else {
                c.to_string()
            }
        })
        .collect();
    // Nothing is left to report a failure to write this on.
    let _ = writeln!(io::stderr(), "lcp-api: {escaped}");
}

/// The router of the reader listener: the routes of reading apps and
/// `/health`, rate limited (but for `/health`), size limited and timed out.
pub fn reader_router(service: Service, settings: &ApiSettings) -> Router {
    let limiter = RateLimiterState::new(settings.rate_limit, &settings.trusted_proxies);
    Router::new()
        .route("/health", get(health))
        .merge(crate::reader::routes(service))
        .fallback(not_found)
        .method_not_allowed_fallback(method_not_allowed)
        .layer(axum::middleware::from_fn_with_state(
            settings.request_timeout,
            request_timeout,
        ))
        .layer(axum::middleware::from_fn(reader_limits))
        .layer(axum::middleware::from_fn_with_state(limiter, rate_limit))
        .layer(catch_panic())
        .layer(axum::middleware::from_fn(log_requests))
}

/// The router of the admin listener.
pub fn admin_router(service: Service, settings: &ApiSettings) -> Router {
    crate::admin::router(service, settings)
}

/// The service and its two bound listeners, ready to serve.
pub struct Server {
    reader: TcpListener,
    admin: TcpListener,
    reader_address: SocketAddr,
    admin_address: SocketAddr,
    service: Service,
    reader_router: Router,
    admin_router: Router,
    grace: Duration,
}

impl Server {
    /// Opens the service of `config` with `profiles` and binds both
    /// listeners.
    ///
    /// # Errors
    ///
    /// [`ServeError::NoServerTable`], [`ServeError::Open`] or
    /// [`ServeError::Bind`].
    pub async fn bind(config: &Config, profiles: Profiles) -> Result<Server, ServeError> {
        let api = config.api.as_ref().ok_or(ServeError::NoServerTable)?;
        let service = config::open_service(config, profiles, OffsetDateTime::now_utc()).await?;
        let listeners = async {
            let reader = listen(api.reader_address, "server.reader_address").await?;
            let admin = listen(api.admin_address, "server.admin_address").await?;
            Ok::<_, ServeError>((reader, admin))
        };
        let ((reader, reader_address), (admin, admin_address)) = match listeners.await {
            Ok(listeners) => listeners,
            Err(error) => {
                service.close().await;
                return Err(error);
            }
        };
        Ok(Server {
            reader,
            admin,
            reader_address,
            admin_address,
            reader_router: reader_router(service.clone(), api),
            admin_router: admin_router(service.clone(), api),
            grace: api.request_timeout,
            service,
        })
    }

    /// The address the reader listener is bound to.
    pub fn reader_address(&self) -> SocketAddr {
        self.reader_address
    }

    /// The address the admin listener is bound to.
    pub fn admin_address(&self) -> SocketAddr {
        self.admin_address
    }

    /// The service the listeners serve.
    pub fn service(&self) -> &Service {
        &self.service
    }

    /// Serves both listeners until `shutdown` completes, then lets the
    /// requests in flight finish for at most the request timeout, stops
    /// waiting for the connections still open and closes the service.
    ///
    /// # Errors
    ///
    /// [`ServeError::Serve`] when a listener fails.
    pub async fn run(
        self,
        shutdown: impl Future<Output = ()> + Send + 'static,
    ) -> Result<(), ServeError> {
        let (stop, stopped) = watch::channel(false);
        let watcher = tokio::spawn(async move {
            shutdown.await;
            stop.send_replace(true);
        });
        let reader = axum::serve(
            self.reader,
            self.reader_router
                .into_make_service_with_connect_info::<SocketAddr>(),
        )
        .with_graceful_shutdown(wait(stopped.clone()))
        .into_future();
        let admin = axum::serve(
            self.admin,
            self.admin_router
                .into_make_service_with_connect_info::<SocketAddr>(),
        )
        .with_graceful_shutdown(wait(stopped.clone()))
        .into_future();
        let grace = self.grace;
        let deadline = async move {
            wait(stopped).await;
            tokio::time::sleep(grace).await;
        };
        let served = tokio::select! {
            served = async { tokio::join!(reader, admin) } => Some(served),
            () = deadline => None,
        };
        watcher.abort();
        self.service.close().await;
        let Some((reader, admin)) = served else {
            tracing::warn!("connections still open after the request timeout");
            return Ok(());
        };
        reader.map_err(|source| ServeError::Serve {
            setting: "server.reader_address",
            source,
        })?;
        admin.map_err(|source| ServeError::Serve {
            setting: "server.admin_address",
            source,
        })
    }
}

async fn listen(
    address: SocketAddr,
    setting: &'static str,
) -> Result<(TcpListener, SocketAddr), ServeError> {
    let bind = |source| ServeError::Bind { setting, source };
    let listener = TcpListener::bind(address).await.map_err(bind)?;
    let bound = listener.local_addr().map_err(bind)?;
    Ok((listener, bound))
}

/// Completes once `true` is sent, or once the sender is gone.
async fn wait(mut stopped: watch::Receiver<bool>) {
    match stopped.wait_for(|stop| *stop).await {
        Ok(_) | Err(_) => {}
    }
}

/// Sets the global logger of `settings`: lines on standard error, without
/// ANSI escapes, `lcp_api` at the configured level, the database driver not
/// at all (it can log the parameters of the database URL) and every other
/// target at `warn`.
///
/// # Errors
///
/// [`ServeError::Logging`] when a global logger is already set.
pub fn init_logging(settings: &LogSettings) -> Result<(), ServeError> {
    let targets = log_targets(settings.level);
    let builder = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_writer(io::stderr);
    let result = match settings.format {
        LogFormat::Json => {
            tracing::subscriber::set_global_default(builder.json().finish().with(targets))
        }
        LogFormat::Text => tracing::subscriber::set_global_default(builder.finish().with(targets)),
    };
    result.map_err(|_| ServeError::Logging)
}

/// The filter of [`init_logging`] for `level`.
pub fn log_targets(level: LogLevel) -> Targets {
    let level = match level {
        LogLevel::Error => LevelFilter::ERROR,
        LogLevel::Warn => LevelFilter::WARN,
        LogLevel::Debug => LevelFilter::DEBUG,
        _ => LevelFilter::INFO,
    };
    Targets::new()
        .with_default(LevelFilter::WARN)
        .with_target("sqlx", LevelFilter::OFF)
        .with_target("lcp_api", level)
}

/// Logs the facts of the start: both addresses, each warning of the
/// settings, the key-encryption key IDs, and each active credential's
/// fingerprint and days left. Never the database URL or a key.
pub fn log_start(config: &Config, readiness: &Readiness) {
    if let Some(api) = &config.api {
        tracing::info!(
            reader_address = %api.reader_address,
            admin_address = %api.admin_address,
            "listening"
        );
    }
    for warning in &config.warnings {
        tracing::warn!("{}", warning_text(*warning));
    }
    tracing::info!(
        kek_id = config.keys.current_kek.as_str(),
        "current key-encryption key"
    );
    for kek in config
        .keys
        .keks
        .iter()
        .filter(|kek| kek.id != config.keys.current_kek)
    {
        tracing::info!(kek_id = kek.id.as_str(), "retired key-encryption key");
    }
    for credential in &readiness.credentials {
        tracing::info!(
            certificate_sha256 = hex::encode(credential.certificate_sha256).as_str(),
            not_after = %crate::health::rfc3339(credential.not_after),
            days_left = credential.days_left,
            "signing credential"
        );
    }
}

fn warning_text(warning: ConfigWarning) -> &'static str {
    match warning {
        ConfigWarning::InsecureBaseUrl => {
            "service.public_base_url is an http URL: the Status Document should be served over https"
        }
        ConfigWarning::AdminNotLoopback => "server.admin_address is not a loopback address",
        _ => "a setting should be looked at",
    }
}
