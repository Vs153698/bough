//! Explicit service budgets. Never silently lower an existing memory limit.
use anyhow::{Context, Result, ensure};
use serde_json::Value;
pub fn cpu(b: &Value) -> Result<String> {
    let n = if b["cpus"].is_null() {
        1.0
    } else {
        b["cpus"].as_f64().context("Invalid CPU budget")?
    };
    ensure!((0.1..=2.0).contains(&n), "Choose 0.1 to 2 CPU cores");
    Ok(n.to_string())
}
pub fn defaults(image: &str) -> &'static [(&'static str, &'static str)] {
    match image
        .trim_start_matches("docker.io/")
        .split([':', '@'])
        .next()
        .unwrap_or_default()
    {
        "grafana/grafana" | "grafana/grafana-oss" => &[
            ("GOMAXPROCS", "1"),
            ("GOMEMLIMIT", "144MiB"),
            ("GF_ANALYTICS_REPORTING_ENABLED", "false"),
            ("GF_ANALYTICS_CHECK_FOR_UPDATES", "false"),
            ("GF_ANALYTICS_CHECK_FOR_PLUGIN_UPDATES", "false"),
            ("GF_PLUGINS_PREINSTALL_DISABLED", "true"),
        ],
        "prom/prometheus" => &[("GOMAXPROCS", "1"), ("GOMEMLIMIT", "160MiB")],
        "axllent/mailpit" => &[("GOMAXPROCS", "1"), ("GOMEMLIMIT", "80MiB")],
        "pgsty/minio" | "minio/minio" => &[("GOMAXPROCS", "1"), ("GOMEMLIMIT", "192MiB")],
        _ => &[],
    }
}
