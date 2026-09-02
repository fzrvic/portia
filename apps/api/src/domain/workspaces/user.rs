//! Domain model for system users.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// System user entity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct User {
    pub id: Uuid,
    pub email: String,
    pub name: String,
    pub created_at: DateTime<Utc>,
}

impl User {
    pub fn new(id: Uuid, email: &str, name: &str, created_at: DateTime<Utc>) -> Result<Self, String> {
        if id.is_nil() {
            return Err("User ID cannot be nil".to_string());
        }
        let trimmed_email = email.trim();
        if trimmed_email.is_empty() {
            return Err("User email cannot be empty".to_string());
        }
        let trimmed_name = name.trim();
        if trimmed_name.is_empty() {
            return Err("User name cannot be empty".to_string());
        }
        Ok(Self {
            id,
            email: trimmed_email.to_string(),
            name: trimmed_name.to_string(),
            created_at,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_user_invariants() {
        assert!(User::new(Uuid::nil(), "user@example.com", "Alice", Utc::now()).is_err());
        assert!(User::new(Uuid::new_v4(), "   ", "Alice", Utc::now()).is_err());
        assert!(User::new(Uuid::new_v4(), "user@example.com", "   ", Utc::now()).is_err());
        let user = User::new(Uuid::new_v4(), " alice@example.com ", " Alice ", Utc::now()).unwrap();
        assert_eq!(user.email, "alice@example.com");
        assert_eq!(user.name, "Alice");
    }
}
