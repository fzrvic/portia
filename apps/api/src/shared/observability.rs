//! Prometheus telemetry and HTTP observability middleware.
//!
//! Records only bounded outcome and scope values; transport IDs and
//! customer content are deliberately excluded from metric labels.

use std::sync::LazyLock;

use axum::{extract::MatchedPath, http::Request, middleware::Next, response::Response};
use prometheus::{Encoder, HistogramOpts, HistogramVec, IntCounterVec, Opts, TextEncoder};

pub trait TelemetryRecorder: Send + Sync {
    fn record_promotion(&self, status: &str);
    fn record_refresh(&self, scope: &str, status: &str);
    fn record_refresh_duration(&self, scope: &str, status: &str, duration_secs: f64);
}

pub struct ApplicationMetrics {
    promotions: IntCounterVec,
    refreshes: IntCounterVec,
    refresh_duration: HistogramVec,
    retention: IntCounterVec,
    http_requests: IntCounterVec,
    http_duration: HistogramVec,
}

impl ApplicationMetrics {
    fn new() -> Self {
        let promotions = IntCounterVec::new(
            Opts::new("learnsql_lake_promotion_total", "Lake promotion outcomes"),
            &["outcome"],
        )
        .expect("valid promotion metric");
        let refreshes = IntCounterVec::new(
            Opts::new(
                "learnsql_workspace_refresh_total",
                "Workspace Lake refresh outcomes",
            ),
            &["scope", "outcome"],
        )
        .expect("valid refresh metric");
        let refresh_duration = HistogramVec::new(
            HistogramOpts::new(
                "learnsql_workspace_refresh_duration_seconds",
                "Workspace Lake refresh duration",
            ),
            &["scope", "outcome"],
        )
        .expect("valid refresh duration metric");
        let retention = IntCounterVec::new(
            Opts::new("learnsql_retention_purge_total", "Retention purge outcomes"),
            &["kind", "outcome"],
        )
        .expect("valid retention metric");
        let http_requests = IntCounterVec::new(
            Opts::new("learnsql_http_server_requests_total", "HTTP requests"),
            &["route", "method", "status_class"],
        )
        .expect("valid HTTP request metric");
        let http_duration = HistogramVec::new(
            HistogramOpts::new(
                "learnsql_http_server_duration_seconds",
                "HTTP request duration",
            ),
            &["route", "method", "status_class"],
        )
        .expect("valid HTTP duration metric");
        prometheus::register(Box::new(promotions.clone()))
            .expect("application metric registers once");
        prometheus::register(Box::new(refreshes.clone()))
            .expect("application metric registers once");
        prometheus::register(Box::new(refresh_duration.clone()))
            .expect("application metric registers once");
        prometheus::register(Box::new(retention.clone()))
            .expect("application metric registers once");
        prometheus::register(Box::new(http_requests.clone()))
            .expect("application metric registers once");
        prometheus::register(Box::new(http_duration.clone()))
            .expect("application metric registers once");
        Self {
            promotions,
            refreshes,
            refresh_duration,
            retention,
            http_requests,
            http_duration,
        }
    }

    pub fn promotion(&self, outcome: &str) {
        self.promotions.with_label_values(&[outcome]).inc();
    }
    pub fn refresh(&self, scope: &str, outcome: &str) {
        self.refreshes.with_label_values(&[scope, outcome]).inc();
    }
    pub fn refresh_duration(&self, scope: &str, outcome: &str, seconds: f64) {
        self.refresh_duration
            .with_label_values(&[scope, outcome])
            .observe(seconds);
    }
    pub fn retention(&self, kind: &str, outcome: &str, count: u64) {
        self.retention
            .with_label_values(&[kind, outcome])
            .inc_by(count);
    }

    fn http(&self, route: &str, method: &str, status_class: &str, seconds: f64) {
        self.http_requests
            .with_label_values(&[route, method, status_class])
            .inc();
        self.http_duration
            .with_label_values(&[route, method, status_class])
            .observe(seconds);
    }
}

pub static METRICS: LazyLock<ApplicationMetrics> = LazyLock::new(ApplicationMetrics::new);

#[derive(Debug, Default, Clone, Copy)]
pub struct PrometheusTelemetryRecorder;

impl PrometheusTelemetryRecorder {
    pub fn new() -> Self {
        Self
    }
}

impl TelemetryRecorder for PrometheusTelemetryRecorder {
    fn record_promotion(&self, status: &str) {
        METRICS.promotion(status);
    }

    fn record_refresh(&self, scope: &str, status: &str) {
        METRICS.refresh(scope, status);
    }

    fn record_refresh_duration(&self, scope: &str, status: &str, duration_secs: f64) {
        METRICS.refresh_duration(scope, status, duration_secs);
    }
}

pub async fn record_http_request(request: Request<axum::body::Body>, next: Next) -> Response {
    let route = request
        .extensions()
        .get::<MatchedPath>()
        .map(|path| path.as_str())
        .unwrap_or("unmatched")
        .to_owned();
    let method = request.method().as_str().to_owned();
    let started = std::time::Instant::now();
    let response = next.run(request).await;
    let status_class = format!("{}xx", response.status().as_u16() / 100);
    METRICS.http(
        &route,
        &method,
        &status_class,
        started.elapsed().as_secs_f64(),
    );
    response
}

pub fn encode() -> String {
    let mut output = Vec::new();
    TextEncoder::new()
        .encode(&prometheus::gather(), &mut output)
        .expect("metrics encode");
    String::from_utf8(output).expect("Prometheus metrics are UTF-8")
}

#[cfg(test)]
mod tests {
    use super::{TelemetryRecorder, METRICS};

    #[test]
    fn telemetry_contract_supports_trait_object_injection() {
        fn accepts_telemetry(_: Option<&dyn TelemetryRecorder>) {}
        accepts_telemetry(None);
    }

    #[test]
    fn application_metrics_use_only_bounded_labels() {
        METRICS.promotion("completed");
        METRICS.refresh("targeted", "completed");
        METRICS.retention("artifact", "purged", 1);
        let encoded = super::encode();
        assert!(encoded.contains("learnsql_lake_promotion_total"));
        assert!(!encoded.contains("workspace_id"));
    }
}
