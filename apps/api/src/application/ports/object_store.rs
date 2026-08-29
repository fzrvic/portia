//! Object store application port.
//!
//! Provides abstract storage operations for retention cleanup, object downloads,
//! and object uploads without binding inner layers to S3/MinIO or SDK clients.

use async_trait::async_trait;

#[async_trait]
pub trait ObjectStore: Send + Sync {
    async fn get_object(&self, key: &str) -> Result<Vec<u8>, String>;
    async fn delete_prefix(&self, prefix: &str) -> Result<(), String>;
    async fn delete(&self, key: &str) -> Result<(), String>;
}

#[cfg(test)]
mod tests {
    use super::ObjectStore;

    #[test]
    fn object_store_contract_supports_trait_object_injection() {
        fn accepts_store(_: Option<&dyn ObjectStore>) {}
        accepts_store(None);
    }
}
