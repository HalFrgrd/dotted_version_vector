use std::collections::HashMap;
use std::fmt;

use crate::ServerId;

#[derive(Clone, Copy, Hash, PartialEq, Eq)]
pub struct Version(pub(crate) u64);

impl fmt::Debug for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Ver({})", self.0)
    }
}

impl Version {
    pub(crate) fn increment(&mut self) {
        self.0 += 1;
    }

    pub(crate) fn dominates(&self, other: &Version) -> bool {
        self.0 > other.0
    }

    pub(crate) fn knew_of(&self, other: &Version) -> bool {
        self.0 >= other.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Dot {
    pub(crate) server_id: ServerId,
    pub(crate) version: Version,
}

impl Dot {
    pub(crate) fn new(server_id: ServerId) -> Self {
        Dot {
            server_id,
            version: Version(0),
        }
    }
}

#[derive(Clone)]
pub struct VerVec {
    // map from server id to latest known version of that server
    pub(crate) versions: HashMap<ServerId, Version>,
}

impl fmt::Debug for VerVec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "VerVec{{")?;
        let mut first = true;
        for (server_id, version) in &self.versions {
            if !first {
                write!(f, ", ")?;
            }
            write!(f, "{}:{:?}", server_id, version)?;
            first = false;
        }
        write!(f, "}}")
    }
}

impl VerVec {
    pub fn new() -> Self {
        VerVec {
            versions: HashMap::new(),
        }
    }

    pub(crate) fn get_server_ver(&self, server_id: &str) -> Version {
        *self.versions.get(server_id).unwrap_or(&Version(0))
    }

    pub(crate) fn knew_of(&self, other: &VerVec) -> bool {
        for (server_id, other_version) in &other.versions {
            let self_version = self.get_server_ver(server_id);
            if !self_version.knew_of(other_version) {
                return false;
            }
        }
        true
    }

    pub(crate) fn knew_of_dot(&self, dot: &Dot) -> bool {
        let self_version = self.get_server_ver(&dot.server_id);
        self_version.knew_of(&dot.version)
    }

    pub(crate) fn is_identical(&self, other: &VerVec) -> bool {
        self.versions == other.versions
    }

    pub(crate) fn update(&mut self, other: &VerVec) {
        for (server_id, other_version) in &other.versions {
            let self_version = self.get_server_ver(server_id);
            if other_version.dominates(&self_version) {
                self.versions.insert(server_id.clone(), *other_version);
            }
        }
    }

    pub(crate) fn strictly_update_server(&mut self, server_id: &str, new_version: Version) {
        let self_version = self.get_server_ver(server_id);
        assert!(
            new_version.dominates(&self_version),
            "New version must strictly dominate the current version"
        );
        self.versions.insert(server_id.to_string(), new_version);
    }

    pub(crate) fn increment(&mut self, server_id: &str) {
        let version = self
            .versions
            .entry(server_id.to_string())
            .or_insert(Version(0));
        version.increment();
    }
}
