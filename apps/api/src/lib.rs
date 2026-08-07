pub mod models;
pub mod routes;
pub mod services;
pub mod storage;
pub mod workflows;

pub struct AppState {
    pub pool: sqlx::PgPool,
    pub jobs: services::execution::JobManager,
    pub kaggle_imports: services::kaggle::KaggleImportManager,
    pub temporal: services::temporal_client::TemporalClient,
}
