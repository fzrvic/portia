use std::{env, sync::Arc};

use axum::{
    body::Body,
    http::{header, HeaderName, HeaderValue, Method, Request, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    Router,
};
use rmcp::transport::streamable_http_server::{
    session::local::LocalSessionManager, StreamableHttpServerConfig, StreamableHttpService,
};
use subtle::ConstantTimeEq;
use tower_http::cors::CorsLayer;

use super::McpServer;
use crate::AppState;

#[derive(Clone)]
struct McpAuth {
    token: Arc<Vec<u8>>,
}

async fn authorize(
    auth: axum::extract::State<McpAuth>,
    request: Request<Body>,
    next: Next,
) -> Response {
    if request.method() == axum::http::Method::OPTIONS {
        return next.run(request).await;
    }
    let supplied = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .unwrap_or_default()
        .as_bytes();
    if !token_matches(auth.token.as_slice(), supplied) {
        let mut response = (StatusCode::UNAUTHORIZED, "Invalid MCP bearer token").into_response();
        response.headers_mut().insert(
            header::WWW_AUTHENTICATE,
            header::HeaderValue::from_static("Bearer"),
        );
        return response;
    }
    next.run(request).await
}

fn token_matches(expected: &[u8], supplied: &[u8]) -> bool {
    supplied.len() == expected.len() && bool::from(supplied.ct_eq(expected))
}

fn comma_separated(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string)
        .collect()
}

fn legacy_session_mode() -> bool {
    env::var("MCP_LEGACY_SESSION_MODE")
        .ok()
        .and_then(|value| value.trim().parse::<bool>().ok())
        .unwrap_or(false)
}

fn cors_origin_headers(origins: &[String]) -> Vec<HeaderValue> {
    origins
        .iter()
        .filter_map(|origin| match HeaderValue::from_str(origin) {
            Ok(value) => Some(value),
            Err(error) => {
                tracing::warn!(%origin, %error, "ignoring invalid MCP allowed origin");
                None
            }
        })
        .collect()
}

pub fn router(state: Arc<AppState>) -> Option<Router> {
    let token = env::var("MCP_API_TOKEN").ok()?.trim().as_bytes().to_vec();
    if token.is_empty() {
        return None;
    }
    let hosts = comma_separated(&env::var("MCP_ALLOWED_HOSTS").unwrap_or_default());
    let origins = comma_separated(&env::var("MCP_ALLOWED_ORIGINS").unwrap_or_default());
    let legacy_session_mode = legacy_session_mode();
    let server = McpServer::new(state);
    let mut config = StreamableHttpServerConfig::default()
        .with_legacy_session_mode(legacy_session_mode)
        .with_json_response(true);
    if !hosts.is_empty() {
        config = config.with_allowed_hosts(hosts.clone());
    }
    if !origins.is_empty() {
        config = config.with_allowed_origins(origins.clone());
    }
    let service = StreamableHttpService::new(
        move || Ok(server.clone()),
        LocalSessionManager::default().into(),
        config,
    );
    let auth = McpAuth {
        token: Arc::new(token),
    };
    let router = Router::new()
        .nest_service("/mcp", service)
        .layer(middleware::from_fn_with_state(auth, authorize));
    let cors_origins = cors_origin_headers(&origins);
    tracing::info!(
        legacy_session_mode,
        allowed_hosts = ?hosts,
        cors_enabled = !cors_origins.is_empty(),
        cors_allowed_origins = ?cors_origins,
        cors_allowed_methods = ?[Method::GET, Method::POST, Method::DELETE],
        "initialized MCP server"
    );
    if cors_origins.is_empty() {
        Some(router)
    } else {
        let cors = CorsLayer::new()
            .allow_origin(cors_origins)
            .allow_methods([Method::GET, Method::POST, Method::DELETE])
            .allow_headers([
                header::ACCEPT,
                header::AUTHORIZATION,
                header::CONTENT_TYPE,
                HeaderName::from_static("last-event-id"),
                HeaderName::from_static("mcp-protocol-version"),
                HeaderName::from_static("mcp-session-id"),
            ])
            .expose_headers([HeaderName::from_static("mcp-session-id")]);
        Some(router.layer(cors))
    }
}

#[cfg(test)]
mod tests {
    use super::{comma_separated, cors_origin_headers, token_matches};

    #[test]
    fn bearer_tokens_require_an_exact_match() {
        assert!(token_matches(b"correct-secret", b"correct-secret"));
        assert!(!token_matches(b"correct-secret", b"wrong-secret"));
        assert!(!token_matches(b"correct-secret", b"correct-secret-extra"));
        assert!(!token_matches(b"correct-secret", b""));
    }

    #[test]
    fn parses_comma_separated_configuration() {
        assert_eq!(
            comma_separated(" localhost, api:4000, ,mcp.example.com "),
            ["localhost", "api:4000", "mcp.example.com"]
        );
        assert!(comma_separated(" , ").is_empty());
    }

    #[test]
    fn only_valid_origins_are_used_for_cors() {
        let origins = vec![
            "https://app.example.com".to_string(),
            "invalid\norigin".to_string(),
        ];
        assert_eq!(cors_origin_headers(&origins), ["https://app.example.com"]);
    }
}
