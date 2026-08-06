use axum::http::StatusCode;

pub type ApiError = (StatusCode, String);
pub type ApiResult<T> = Result<T, ApiError>;

pub fn internal_error(error: sqlx::Error) -> ApiError {
    (StatusCode::INTERNAL_SERVER_ERROR, error.to_string())
}

pub fn internal_error_string(error: String) -> ApiError {
    (StatusCode::INTERNAL_SERVER_ERROR, error)
}

pub fn service_error(error: String) -> ApiError {
    let status = if error.contains("not found") {
        StatusCode::NOT_FOUND
    } else if error.contains("Unsupported")
        || error.contains("valid")
        || error.contains("integrity")
        || error.starts_with("Invalid")
        || error.contains("must be a JSON object")
    {
        StatusCode::BAD_REQUEST
    } else {
        StatusCode::INTERNAL_SERVER_ERROR
    };
    (status, error)
}

pub fn kaggle_error(error: String) -> ApiError {
    let status = if error.contains("already in the repository") {
        StatusCode::CONFLICT
    } else if error.contains("not configured") {
        StatusCode::SERVICE_UNAVAILABLE
    } else if error.contains("Invalid")
        || error.contains("Selected SQLite")
        || error.contains("at least two characters")
    {
        StatusCode::BAD_REQUEST
    } else {
        StatusCode::BAD_GATEWAY
    };
    (status, error)
}

pub fn bad_request(error: String) -> ApiError {
    (StatusCode::BAD_REQUEST, error)
}

pub fn io(error: std::io::Error) -> ApiError {
    (StatusCode::INTERNAL_SERVER_ERROR, error.to_string())
}

pub fn bad(error: impl std::fmt::Display) -> ApiError {
    (StatusCode::BAD_REQUEST, error.to_string())
}

pub fn service(error: String) -> ApiError {
    service_error(error)
}

pub fn internal(error: sqlx::Error) -> ApiError {
    internal_error(error)
}
