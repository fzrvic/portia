use std::fmt::{Display, Formatter};

/// Persistence-agnostic failure returned by dbt repository ports.
///
/// The message remains opaque to application code so adapters can preserve
/// existing diagnostics without exposing their concrete database error type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DbtRepositoryError {
    message: String,
}

impl DbtRepositoryError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }

    pub fn message(&self) -> &str {
        &self.message
    }
}

impl Display for DbtRepositoryError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for DbtRepositoryError {}

#[cfg(test)]
mod tests {
    use super::DbtRepositoryError;

    #[test]
    fn preserves_the_boundary_safe_error_message() {
        let error = DbtRepositoryError::new("database request failed");

        assert_eq!(error.message(), "database request failed");
        assert_eq!(error.to_string(), "database request failed");
    }
}
