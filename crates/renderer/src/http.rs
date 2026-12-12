//! The HTTP side: serves the latest drawing of the dashboard.

use std::sync::Arc;

use axum::Router;
use axum::extract::State;
use axum::http::StatusCode;
use axum::http::header::CONTENT_TYPE;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use tokio::sync::watch;

use crate::render::Rendered;

/// Where handlers find the latest drawing: `None` until the first one.
pub type Latest = watch::Receiver<Option<Arc<Rendered>>>;

pub fn router(latest: Latest) -> Router {
    Router::new()
        .route("/dashboard.png", get(png))
        .route("/dashboard.svg", get(svg))
        .with_state(latest)
}

async fn png(State(latest): State<Latest>) -> Response {
    let Some(rendered) = latest.borrow().clone() else {
        return waiting();
    };
    ([(CONTENT_TYPE, "image/png")], rendered.png.clone()).into_response()
}

async fn svg(State(latest): State<Latest>) -> Response {
    let Some(rendered) = latest.borrow().clone() else {
        return waiting();
    };
    ([(CONTENT_TYPE, "image/svg+xml")], rendered.svg.clone()).into_response()
}

fn waiting() -> Response {
    (StatusCode::SERVICE_UNAVAILABLE, "Nothing drawn yet\n").into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::{Body, to_bytes};
    use axum::http::Request;
    use tower::ServiceExt;

    /// Sends `GET path` to a router serving `latest`, without a network.
    async fn fetch(latest: Option<Rendered>, path: &str) -> Response {
        let (_images, latest) = watch::channel(latest.map(Arc::new));
        let request = Request::get(path).body(Body::empty()).unwrap();
        router(latest).oneshot(request).await.unwrap()
    }

    fn drawing() -> Rendered {
        Rendered {
            svg: "<svg/>".into(),
            png: vec![0x89, b'P', b'N', b'G'],
        }
    }

    #[tokio::test]
    async fn waits_for_the_first_drawing() {
        for path in ["/dashboard.png", "/dashboard.svg"] {
            let response = fetch(None, path).await;
            assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE, "{path}");
        }
    }

    #[tokio::test]
    async fn serves_the_latest_drawing() {
        let cases = [
            ("/dashboard.png", "image/png", &b"\x89PNG"[..]),
            ("/dashboard.svg", "image/svg+xml", b"<svg/>"),
        ];
        for (path, content_type, body) in cases {
            let response = fetch(Some(drawing()), path).await;

            assert_eq!(response.status(), StatusCode::OK, "{path}");
            assert_eq!(response.headers()[CONTENT_TYPE], content_type);
            let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
            assert_eq!(&bytes[..], body);
        }
    }

    #[tokio::test]
    async fn other_paths_are_not_found() {
        let response = fetch(Some(drawing()), "/").await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }
}
