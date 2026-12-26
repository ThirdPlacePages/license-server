//! Bearer-token authentication of the admin API (record 0015, RFC 6750 §2.1).

use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::{HeaderMap, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use lcp_service::auth::AdminTokens;

use crate::admin::dto::{AdminProblem, ProblemKind};

/// Lets a request through only when its `Authorization` header is `Bearer`,
/// one space and one of `tokens`; anything else is the same `unauthorized`
/// problem, before the body is read. Nothing of the header is logged.
pub(crate) async fn require_token(
    State(tokens): State<Arc<AdminTokens>>,
    request: Request,
    next: Next,
) -> Response {
    if bearer_token(request.headers()).is_some_and(|token| tokens.verify(token)) {
        next.run(request).await
    } else {
        AdminProblem::new(ProblemKind::Unauthorized).into_response()
    }
}

/// The token of the only `Authorization` header, when it is `Bearer`
/// (in any case), one space and a token without spaces.
fn bearer_token(headers: &HeaderMap) -> Option<&str> {
    let mut values = headers.get_all(header::AUTHORIZATION).iter();
    let value = values.next()?;
    if values.next().is_some() {
        return None;
    }
    let (scheme, token) = value.to_str().ok()?.split_once(' ')?;
    if !scheme.eq_ignore_ascii_case("bearer") || token.is_empty() || token.contains(' ') {
        return None;
    }
    Some(token)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use axum::http::HeaderValue;

    use super::*;

    fn headers(values: &[&str]) -> HeaderMap {
        let mut headers = HeaderMap::new();
        for value in values {
            headers.append(header::AUTHORIZATION, HeaderValue::from_str(value).unwrap());
        }
        headers
    }

    #[test]
    fn only_one_bearer_header_with_one_space() {
        assert_eq!(bearer_token(&headers(&["Bearer abc"])), Some("abc"));
        assert_eq!(bearer_token(&headers(&["bEARER abc"])), Some("abc"));
        for refused in [
            &["Bearer  abc"][..],
            &["Bearer"],
            &["Bearer "],
            &["Bearerabc"],
            &["Basic abc"],
            &["Bearer abc def"],
            &["Bearer abc", "Bearer abc"],
            &[],
        ] {
            assert_eq!(bearer_token(&headers(refused)), None, "{refused:?}");
        }
    }
}
