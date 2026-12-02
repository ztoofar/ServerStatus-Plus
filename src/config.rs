use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Site {
    #[serde(default = "default_title")]
    pub title: String,
    #[serde(default)]
    pub announcement: String,
}

impl Default for Site {
    fn default() -> Self {
        Self {
            title: default_title(),
            announcement: String::new(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Server {
    #[serde(default)]
    pub id: String,
    pub username: String,
    pub password: String,
    #[serde(default)]
    pub name: String,
    #[serde(rename = "type", default)]
    pub node_type: String,
    #[serde(default)]
    pub host: String,
    #[serde(default)]
    pub location: String,
    #[serde(default)]
    pub disabled: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    #[serde(default = "default_listen")]
    pub listen: String,
    #[serde(default = "default_http_listen")]
    pub http_listen: String,
    #[serde(default)]
    pub site: Site,
    #[serde(default)]
    pub servers: Vec<Server>,
}

impl Config {
    pub fn load(path: &Path) -> Result<Self> {
        let data = std::fs::read_to_string(path)
            .with_context(|| format!("read config {}", path.display()))?;
        Self::from_json(&data)
    }

    pub fn from_json(data: &str) -> Result<Self> {
        let mut cfg: Self = serde_json::from_str(data).context("parse config json")?;
        cfg.normalize();
        cfg.validate()?;
        Ok(cfg)
    }

    fn normalize(&mut self) {
        let listen = self.listen.trim();
        self.listen = if listen.is_empty() {
            default_listen()
        } else {
            listen.to_string()
        };

        let http_listen = self.http_listen.trim();
        self.http_listen = if http_listen.is_empty() {
            default_http_listen()
        } else {
            http_listen.to_string()
        };

        if self.site.title.trim().is_empty() {
            self.site.title = default_title();
        }
        for server in &mut self.servers {
            if server.id.is_empty() {
                server.id.clone_from(&server.username);
            }
            if server.name.is_empty() {
                server.name.clone_from(&server.username);
            }
        }
    }

    fn validate(&self) -> Result<()> {
        let mut usernames = HashSet::with_capacity(self.servers.len());
        let mut ids = HashSet::with_capacity(self.servers.len());

        for (i, server) in self.servers.iter().enumerate() {
            if server.username.trim().is_empty() {
                bail!("servers[{i}]: username is required");
            }
            if server.password.is_empty() {
                bail!("servers[{i}] ({}): password is required", server.username);
            }
            if server.username.contains(':') {
                bail!(
                    "servers[{i}] ({}): username must not contain ':'",
                    server.username
                );
            }
            if !usernames.insert(server.username.as_str()) {
                bail!("servers[{i}] ({}): duplicate username", server.username);
            }
            if server.id.trim().is_empty() {
                bail!("servers[{i}] ({}): id is required", server.username);
            }
            if !ids.insert(server.id.as_str()) {
                bail!(
                    "servers[{i}] ({}): duplicate id {}",
                    server.username,
                    server.id
                );
            }
        }

        Ok(())
    }
}

fn default_title() -> String {
    "ServerStatus-Plus".to_string()
}

fn default_listen() -> String {
    ":35601".to_string()
}

fn default_http_listen() -> String {
    ":8080".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_original_toyo_config() {
        let json = include_str!("../tests/fixtures/original-config.json");
        let cfg = Config::from_json(json).expect("parse original config");

        assert_eq!(cfg.listen, ":35601");
        assert_eq!(cfg.http_listen, ":8080");
        assert_eq!(cfg.site.title, "ServerStatus-Plus");
        assert_eq!(cfg.site.announcement, "");
        assert_eq!(cfg.servers[0].id, "s01");
        assert_eq!(cfg.servers[0].name, "Mainserver 1");
        assert!(cfg.servers[1].disabled);
    }

    #[test]
    fn rejects_invalid_server_entries() {
        let cases = [
            r#"{"servers":[{"username":"","password":"p"}]}"#,
            r#"{"servers":[{"username":"a:b","password":"p"}]}"#,
            r#"{"servers":[{"username":"s01","password":""}]}"#,
            r#"{"servers":[{"username":"s01","password":"p"},{"username":"s01","password":"q"}]}"#,
            r#"{"servers":[{"id":"dup","username":"s01","password":"p"},{"id":"dup","username":"s02","password":"q"}]}"#,
        ];
        for raw in cases {
            assert!(Config::from_json(raw).is_err(), "expected error for {raw}");
        }
    }
}
