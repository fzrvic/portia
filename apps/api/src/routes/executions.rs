use std::sync::Arc;

use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        Path, State,
    },
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use futures_util::{SinkExt, StreamExt};
use uuid::Uuid;

use crate::{
    models::{QueryExecution, QueryExecutionEvent},
    services::execution,
    AppState,
};

use super::ApiResult;

pub async fn list(
    State(state): State<Arc<AppState>>,
    Path(workspace_id): Path<Uuid>,
) -> ApiResult<Json<Vec<QueryExecution>>> {
    execution::list(&state.pool, workspace_id)
        .await
        .map(Json)
        .map_err(internal_error)
}

pub async fn create(
    State(state): State<Arc<AppState>>,
    Path(workspace_id): Path<Uuid>,
    Json(event): Json<QueryExecutionEvent>,
) -> ApiResult<Json<QueryExecution>> {
    let saved = execution::create(&state.pool, workspace_id, &event)
        .await
        .map_err(internal_error)?;
    let _ = state.tx.send(execution::event(saved.clone()));
    Ok(Json(saved))
}

pub async fn websocket(
    websocket: WebSocketUpgrade,
    Path(workspace_id): Path<Uuid>,
    State(state): State<Arc<AppState>>,
) -> impl IntoResponse {
    websocket.on_upgrade(move |socket| handle_socket(socket, workspace_id, state))
}

async fn handle_socket(socket: WebSocket, workspace_id: Uuid, state: Arc<AppState>) {
    let (mut sender, mut receiver) = socket.split();
    let mut subscription = state.tx.subscribe();
    let mut send_task = tokio::spawn(async move {
        while let Ok(event) = subscription.recv().await {
            if event.workspace_id == workspace_id {
                if let Ok(message) = serde_json::to_string(&event) {
                    if sender.send(Message::Text(message)).await.is_err() {
                        break;
                    }
                }
            }
        }
    });
    let pool = state.pool.clone();
    let tx = state.tx.clone();
    let mut receive_task = tokio::spawn(async move {
        while let Some(Ok(Message::Text(message))) = receiver.next().await {
            if let Ok(event) = serde_json::from_str::<QueryExecutionEvent>(&message) {
                if let Ok(saved) = execution::upsert(&pool, workspace_id, &event).await {
                    let _ = tx.send(execution::event(saved));
                }
            }
        }
    });
    tokio::select! {
        _ = (&mut send_task) => receive_task.abort(),
        _ = (&mut receive_task) => send_task.abort(),
    };
}

fn internal_error(error: sqlx::Error) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, error.to_string())
}
