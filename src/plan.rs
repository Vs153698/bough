//! Read-only detection. No shell evaluation, .env loading, builds or image pulls.
use crate::native;
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

#[derive(Default)]
pub struct Plan {
    pub services: BTreeSet<String>,
    pub majors: BTreeMap<String, u16>,
    manual: BTreeSet<String>,
    sources: Vec<String>,
}
pub fn canonical(s: &str) -> Option<&'static str> {
    match s {
        "postgres" | "postgresql" => Some("postgresql"),
        "redis" => Some("redis"),
        "grafana" => Some("grafana"),
        "prometheus" => Some("prometheus"),
        _ => None,
    }
}
pub fn available(id: &str) -> bool {
    native::ITEMS
        .iter()
        .any(|(name, _, binary, _)| name == &id && native::find(binary).is_some())
        && (id != "postgresql" || native::find("initdb").is_some())
}
// Only resolve local executables. Never use an image tag as a command.
pub fn database_bin(id: &str, major: Option<u16>) -> Option<PathBuf> {
    let binary = if id == "postgresql" {
        "postgres"
    } else {
        "redis-server"
    };
    let default = native::find(binary);
    let Some(major) = major else { return default };
    let mut choices = Vec::new();
    for root in ["/opt/homebrew/opt", "/usr/local/opt"] {
        choices.push(Path::new(root).join(format!("{id}@{major}/bin/{binary}")));
    }
    choices.extend(default);
    choices.into_iter().find(|path| {
        if !path.is_file() {
            return false;
        }
        let Ok(out) = std::process::Command::new(path).arg("--version").output() else {
            return false;
        };
        let version = String::from_utf8_lossy(&out.stdout);
        let prefix = if id == "postgresql" {
            "PostgreSQL) "
        } else {
            "v="
        };
        out.status.success()
            && version
                .split_once(prefix)
                .and_then(|(_, s)| s.split('.').next()?.parse::<u16>().ok())
                == Some(major)
    })
}
fn read(path: &Path) -> Result<String> {
    let meta = fs::symlink_metadata(path)?;
    ensure!(
        meta.is_file() && meta.len() <= 2_097_152,
        "Expected a regular manifest under 2 MiB"
    );
    Ok(fs::read_to_string(path)?)
}
impl Plan {
    pub fn add(&mut self, s: &str) -> Result<()> {
        self.services.insert(
            canonical(s)
                .context("Use redis, postgres, grafana or prometheus")?
                .into(),
        );
        Ok(())
    }
    fn compose(&mut self, body: &str) -> Result<()> {
        let doc: Value =
            serde_yaml_ng::from_str(body).map_err(|_| anyhow::anyhow!("Invalid Compose YAML"))?;
        for (name, service) in doc["services"]
            .as_object()
            .context("Missing Compose services")?
        {
            if service.get("profiles").is_some() {
                continue;
            }
            let image = service["image"].as_str().unwrap_or_default();
            let repo = image.strip_prefix("docker.io/").unwrap_or(image);
            let base = repo.split([':', '@']).next().unwrap_or_default();
            let candidate = match base {
                "redis" | "library/redis" => Some("redis"),
                "postgres" | "library/postgres" => Some("postgresql"),
                "grafana/grafana" | "grafana/grafana-oss" => Some("grafana"),
                "prom/prometheus" => Some("prometheus"),
                _ => None,
            };
            if let Some(id) = candidate
                && service.get("build").is_none()
            {
                if service.as_object().is_none_or(|o| o.len() != 1) || repo.contains('@') {
                    self.manual.insert(name.clone());
                    continue;
                }
                if let Some((_, tag)) = repo.split_once(':')
                    && tag != "latest"
                {
                    let major = tag
                        .strip_suffix("-alpine")
                        .unwrap_or(tag)
                        .parse::<u16>()
                        .ok();
                    if matches!(id, "redis" | "postgresql")
                        && let Some(m) = major
                    {
                        ensure!(
                            self.majors
                                .insert(id.to_owned(), m)
                                .is_none_or(|old| old == m),
                            "Multiple {id} majors need explicit environments"
                        );
                    } else {
                        self.manual.insert(name.clone());
                        continue;
                    }
                }
                self.add(id)?;
            } else {
                // Never print interpolated registry URLs, credentials or command text.
                self.manual.insert(
                    name.chars()
                        .filter(|c| c.is_ascii_alphanumeric() || "_.-".contains(*c))
                        .take(80)
                        .collect(),
                );
            }
        }
        Ok(())
    }
    pub fn scan(dir: &Path) -> Result<Self> {
        ensure!(dir.is_dir(), "Choose a project directory");
        let mut p = Self::default();
        if dir.join(".devnap.json").exists() {
            let raw = read(&dir.join(".devnap.json"))?;
            let v: Value = serde_json::from_str(&raw)?;
            for entry in v["services"]
                .as_array()
                .context("Expected a services array in .devnap.json")?
            {
                p.add(entry.as_str().context("Expected a service name")?)?;
            }
            p.sources.push(".devnap.json".into());
            return Ok(p);
        }
        for prefix in ["", "infra/"] {
            for name in [
                "grove.yaml",
                "compose.yaml",
                "compose.yml",
                "docker-compose.yaml",
                "docker-compose.yml",
            ] {
                let file = format!("{prefix}{name}");
                let path = dir.join(&file);
                if path.exists() {
                    p.compose(&read(&path)?)
                        .with_context(|| format!("Cannot read {file}"))?;
                    p.sources.push(file);
                    return Ok(p);
                }
            }
        }
        if dir.join("package.json").exists() {
            let v: Value = serde_json::from_str(&read(&dir.join("package.json"))?)?;
            for section in ["dependencies", "devDependencies"] {
                for (pkg, id) in [
                    ("redis", "redis"),
                    ("ioredis", "redis"),
                    ("pg", "postgres"),
                    ("postgres", "postgres"),
                    ("@prisma/adapter-pg", "postgres"),
                ] {
                    if v[section].get(pkg).is_some() {
                        p.add(id)?
                    }
                }
            }
            p.sources.push("package.json".into());
        }
        if dir.join("requirements.txt").exists() {
            for line in read(&dir.join("requirements.txt"))?.lines() {
                let pkg = line
                    .trim()
                    .split([' ', '[', '=', '~', '<', '>', '!', ';'])
                    .next()
                    .unwrap_or_default();
                match pkg {
                    "redis" | "aioredis" => p.add("redis")?,
                    "psycopg" | "psycopg2" | "psycopg2-binary" | "asyncpg" => p.add("postgres")?,
                    _ => (),
                }
            }
            p.sources.push("requirements.txt".into());
        }
        Ok(p)
    }
    pub fn describe(&self) -> Value {
        let missing: Vec<_> = self
            .services
            .iter()
            .filter(|s| {
                !available(s)
                    || self
                        .majors
                        .get(*s)
                        .is_some_and(|m| database_bin(s, Some(*m)).is_none())
            })
            .collect();
        json!({"runtime":"native","vmRequested":false,"requestedMajors":self.majors,"services":self.services,"missing":missing,"manual":self.manual,"sources":self.sources})
    }
    pub fn warn(&self) {
        if !self.manual.is_empty() {
            eprintln!(
                "Bough left these Compose services for manual setup: {}",
                self.manual.iter().cloned().collect::<Vec<_>>().join(", ")
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn maps_known_images_only() {
        let mut p = Plan::default();
        p.compose("services:\n  pg: {image: postgres:16-alpine}\n  cache: {image: redis}\n  ui: {image: grafana/grafana}\n  other: {image: private/redis}\n  app: {build: .}\n  optional: {image: prom/prometheus, profiles: [dev]}").unwrap();
        assert_eq!(
            p.describe()["services"],
            json!(["grafana", "postgresql", "redis"])
        );
        assert_eq!(p.describe()["manual"], json!(["app", "other"]));
    }
}
