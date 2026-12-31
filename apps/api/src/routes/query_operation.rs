use std::sync::Arc;

use axum::{
    extract::{Path, Request, State},
    http::{header, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::post,
    Json, Router,
};
use subtle::ConstantTimeEq;
use uuid::Uuid;

use crate::query_execution::operation::{
    OperationError, QueryOperation, QueryOperationService, SubmitQueryOperation,
};

const OPERATION_PATH: &str = "/internal/v1/workspaces/:workspace/queries/:operation";

pub fn router(service: QueryOperationService, token: String) -> Router {
    Router::new()
        .route(OPERATION_PATH, post(submit).get(inspect).delete(cancel))
        .route_layer(middleware::from_fn_with_state(
            Arc::<str>::from(token),
            authorize,
        ))
        .with_state(service)
}

async fn authorize(State(token): State<Arc<str>>, request: Request, next: Next) -> Response {
    let supplied = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .unwrap_or_default();
    if !token.is_empty() && bool::from(token.as_bytes().ct_eq(supplied.as_bytes())) {
        return next.run(request).await;
    }
    (
        StatusCode::UNAUTHORIZED,
        [(header::WWW_AUTHENTICATE, "Bearer")],
    )
        .into_response()
}

async fn submit(
    State(service): State<QueryOperationService>,
    Path((workspace, operation)): Path<(Uuid, Uuid)>,
    Json(request): Json<SubmitQueryOperation>,
) -> Result<Json<QueryOperation>, OperationError> {
    service
        .submit(workspace, operation, request)
        .await
        .map(Json)
}

async fn inspect(
    State(service): State<QueryOperationService>,
    Path((workspace, operation)): Path<(Uuid, Uuid)>,
) -> Result<Json<QueryOperation>, OperationError> {
    service.inspect(workspace, operation).await.map(Json)
}

async fn cancel(
    State(service): State<QueryOperationService>,
    Path((workspace, operation)): Path<(Uuid, Uuid)>,
) -> Result<Json<QueryOperation>, OperationError> {
    service.cancel(workspace, operation).await.map(Json)
}

impl IntoResponse for OperationError {
    fn into_response(self) -> Response {
        match self {
            Self::NotFound => (StatusCode::NOT_FOUND, "Query operation not found"),
            Self::CommandMismatch => (StatusCode::CONFLICT, "Query command does not match"),
            Self::Internal(error) => {
                tracing::error!(%error, "private query operation request failed");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Query operation unavailable",
                )
            }
        }
        .into_response()
    }
}
