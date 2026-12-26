//! The middleware of the routers: the request log, the panic and timeout
//! answers, the size limits and the per-address rate limit (record 0026).

use std::net::{IpAddr, Ipv6Addr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use axum::extract::{ConnectInfo, MatchedPath, Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, header};
use axum::middleware::Next;
use axum::response::Response;
use governor::clock::Clock;
use governor::{DefaultKeyedRateLimiter, Quota, RateLimiter};
use lcp_license::interaction::MAX_QUERY_BYTES;
use lcp_service::settings::RateLimit;
use tower_http::catch_panic::CatchPanicLayer;

use crate::problem::{about_blank, server};

/// The largest body a reader route reads (record 0014, OD-70).
pub(crate) const MAX_READER_BODY_BYTES: usize = 4096;

/// The route whose requests are never rate limited.
const HEALTH_ROUTE: &str = "/health";

/// The keys a limiter holds before it is pruned.
const PRUNE_THRESHOLD: usize = 100_000;

/// The least time between two prunes.
const PRUNE_INTERVAL: Duration = Duration::from_secs(60);

/// Every how many requests the size of the limiter is looked at between
/// prunes.
const SIZE_CHECK_EVERY: u64 = 1024;

const FORWARDED_FOR: &str = "x-forwarded-for";

/// Logs the method, the route template, the status and the duration of each
/// request; nothing of its path, query, headers or body. A method that is not
/// one of RFC 9110 or `PATCH` is logged as `other`.
pub(crate) async fn log_requests(request: Request, next: Next) -> Response {
    let method = method_name(request.method());
    let route = request
        .extensions()
        .get::<MatchedPath>()
        .map_or_else(|| "unmatched".to_owned(), |path| path.as_str().to_owned());
    let started = Instant::now();
    let response = next.run(request).await;
    let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    tracing::info!(
        method,
        route = route.as_str(),
        status = response.status().as_u16(),
        duration_ms,
        "request"
    );
    response
}

/// The methods logged by name.
static KNOWN_METHODS: [Method; 9] = [
    Method::GET,
    Method::HEAD,
    Method::POST,
    Method::PUT,
    Method::DELETE,
    Method::CONNECT,
    Method::OPTIONS,
    Method::TRACE,
    Method::PATCH,
];

fn method_name(method: &Method) -> &'static str {
    KNOWN_METHODS
        .iter()
        .find(|known| *known == method)
        .map_or("other", Method::as_str)
}

/// Answers a panic with the LSD `server` problem at 500; the panic's payload
/// is dropped unread.
pub(crate) fn catch_panic()
-> CatchPanicLayer<fn(Box<dyn std::any::Any + Send + 'static>) -> Response> {
    CatchPanicLayer::custom(answer_panic as fn(_) -> _)
}

fn answer_panic(_payload: Box<dyn std::any::Any + Send + 'static>) -> Response {
    server(500)
}

/// Answers a request not answered within `timeout` with the LSD `server`
/// problem at 503.
pub(crate) async fn request_timeout(
    State(timeout): State<Duration>,
    request: Request,
    next: Next,
) -> Response {
    tokio::time::timeout(timeout, next.run(request))
        .await
        .unwrap_or_else(|_| server(503))
}

/// Refuses a query string over 8 KiB with 414 and a declared body over 4 KiB
/// with 413, before any handler runs (record 0014, OD-70).
pub(crate) async fn reader_limits(request: Request, next: Next) -> Response {
    if request
        .uri()
        .query()
        .is_some_and(|query| query.len() > MAX_QUERY_BYTES)
    {
        return about_blank(414);
    }
    let declared_too_large = request
        .headers()
        .get_all(header::CONTENT_LENGTH)
        .iter()
        .any(|value| {
            value
                .to_str()
                .ok()
                .and_then(|text| text.trim().parse::<u64>().ok())
                .is_none_or(|length| length > MAX_READER_BODY_BYTES as u64)
        });
    if declared_too_large {
        return about_blank(413);
    }
    next.run(request).await
}

/// The state of [`rate_limit`]: one bucket per client key, in memory.
pub(crate) struct RateLimiterState {
    limiter: DefaultKeyedRateLimiter<IpAddr>,
    trusted_proxies: Vec<IpAddr>,
    started: Instant,
    next_prune_ms: AtomicU64,
    requests: AtomicU64,
    kept: AtomicUsize,
    pruning: AtomicBool,
}

impl RateLimiterState {
    pub(crate) fn new(rate: RateLimit, trusted_proxies: &[IpAddr]) -> Arc<Self> {
        let quota = Quota::per_minute(rate.per_minute).allow_burst(rate.burst);
        Arc::new(Self {
            limiter: RateLimiter::keyed(quota),
            trusted_proxies: trusted_proxies.iter().copied().map(unmap).collect(),
            started: Instant::now(),
            next_prune_ms: AtomicU64::new(0),
            requests: AtomicU64::new(0),
            kept: AtomicUsize::new(0),
            pruning: AtomicBool::new(false),
        })
    }

    /// Prunes the buckets that are full again: once `interval` has passed
    /// since the last look, when the limiter holds more than `threshold`
    /// keys; and, whatever the interval, when a look every
    /// [`SIZE_CHECK_EVERY`] requests finds more than twice the larger of
    /// `threshold` and the keys the last prune kept. The size is looked at
    /// only then. Of concurrent callers, one prunes. Whether it pruned.
    fn prune(&self, threshold: usize, interval: Duration) -> bool {
        let now = millis(self.started.elapsed());
        let next = self.next_prune_ms.load(Ordering::Acquire);
        let due = now >= next
            && self
                .next_prune_ms
                .compare_exchange(
                    next,
                    now.saturating_add(millis(interval)),
                    Ordering::AcqRel,
                    Ordering::Acquire,
                )
                .is_ok();
        let sampled = self
            .requests
            .fetch_add(1, Ordering::Relaxed)
            .is_multiple_of(SIZE_CHECK_EVERY);
        if !due && !sampled {
            return false;
        }
        let len = self.limiter.len();
        let floor = threshold.max(self.kept.load(Ordering::Acquire));
        let far_over = len > floor.saturating_mul(2);
        if !(far_over || due && len > threshold) {
            return false;
        }
        if self.pruning.swap(true, Ordering::AcqRel) {
            return false;
        }
        self.limiter.retain_recent();
        self.limiter.shrink_to_fit();
        self.kept.store(self.limiter.len(), Ordering::Release);
        self.pruning.store(false, Ordering::Release);
        true
    }
}

fn millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

/// Refuses a client over its rate with 429 and `Retry-After`. Requests to
/// `/health` are not counted.
pub(crate) async fn rate_limit(
    State(state): State<Arc<RateLimiterState>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    request: Request,
    next: Next,
) -> Response {
    let health = request
        .extensions()
        .get::<MatchedPath>()
        .is_some_and(|path| path.as_str() == HEALTH_ROUTE);
    if health {
        return next.run(request).await;
    }
    state.prune(PRUNE_THRESHOLD, PRUNE_INTERVAL);
    let key = rate_key(client_address(
        peer,
        request.headers(),
        &state.trusted_proxies,
    ));
    match state.limiter.check_key(&key) {
        Ok(()) => next.run(request).await,
        Err(not_until) => {
            let wait = not_until.wait_time_from(state.limiter.clock().now());
            let seconds = wait
                .as_secs()
                .saturating_add(u64::from(wait.subsec_nanos() > 0))
                .max(1);
            let mut response = about_blank(429);
            response
                .headers_mut()
                .insert(header::RETRY_AFTER, HeaderValue::from(seconds));
            response
        }
    }
}

/// The key a client is counted under: an IPv4 address as it is, an
/// IPv4-mapped IPv6 address as its IPv4 address, any other IPv6 address as
/// its /64.
pub(crate) fn rate_key(address: IpAddr) -> IpAddr {
    match unmap(address) {
        IpAddr::V4(v4) => IpAddr::V4(v4),
        IpAddr::V6(v6) => {
            let [a, b, c, d, ..] = v6.segments();
            IpAddr::V6(Ipv6Addr::new(a, b, c, d, 0, 0, 0, 0))
        }
    }
}

/// The client's address: the peer's, unless the peer is a trusted proxy;
/// then the right-most `X-Forwarded-For` address that is not a trusted proxy.
/// A value that is not an address stops the walk at the peer's address.
pub(crate) fn client_address(peer: SocketAddr, headers: &HeaderMap, trusted: &[IpAddr]) -> IpAddr {
    let peer = unmap(peer.ip());
    let is_trusted = |address: IpAddr| trusted.iter().any(|proxy| unmap(*proxy) == address);
    if !is_trusted(peer) {
        return peer;
    }
    let values: Vec<&str> = headers
        .get_all(FORWARDED_FOR)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .collect();
    for item in values.iter().rev().flat_map(|value| value.rsplit(',')) {
        match item.trim().parse::<IpAddr>() {
            Ok(address) => {
                let address = unmap(address);
                if !is_trusted(address) {
                    return address;
                }
            }
            Err(_) => return peer,
        }
    }
    peer
}

fn unmap(address: IpAddr) -> IpAddr {
    match address {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or(address, IpAddr::V4),
        IpAddr::V4(_) => address,
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )]

    use std::num::NonZeroU32;

    use axum::http::HeaderName;
    use proptest::prelude::*;

    use super::*;

    fn ip(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    fn peer(text: &str) -> SocketAddr {
        SocketAddr::new(ip(text), 40000)
    }

    fn forwarded(values: &[&str]) -> HeaderMap {
        let mut headers = HeaderMap::new();
        for value in values {
            headers.append(
                HeaderName::from_static(FORWARDED_FOR),
                HeaderValue::from_str(value).unwrap(),
            );
        }
        headers
    }

    #[test]
    fn untrusted_peer_ignores_the_header() {
        let headers = forwarded(&["198.51.100.7"]);
        assert_eq!(
            client_address(peer("192.0.2.1"), &headers, &[ip("10.0.0.1")]),
            ip("192.0.2.1")
        );
        assert_eq!(
            client_address(peer("192.0.2.1"), &headers, &[]),
            ip("192.0.2.1")
        );
    }

    #[test]
    fn right_most_untrusted_address() {
        let trusted = [ip("10.0.0.1"), ip("10.0.0.2")];
        let headers = forwarded(&["203.0.113.9, 198.51.100.7"]);
        assert_eq!(
            client_address(peer("10.0.0.1"), &headers, &trusted),
            ip("198.51.100.7")
        );
        let chain = forwarded(&["203.0.113.9", "198.51.100.7, 10.0.0.2"]);
        assert_eq!(
            client_address(peer("10.0.0.1"), &chain, &trusted),
            ip("198.51.100.7")
        );
        let only_proxies = forwarded(&["10.0.0.2"]);
        assert_eq!(
            client_address(peer("10.0.0.1"), &only_proxies, &trusted),
            ip("10.0.0.1")
        );
    }

    #[test]
    fn garbage_stops_the_walk() {
        let trusted = [ip("10.0.0.1")];
        for value in [
            "198.51.100.7, unknown",
            "198.51.100.7,,",
            "",
            "198.51.100.7:80",
        ] {
            assert_eq!(
                client_address(peer("10.0.0.1"), &forwarded(&[value]), &trusted),
                ip("10.0.0.1"),
                "{value}"
            );
        }
        let mut headers = HeaderMap::new();
        headers.insert(
            HeaderName::from_static(FORWARDED_FOR),
            HeaderValue::from_bytes(b"198.51.100.\xff").unwrap(),
        );
        assert_eq!(
            client_address(peer("10.0.0.1"), &headers, &trusted),
            ip("10.0.0.1")
        );
    }

    #[test]
    fn header_absent_gives_the_peer() {
        assert_eq!(
            client_address(peer("10.0.0.1"), &HeaderMap::new(), &[ip("10.0.0.1")]),
            ip("10.0.0.1")
        );
    }

    #[test]
    fn ipv4_mapped_addresses_are_unmapped() {
        let trusted = [ip("10.0.0.1")];
        assert_eq!(
            client_address(peer("::ffff:192.0.2.1"), &HeaderMap::new(), &[]),
            ip("192.0.2.1")
        );
        assert_eq!(
            client_address(
                peer("::ffff:10.0.0.1"),
                &forwarded(&["::ffff:198.51.100.7, ::ffff:10.0.0.1"]),
                &trusted
            ),
            ip("198.51.100.7")
        );
        assert_eq!(
            client_address(
                peer("10.0.0.1"),
                &forwarded(&["198.51.100.7"]),
                &[ip("::ffff:10.0.0.1")]
            ),
            ip("198.51.100.7")
        );
    }

    #[test]
    fn keys_group_ipv6_by_64() {
        assert_eq!(rate_key(ip("192.0.2.1")), ip("192.0.2.1"));
        assert_eq!(rate_key(ip("::ffff:192.0.2.1")), ip("192.0.2.1"));
        assert_eq!(rate_key(ip("2001:db8::1")), ip("2001:db8::"));
        assert_eq!(
            rate_key(ip("2001:db8::1")),
            rate_key(ip("2001:db8::ffff:ffff:ffff:ffff"))
        );
        assert_ne!(rate_key(ip("2001:db8::1")), rate_key(ip("2001:db8:0:1::1")));
    }

    fn limiter_with(keys: &[IpAddr]) -> Arc<RateLimiterState> {
        let rate = RateLimit {
            per_minute: NonZeroU32::new(60).unwrap(),
            burst: NonZeroU32::new(1).unwrap(),
        };
        let state = RateLimiterState::new(rate, &[]);
        for key in keys {
            let _ = state.limiter.check_key(key);
        }
        state
    }

    fn addresses(prefix: [u8; 3], count: u8) -> Vec<IpAddr> {
        (1..=count)
            .map(|last| IpAddr::from([prefix[0], prefix[1], prefix[2], last]))
            .collect()
    }

    #[test]
    fn prunes_at_most_once_per_interval() {
        let hour = Duration::from_secs(3600);
        let state = limiter_with(&addresses([192, 0, 2], 5));
        assert!(!state.prune(10, hour));
        assert!(!state.prune(2, hour));
        let state = limiter_with(&addresses([192, 0, 2], 5));
        assert!(state.prune(2, hour));
        for key in addresses([198, 51, 100], 3) {
            let _ = state.limiter.check_key(&key);
        }
        assert!(state.limiter.len() > 2);
        let pruned = (0..2 * SIZE_CHECK_EVERY)
            .filter(|_| state.prune(2, hour))
            .count();
        assert_eq!(pruned, 0);
    }

    #[test]
    fn prunes_far_over_the_threshold_whatever_the_interval() {
        let hour = Duration::from_secs(3600);
        let state = limiter_with(&addresses([192, 0, 2], 5));
        assert!(state.prune(2, hour));
        assert_eq!(state.kept.load(Ordering::Acquire), 5);
        for key in addresses([198, 51, 100], 6) {
            let _ = state.limiter.check_key(&key);
        }
        let pruned = (0..SIZE_CHECK_EVERY)
            .filter(|_| state.prune(2, hour))
            .count();
        assert_eq!(pruned, 1);
    }

    #[test]
    fn unknown_methods_are_other() {
        assert_eq!(method_name(&Method::GET), "GET");
        assert_eq!(method_name(&Method::PATCH), "PATCH");
        let custom = Method::from_bytes(b"SECRET-ID-1234").unwrap();
        assert_eq!(method_name(&custom), "other");
    }

    async fn answer(router: axum::Router) -> (u16, serde_json::Value) {
        use http_body_util::BodyExt as _;
        use tower::ServiceExt as _;

        let request = axum::http::Request::builder()
            .uri("/")
            .body(axum::body::Body::empty())
            .unwrap();
        let response = router.oneshot(request).await.unwrap();
        let status = response.status().as_u16();
        assert_eq!(
            response.headers()[header::CONTENT_TYPE],
            "application/problem+json"
        );
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        let body = response.into_body().collect().await.unwrap().to_bytes();
        (status, serde_json::from_slice(&body).unwrap())
    }

    const SERVER: &str = "http://readium.org/license-status-document/error/server";

    #[tokio::test]
    async fn a_slow_answer_is_503_server() {
        let router = axum::Router::new()
            .route(
                "/",
                axum::routing::get(|| async {
                    tokio::time::sleep(Duration::from_secs(30)).await;
                    "late"
                }),
            )
            .layer(axum::middleware::from_fn_with_state(
                Duration::from_millis(50),
                request_timeout,
            ));
        let started = Instant::now();
        let (status, body) = answer(router).await;
        assert!(started.elapsed() < Duration::from_secs(10));
        assert_eq!(status, 503);
        assert_eq!(body["type"], SERVER);
        assert_eq!(body["status"], 503);
    }

    #[tokio::test]
    async fn a_panic_is_500_server_without_its_message() {
        let router = axum::Router::new()
            .route(
                "/",
                axum::routing::get(|| async {
                    if Instant::now().elapsed() < Duration::from_secs(3600) {
                        panic!("secret-panic-message");
                    }
                    "unreachable"
                }),
            )
            .layer(catch_panic());
        let (status, body) = answer(router).await;
        assert_eq!(status, 500);
        assert_eq!(body["type"], SERVER);
        assert!(!body.to_string().contains("secret-panic-message"));
    }

    proptest! {
        #[test]
        fn no_header_bytes_panic(
            values in prop::collection::vec(prop::collection::vec(any::<u8>(), 0..64), 0..4),
            trusted_peer in any::<bool>(),
        ) {
            let mut headers = HeaderMap::new();
            for bytes in values {
                if let Ok(value) = HeaderValue::from_bytes(&bytes) {
                    headers.append(HeaderName::from_static(FORWARDED_FOR), value);
                }
            }
            let trusted = if trusted_peer { vec![ip("10.0.0.1")] } else { vec![] };
            let _ = rate_key(client_address(peer("10.0.0.1"), &headers, &trusted));
        }
    }
}
