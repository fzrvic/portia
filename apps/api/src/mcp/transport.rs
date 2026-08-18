use std::{env, path::PathBuf, sync::Arc};

use axum::{
    body::Body,
    http::{header, Request, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    Router,
};
use rmcp::transport::streamable_http_server::{
    session::local::LocalSessionManager, StreamableHttpServerConfig, StreamableHttpService,
};
use subtle::ConstantTimeEq;

use super::McpServer;
use crate::AppState;

#[derive(Clone)]
struct McpAuth {
    token: Arc<Vec<u8>>,
    allowed_origins: Arc<Vec<String>>,
}

async fn authorize(
    auth: axum::extract::State<McpAuth>,
    request: Request<Body>,
    next: Next,
) -> Response {
    if let Some(origin) = request
        .headers()
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
    {
        if !auth.allowed_origins.iter().any(|allowed| allowed == origin) {
            return (StatusCode::FORBIDDEN, "Origin is not allowed").into_response();
        }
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

pub fn router(state: Arc<AppState>) -> Option<Router> {
    let token = env::var("MCP_API_TOKEN").ok()?.trim().as_bytes().to_vec();
    if token.is_empty() {
        return None;
    }
    let import_root = env::var("MCP_IMPORT_ROOT")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .map(PathBuf::from);
    let origins = env::var("MCP_ALLOWED_ORIGINS")
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string)
        .collect();
    let server = McpServer::new(state, import_root);
    let service = StreamableHttpService::new(
        move || Ok(server.clone()),
        LocalSessionManager::default().into(),
        StreamableHttpServerConfig::default()
            .with_legacy_session_mode(false)
            .with_json_response(true),
    );
    let auth = McpAuth {
        token: Arc::new(token),
        allowed_origins: Arc::new(origins),
    };
    Some(
        Router::new()
            .nest_service("/mcp", service)
            .layer(middleware::from_fn_with_state(auth, authorize)),
    )
}

#[cfg(test)]
mod tests {
    use super::token_matches;

    #[test]
    fn bearer_tokens_require_an_exact_match() {
        assert!(token_matches(b"correct-secret", b"correct-secret"));
        assert!(!token_matches(b"correct-secret", b"wrong-secret"));
        assert!(!token_matches(b"correct-secret", b"correct-secret-extra"));
        assert!(!token_matches(b"correct-secret", b""));
    }
}
