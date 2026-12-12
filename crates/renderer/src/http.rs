//! The HTTP side: serves the latest drawing of the dashboard.

use std::sync::Arc;

use axum::Router;
use axum::extract::State;
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE, ETAG, IF_NONE_MATCH};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use tokio::sync::watch;

use crate::render::Rendered;

/// Where handlers find the latest drawing: `None` until the first one.
pub type Latest = watch::Receiver<Option<Arc<Rendered>>>;

#[derive(Clone)]
struct Served {
    latest: Latest,
    /// The `Cache-Control` header: how long a client can wait before asking
    /// again.
    cache_control: String,
}

pub fn router(latest: Latest, refresh_seconds: u64) -> Router {
    let served = Served {
        latest,
        cache_control: format!("max-age={refresh_seconds}"),
    };

    Router::new()
        .route("/dashboard.png", get(png))
        .route("/dashboard.svg", get(svg))
        .with_state(served)
}

async fn png(State(served): State<Served>, request: HeaderMap) -> Response {
    let Some(rendered) = served.latest.borrow().clone() else {
        return waiting();
    };
    respond(
        &served,
        &request,
        "image/png",
        &rendered.png_etag,
        &rendered.png,
    )
}

async fn svg(State(served): State<Served>, request: HeaderMap) -> Response {
    let Some(rendered) = served.latest.borrow().clone() else {
        return waiting();
    };
    let body = rendered.svg.as_bytes();
    respond(&served, &request, "image/svg+xml", &rendered.svg_etag, body)
}

fn respond(
    served: &Served,
    request: &HeaderMap,
    content_type: &'static str,
    etag: &str,
    body: &[u8],
) -> Response {
    let headers = [
        (ETAG, etag.to_string()),
        (CACHE_CONTROL, served.cache_control.clone()),
    ];
    if has_version(request, etag) {
        return (StatusCode::NOT_MODIFIED, headers).into_response();
    }
    (headers, [(CONTENT_TYPE, content_type)], body.to_vec()).into_response()
}

fn has_version(request: &HeaderMap, etag: &str) -> bool {
    request
        .get_all(IF_NONE_MATCH)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|list| list.split(','))
        .map(str::trim)
        .any(|tag| tag == "*" || tag.strip_prefix("W/").unwrap_or(tag) == etag)
}

fn waiting() -> Response {
    (StatusCode::SERVICE_UNAVAILABLE, "Nothing drawn yet\n").into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::{Body, to_bytes};
    use axum::http::{HeaderValue, Request};
    use tower::ServiceExt;

    /// Sends `GET path` to a router serving `latest`, without a network,
    /// with an `If-None-Match` header if one is given.
    async fn fetch(latest: Option<Rendered>, path: &str, if_none_match: Option<&str>) -> Response {
        let (_images, latest) = watch::channel(latest.map(Arc::new));
        let mut request = Request::get(path);
        if let Some(tags) = if_none_match {
            request = request.header(IF_NONE_MATCH, tags);
        }
        let request = request.body(Body::empty()).unwrap();
        router(latest, 300).oneshot(request).await.unwrap()
    }

    fn drawing() -> Rendered {
        Rendered::new("<svg/>".into(), vec![0x89, b'P', b'N', b'G'])
    }

    async fn body(response: Response) -> Vec<u8> {
        to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec()
    }

    #[tokio::test]
    async fn waits_for_the_first_drawing() {
        for path in ["/dashboard.png", "/dashboard.svg"] {
            let response = fetch(None, path, None).await;
            assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE, "{path}");
        }
    }

    #[tokio::test]
    async fn serves_the_latest_drawing() {
        let drawn = drawing();
        let cases = [
            (
                "/dashboard.png",
                "image/png",
                &b"\x89PNG"[..],
                &drawn.png_etag,
            ),
            (
                "/dashboard.svg",
                "image/svg+xml",
                b"<svg/>",
                &drawn.svg_etag,
            ),
        ];
        for (path, content_type, expected, etag) in cases {
            let response = fetch(Some(drawing()), path, None).await;

            assert_eq!(response.status(), StatusCode::OK, "{path}");
            let headers = response.headers();
            assert_eq!(headers[CONTENT_TYPE], content_type);
            assert_eq!(headers[ETAG], etag.as_str());
            assert_eq!(headers[CACHE_CONTROL], "max-age=300");
            assert_eq!(body(response).await, expected);
        }
    }

    #[tokio::test]
    async fn says_not_modified_when_the_client_has_this_version() {
        let etag = drawing().png_etag;

        let response = fetch(Some(drawing()), "/dashboard.png", Some(&etag)).await;

        assert_eq!(response.status(), StatusCode::NOT_MODIFIED);
        assert_eq!(response.headers()[ETAG], etag.as_str());
        assert_eq!(response.headers()[CACHE_CONTROL], "max-age=300");
        assert!(body(response).await.is_empty());
    }

    #[tokio::test]
    async fn sends_a_new_version_in_full() {
        let response = fetch(
            Some(drawing()),
            "/dashboard.png",
            Some(r#""0123456789abcdef""#),
        )
        .await;

        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(body(response).await, b"\x89PNG");
    }

    #[test]
    fn reads_if_none_match() {
        let etag = r#""3f1c0a9be2d47c55""#;
        let cases = [
            (r#""3f1c0a9be2d47c55""#, true),
            (r#"W/"3f1c0a9be2d47c55""#, true),
            (r#""aaaa", "3f1c0a9be2d47c55""#, true),
            ("*", true),
            (r#""aaaa""#, false),
            ("3f1c0a9be2d47c55", false),
        ];
        for (header, expected) in cases {
            let mut request = HeaderMap::new();
            request.insert(IF_NONE_MATCH, HeaderValue::from_static(header));
            assert_eq!(has_version(&request, etag), expected, "{header}");
        }
        assert!(!has_version(&HeaderMap::new(), etag));
    }

    #[tokio::test]
    async fn other_paths_are_not_found() {
        let response = fetch(Some(drawing()), "/", None).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }
}
