//! Local infrastructure: durable task state and cancellation, independent of features.
pub mod cancellation;
pub mod metadata;
pub mod model;
pub mod repository;
pub mod runner;

#[cfg(test)]
mod tests;
