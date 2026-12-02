use crate::config::Server;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, PoisonError, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};
use subtle::ConstantTimeEq;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IpFamily {
    V4,
    V6,
}

impl IpFamily {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::V4 => "v4",
            Self::V6 => "v6",
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::V4 => "IPv4",
            Self::V6 => "IPv6",
        }
    }
}

#[allow(clippy::struct_excessive_bools, clippy::struct_field_names)]
#[derive(Debug, Clone, Serialize)]
pub struct Node {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub node_type: String,
    pub host: String,
    pub location: String,
    pub connected: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub connected_via: String,
    pub last_seen: i64,
    pub uptime: i64,
    pub load: f64,
    pub network_rx: i64,
    pub network_tx: i64,
    pub network_in: i64,
    pub network_out: i64,
    pub memory_total: i64,
    pub memory_used: i64,
    pub swap_total: i64,
    pub swap_used: i64,
    pub hdd_total: i64,
    pub hdd_used: i64,
    pub cpu: f64,
    pub online4: bool,
    pub online6: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub custom: String,
    #[serde(skip)]
    pub username: String,
    #[serde(skip)]
    pub disabled: bool,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Update {
    pub uptime: Option<i64>,
    pub load: Option<f64>,
    pub network_rx: Option<i64>,
    pub network_tx: Option<i64>,
    pub network_in: Option<i64>,
    pub network_out: Option<i64>,
    pub memory_total: Option<i64>,
    pub memory_used: Option<i64>,
    pub swap_total: Option<i64>,
    pub swap_used: Option<i64>,
    pub hdd_total: Option<i64>,
    pub hdd_used: Option<i64>,
    pub cpu: Option<f64>,
    pub online4: Option<bool>,
    pub online6: Option<bool>,
    pub custom: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ConnectError {
    AlreadyConnected,
    Unknown,
}

#[derive(Clone)]
pub struct SharedHub {
    inner: Arc<RwLock<Hub>>,
}

impl SharedHub {
    #[must_use]
    pub fn new(servers: &[Server]) -> Self {
        Self {
            inner: Arc::new(RwLock::new(Hub::new(servers))),
        }
    }

    #[must_use]
    pub fn authenticate(&self, username: &str, password: &str) -> Option<(usize, String, String)> {
        self.inner
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .authenticate(username, password)
    }

    pub fn connect(&self, index: usize, via: IpFamily) -> Result<(), ConnectError> {
        self.inner
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .connect(index, via)
    }

    pub fn disconnect(&self, index: usize) {
        self.inner
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .disconnect(index);
    }

    pub fn update(&self, index: usize, update: &Update) {
        self.inner
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .update(index, update);
    }

    #[must_use]
    pub fn snapshot(&self) -> Vec<Node> {
        self.inner
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .snapshot()
    }

    #[must_use]
    pub fn find(&self, id: &str) -> Option<Node> {
        self.inner
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .find(id)
    }
}

pub struct Hub {
    nodes: Vec<Node>,
    by_id: HashMap<String, usize>,
    by_user: HashMap<String, (usize, String)>,
}

impl Hub {
    #[must_use]
    pub fn new(servers: &[Server]) -> Self {
        let mut nodes = Vec::with_capacity(servers.len());
        let mut by_id = HashMap::with_capacity(servers.len());
        let mut by_user = HashMap::with_capacity(servers.len());

        for server in servers {
            let index = nodes.len();
            let node = Node {
                id: server.id.clone(),
                name: server.name.clone(),
                node_type: server.node_type.clone(),
                host: server.host.clone(),
                location: server.location.clone(),
                connected: false,
                connected_via: String::new(),
                last_seen: 0,
                uptime: 0,
                load: 0.0,
                network_rx: 0,
                network_tx: 0,
                network_in: 0,
                network_out: 0,
                memory_total: 0,
                memory_used: 0,
                swap_total: 0,
                swap_used: 0,
                hdd_total: 0,
                hdd_used: 0,
                cpu: 0.0,
                online4: false,
                online6: false,
                custom: String::new(),
                username: server.username.clone(),
                disabled: server.disabled,
            };
            by_id.insert(node.id.clone(), index);
            by_user.insert(server.username.clone(), (index, server.password.clone()));
            nodes.push(node);
        }

        Self {
            nodes,
            by_id,
            by_user,
        }
    }

    /// Returns `(node_index, node_id, username)` on success.
    #[must_use]
    pub fn authenticate(&self, username: &str, password: &str) -> Option<(usize, String, String)> {
        let &(index, ref stored) = self.by_user.get(username)?;
        let node = self.nodes.get(index)?;
        if node.disabled {
            return None;
        }
        if password.as_bytes().ct_eq(stored.as_bytes()).unwrap_u8() == 1 {
            Some((index, node.id.clone(), node.username.clone()))
        } else {
            None
        }
    }

    pub fn connect(&mut self, index: usize, via: IpFamily) -> Result<(), ConnectError> {
        let node = self.nodes.get_mut(index).ok_or(ConnectError::Unknown)?;
        if node.disabled {
            return Err(ConnectError::Unknown);
        }
        if node.connected {
            return Err(ConnectError::AlreadyConnected);
        }
        node.connected = true;
        node.connected_via = via.as_str().to_string();
        node.last_seen = now_unix();
        match via {
            IpFamily::V4 => node.online4 = true,
            IpFamily::V6 => node.online6 = true,
        }
        Ok(())
    }

    pub fn disconnect(&mut self, index: usize) {
        if let Some(node) = self.nodes.get_mut(index) {
            node.connected = false;
            node.connected_via.clear();
            node.online4 = false;
            node.online6 = false;
            node.last_seen = now_unix();
        }
    }

    pub fn update(&mut self, index: usize, update: &Update) {
        let Some(node) = self.nodes.get_mut(index) else {
            return;
        };
        if !node.connected {
            return;
        }

        if let Some(value) = update.uptime {
            node.uptime = value.max(0);
        }
        if let Some(value) = update.load
            && value.is_finite()
        {
            node.load = value;
        }
        if let Some(value) = update.network_rx {
            node.network_rx = value.max(0);
        }
        if let Some(value) = update.network_tx {
            node.network_tx = value.max(0);
        }
        if let Some(value) = update.network_in {
            node.network_in = value.max(0);
        }
        if let Some(value) = update.network_out {
            node.network_out = value.max(0);
        }
        if let Some(value) = update.memory_total {
            node.memory_total = value.max(0);
        }
        if let Some(value) = update.memory_used {
            node.memory_used = value.max(0);
        }
        if let Some(value) = update.swap_total {
            node.swap_total = value.max(0);
        }
        if let Some(value) = update.swap_used {
            node.swap_used = value.max(0);
        }
        if let Some(value) = update.hdd_total {
            node.hdd_total = value.max(0);
        }
        if let Some(value) = update.hdd_used {
            node.hdd_used = value.max(0);
        }
        if let Some(value) = update.cpu
            && value.is_finite()
        {
            node.cpu = value.clamp(0.0, 100.0);
        }
        if let Some(value) = &update.custom {
            node.custom.clone_from(value);
        }

        // The connection family is authoritative for its own online flag. The
        // client reports the *other* family, matching the original protocol.
        if let Some(value) = update.online4
            && node.connected_via == IpFamily::V6.as_str()
        {
            node.online4 = value;
        }
        if let Some(value) = update.online6
            && node.connected_via == IpFamily::V4.as_str()
        {
            node.online6 = value;
        }

        node.last_seen = now_unix();
    }

    #[must_use]
    pub fn snapshot(&self) -> Vec<Node> {
        self.nodes
            .iter()
            .filter(|node| !node.disabled)
            .cloned()
            .collect()
    }

    #[must_use]
    pub fn find(&self, id: &str) -> Option<Node> {
        self.by_id
            .get(id)
            .and_then(|&index| self.nodes.get(index))
            .filter(|node| !node.disabled)
            .cloned()
    }
}

#[must_use]
pub fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_servers() -> Vec<Server> {
        vec![
            Server {
                id: "s01".to_string(),
                username: "s01".to_string(),
                password: "secret".to_string(),
                name: "Node 1".to_string(),
                node_type: "KVM".to_string(),
                host: String::new(),
                location: "HK".to_string(),
                disabled: false,
            },
            Server {
                id: "hidden".to_string(),
                username: "hidden".to_string(),
                password: "secret".to_string(),
                name: "Hidden".to_string(),
                node_type: "KVM".to_string(),
                host: String::new(),
                location: "Nowhere".to_string(),
                disabled: true,
            },
        ]
    }

    #[test]
    fn authenticate_rejects_wrong_password_and_disabled_nodes() {
        let hub = Hub::new(&sample_servers());
        assert!(hub.authenticate("s01", "secret").is_some());
        assert!(hub.authenticate("s01", "wrong").is_none());
        assert!(hub.authenticate("hidden", "secret").is_none());
        assert!(hub.authenticate("unknown", "secret").is_none());
    }

    #[test]
    fn connect_enforces_single_session_and_family_authority() {
        let mut hub = Hub::new(&sample_servers());
        assert_eq!(hub.connect(0, IpFamily::V4), Ok(()));
        assert_eq!(
            hub.connect(0, IpFamily::V4),
            Err(ConnectError::AlreadyConnected)
        );
        assert_eq!(hub.connect(1, IpFamily::V4), Err(ConnectError::Unknown));

        hub.update(
            0,
            &Update {
                uptime: Some(120),
                cpu: Some(150.0),
                load: Some(f64::NAN),
                online4: Some(false),
                online6: Some(true),
                ..Update::default()
            },
        );
        let node = hub.find("s01").expect("node exists");
        assert!(node.connected);
        assert!(node.online4);
        assert!(node.online6);
        assert!((node.cpu - 100.0).abs() < f64::EPSILON);
        assert!((node.load - 0.0).abs() < f64::EPSILON);

        hub.disconnect(0);
        let node = hub.find("s01").expect("node exists");
        assert!(!node.connected);
        assert!(!node.online4);
        assert!(!node.online6);
    }

    #[test]
    fn snapshot_hides_disabled_nodes() {
        let hub = Hub::new(&sample_servers());
        let nodes = hub.snapshot();
        assert_eq!(nodes.len(), 1);
        assert_eq!(nodes[0].id, "s01");
        assert!(hub.find("hidden").is_none());
    }
}
