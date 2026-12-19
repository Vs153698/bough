//! A paused legacy service may still need explicit resumption.
use crate::images;
use anyhow::{Result, ensure};
pub fn resume(id: &str) -> Result<()> {
    ensure!(
        id.len() >= 12 && id.bytes().all(|c| c.is_ascii_hexdigit()),
        "Invalid service ID"
    );
    let status = images::output(crate::linux::engine().args([
        "inspect",
        "--format",
        "{{.State.Status}}",
        id,
    ]))?;
    if status == "paused" {
        images::output(crate::linux::engine().args(["unpause", id]))?;
    }
    Ok(())
}
