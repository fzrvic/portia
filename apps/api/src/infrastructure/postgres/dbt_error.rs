use crate::application::ports::dbt::DbtRepositoryError;

impl From<sqlx::Error> for DbtRepositoryError {
    fn from(error: sqlx::Error) -> Self {
        Self::new(error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use crate::application::ports::dbt::DbtRepositoryError;

    #[test]
    fn sqlx_conversion_preserves_the_existing_error_message() {
        let sqlx_error = sqlx::Error::RowNotFound;
        let expected = sqlx_error.to_string();

        let repository_error = DbtRepositoryError::from(sqlx_error);

        assert_eq!(repository_error.to_string(), expected);
    }
}
