//! The whole web surface: one Arabic home page.

use askama::Template;
use askama_web::WebTemplate;
use axum::routing::get;
use axum::Router;

#[derive(Template, WebTemplate)]
#[template(path = "home.html")]
pub struct HomeTemplate {
    pub css: &'static str,
}

pub fn router() -> Router {
    Router::new().route("/", get(home))
}

async fn home() -> HomeTemplate {
    HomeTemplate {
        css: include_str!("../static/app.css"),
    }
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
    }
}
