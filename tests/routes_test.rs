use axum::{
    body::Body,
    http::{Method, Request, StatusCode},
};
use reqwest::Client;
use sdict::{AppState, build_router};
use tower::ServiceExt;
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn load_fixture(name: &str) -> String {
    std::fs::read_to_string(format!("tests/fixtures/{name}")).expect("fixture file should exist")
}

fn app(base_url: &str, suggest_url: &str) -> axum::Router {
    let state = AppState {
        client: Client::new(),
        base_url: base_url.to_string(),
        suggest_url: suggest_url.to_string(),
    };
    build_router(state)
}

#[tokio::test]
async fn test_home_page() {
    let response = app("http://localhost", "http://localhost")
        .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let html = String::from_utf8(body.to_vec()).unwrap();
    assert!(html.contains("sdict"));
    assert!(html.contains("action=/search"));
    assert!(html.contains("name=term"));
}

#[tokio::test]
async fn test_not_found_content_length_matches_minified_body() {
    let response = app("http://localhost", "http://localhost")
        .oneshot(Request::builder().uri("/nope").body(Body::empty()).unwrap())
        .await
        .unwrap();

    let content_length = response
        .headers()
        .get(axum::http::header::CONTENT_LENGTH)
        .map(|v| v.to_str().unwrap().parse::<usize>().unwrap());
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    if let Some(len) = content_length {
        assert_eq!(len, body.len());
    }
}

#[tokio::test]
async fn test_search_redirect() {
    let response = app("http://localhost", "http://localhost")
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/search")
                .header("content-type", "application/x-www-form-urlencoded")
                .body(Body::from("term=hola"))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        response
            .headers()
            .get("location")
            .unwrap()
            .to_str()
            .unwrap(),
        "/translate/hola"
    );
}

#[tokio::test]
async fn test_search_empty_redirects_home() {
    let response = app("http://localhost", "http://localhost")
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/search")
                .header("content-type", "application/x-www-form-urlencoded")
                .body(Body::from("term="))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        response
            .headers()
            .get("location")
            .unwrap()
            .to_str()
            .unwrap(),
        "/"
    );
}

#[tokio::test]
async fn test_search_encodes_spaces() {
    let response = app("http://localhost", "http://localhost")
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/search")
                .header("content-type", "application/x-www-form-urlencoded")
                .body(Body::from("term=buenos+dias"))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    let location = response
        .headers()
        .get("location")
        .unwrap()
        .to_str()
        .unwrap();
    assert!(location.starts_with("/translate/buenos"));
}

#[tokio::test]
async fn test_translate_success() {
    let mock_server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/translate/comer"))
        .respond_with(ResponseTemplate::new(200).set_body_string(load_fixture("comer.html")))
        .mount(&mock_server)
        .await;

    Mock::given(method("GET"))
        .and(path("/examples/comer"))
        .respond_with(
            ResponseTemplate::new(200).set_body_string(load_fixture("comer_examples.html")),
        )
        .mount(&mock_server)
        .await;

    let response = app(&mock_server.uri(), "http://localhost")
        .oneshot(
            Request::builder()
                .uri("/translate/comer")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let html = String::from_utf8(body.to_vec()).unwrap();
    assert!(html.contains("comer"));
    assert!(html.contains("to eat"));
    // Should have filter tags
    assert!(html.contains("filter-tag"));
    assert!(html.contains("Examples"));
    // comer fixture has hasBothLangs=true, so language switcher should appear
    assert!(html.contains("Spanish to English"));
    assert!(html.contains("English to Spanish"));
    // "English to Spanish" is a link
    assert!(html.contains("?langFrom=en"));
}

#[tokio::test]
async fn test_translate_with_lang_from() {
    let mock_server = MockServer::start().await;

    // langFrom=en is passed -> should be forwarded SpanishDict
    Mock::given(method("GET"))
        .and(path("/translate/comer"))
        .and(query_param("langFrom", "en"))
        .respond_with(ResponseTemplate::new(200).set_body_string(load_fixture("comer.html")))
        .mount(&mock_server)
        .await;

    Mock::given(method("GET"))
        .and(path("/examples/comer"))
        .respond_with(
            ResponseTemplate::new(200).set_body_string(load_fixture("comer_examples.html")),
        )
        .mount(&mock_server)
        .await;

    let response = app(&mock_server.uri(), "http://localhost")
        .oneshot(
            Request::builder()
                .uri("/translate/comer?langFrom=en")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let html = String::from_utf8(body.to_vec()).unwrap();
    assert!(html.contains("comer"));
}

#[tokio::test]
async fn test_translate_with_filter() {
    let mock_server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/translate/comer"))
        .respond_with(ResponseTemplate::new(200).set_body_string(load_fixture("comer.html")))
        .mount(&mock_server)
        .await;

    Mock::given(method("GET"))
        .and(path("/examples/comer"))
        .respond_with(
            ResponseTemplate::new(200).set_body_string(load_fixture("comer_examples.html")),
        )
        .mount(&mock_server)
        .await;

    let response = app(&mock_server.uri(), "http://localhost")
        .oneshot(
            Request::builder()
                .uri("/translate/comer?filter=eat")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let html = String::from_utf8(body.to_vec()).unwrap();
    // The active filter tag should be highlighted
    assert!(html.contains("data-state=active"));
}

#[tokio::test]
async fn test_translate_not_found() {
    let mock_server = MockServer::start().await;

    let empty_html = r#"<html><body><script>window.SD_COMPONENT_DATA = {"sdDictionaryResultsProps":{"entry":{"neodict":[]}},"resultCardHeaderProps":{}};</script></body></html>"#;

    Mock::given(method("GET"))
        .and(path("/translate/xyznotaword"))
        .respond_with(ResponseTemplate::new(200).set_body_string(empty_html))
        .mount(&mock_server)
        .await;

    let response = app(&mock_server.uri(), "http://localhost")
        .oneshot(
            Request::builder()
                .uri("/translate/xyznotaword")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let html = String::from_utf8(body.to_vec()).unwrap();
    assert!(html.contains("No results for"));
}

#[tokio::test]
async fn test_translate_fetch_error() {
    let mock_server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/translate/broken"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&mock_server)
        .await;

    let response = app(&mock_server.uri(), "http://localhost")
        .oneshot(
            Request::builder()
                .uri("/translate/broken")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let html = String::from_utf8(body.to_vec()).unwrap();
    assert!(html.contains("Could not look up this term"));
}

#[tokio::test]
async fn test_translate_rejects_too_long_term() {
    let long_term = "a".repeat(101);
    let response = app("http://localhost", "http://localhost")
        .oneshot(
            Request::builder()
                .uri(format!("/translate/{long_term}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let html = String::from_utf8(body.to_vec()).unwrap();
    assert!(html.contains("Search input is too long"));
}

#[tokio::test]
async fn test_translate_accepts_max_length_term() {
    let mock_server = MockServer::start().await;
    let term = "a".repeat(100);

    Mock::given(method("GET"))
        .and(path(format!("/translate/{term}")))
        .respond_with(ResponseTemplate::new(200).set_body_string(load_fixture("comer.html")))
        .mount(&mock_server)
        .await;

    Mock::given(method("GET"))
        .and(path(format!("/examples/{term}")))
        .respond_with(
            ResponseTemplate::new(200).set_body_string(load_fixture("comer_examples.html")),
        )
        .mount(&mock_server)
        .await;

    let response = app(&mock_server.uri(), "http://localhost")
        .oneshot(
            Request::builder()
                .uri(format!("/translate/{term}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn test_suggest_success() {
    let mock_server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/dictionary/translate_es_suggest"))
        .and(query_param("q", "ho"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "results": ["hola", "how are you", "how", "however", "hoy"]
        })))
        .mount(&mock_server)
        .await;

    let response = app("http://localhost", &mock_server.uri())
        .oneshot(
            Request::builder()
                .uri("/api/suggest?q=ho")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    let results = json["results"].as_array().unwrap();
    assert_eq!(results.len(), 5);
    assert_eq!(results[0], "hola");
}

#[tokio::test]
async fn test_suggest_empty_query() {
    let response = app("http://localhost", "http://localhost")
        .oneshot(
            Request::builder()
                .uri("/api/suggest?q=")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert!(json["results"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn test_suggest_upstream_failure() {
    let mock_server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/dictionary/translate_es_suggest"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&mock_server)
        .await;

    let response = app("http://localhost", &mock_server.uri())
        .oneshot(
            Request::builder()
                .uri("/api/suggest?q=test")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert!(json["results"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn test_not_found() {
    let response = app("http://localhost", "http://localhost")
        .oneshot(
            Request::builder()
                .uri("/nonexistent")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let html = String::from_utf8(body.to_vec()).unwrap();
    assert!(html.contains("Page not found"));
    assert!(html.contains("action=/search"));
}
