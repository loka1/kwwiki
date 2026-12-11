//! The web surface: one Arabic home page, plus a debug-only reload probe.

use askama::Template;
use askama_web::WebTemplate;
use axum::routing::get;
use axum::Router;

#[derive(Template, WebTemplate)]
#[template(path = "home.html")]
pub struct HomeTemplate {
    pub css: &'static str,
    pub live_reload: bool,
}

pub fn router() -> Router {
    let router = Router::new().route("/", get(home));
    #[cfg(debug_assertions)]
    let router = router.route("/__dev/version", get(dev_version));
    router
}

async fn home() -> HomeTemplate {
    HomeTemplate {
        css: include_str!("../static/app.css"),
        live_reload: cfg!(debug_assertions),
    }
}

/// Process start time in milliseconds. It changes on every restart, which is
/// exactly when the browser needs to reload: templates and CSS are compiled in.
#[cfg(debug_assertions)]
async fn dev_version() -> String {
    use std::sync::LazyLock;
    use std::time::{SystemTime, UNIX_EPOCH};

    static START: LazyLock<u128> = LazyLock::new(|| {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    });
    START.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use tower::ServiceExt;

    #[tokio::test]
    async fn home_renders_arabic_hello_world() {
        let res = router()
            .oneshot(Request::get("/").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);

        let body = axum::body::to_bytes(res.into_body(), 64 * 1024)
            .await
            .unwrap();
        let html = String::from_utf8(body.to_vec()).unwrap();

        assert!(html.contains("lang=\"ar\""));
        assert!(html.contains("dir=\"rtl\""));
        assert!(html.contains("مرحبًا بالعالم"));
        assert!(html.contains("Hello world"));
        assert!(!html.contains("?lang="));

        if cfg!(debug_assertions) {
            assert!(html.contains("/__dev/version"));
        } else {
            assert!(!html.contains("/__dev/version"));
        }
    }

    #[cfg(debug_assertions)]
    #[tokio::test]
    async fn dev_version_answers_with_digits() {
        let res = router()
            .oneshot(Request::get("/__dev/version").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);

        let body = axum::body::to_bytes(res.into_body(), 64).await.unwrap();
        let text = String::from_utf8(body.to_vec()).unwrap();
        assert!(!text.is_empty());
        assert!(text.chars().all(|c| c.is_ascii_digit()));
    }
}
