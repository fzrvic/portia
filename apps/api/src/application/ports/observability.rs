//! Observability application port.
//!
//! Provides abstract telemetry recording for operations, duration, and outcomes
//! without coupling inner layers to Prometheus, StatsD, or global state.

pub trait TelemetryRecorder: Send + Sync {
    fn record_promotion(&self, status: &str);
    fn record_refresh(&self, scope: &str, status: &str);
    fn record_refresh_duration(&self, scope: &str, status: &str, duration_secs: f64);
}

#[cfg(test)]
mod tests {
    use super::TelemetryRecorder;

    #[test]
    fn telemetry_contract_supports_trait_object_injection() {
        fn accepts_telemetry(_: Option<&dyn TelemetryRecorder>) {}
        accepts_telemetry(None);
    }
}
