use std::collections::HashMap;

use crate::common::{Dot, VerVec, Version};
use crate::ServerId;

#[derive(Debug, Clone)]
pub struct Entry {
    ver_client_saw: VerVec,
    dot: (ServerId, Version),
    value: String,
}

impl Entry {
    fn knew_of(&self, other: &Entry) -> bool {
        self.ver_client_saw
            .get_server_ver(&other.dot.0)
            .knew_of(&other.dot.1)
    }

    fn is_identical(&self, other: &Entry) -> bool {
        // Comparing dots should be sufficient to identify the same write
        // Each dot is globally unique

        if self.dot == other.dot {
            assert!(
                self.ver_client_saw.is_identical(&other.ver_client_saw),
                "Entries with same dot have different ver_client_saw"
            );

            assert!(
                self.value == other.value,
                "Entries with same dot have different values"
            );
        }

        self.dot == other.dot
    }
}

#[derive(Debug)]
pub struct Server {
    server_id: ServerId,
    latest_v: VerVec,
    data: HashMap<String, Vec<Entry>>,
}

impl Server {
    pub fn new(server_id: ServerId) -> Self {
        let mut vvec = VerVec::new();
        vvec.versions.insert(server_id.clone(), Version(0));
        Server {
            server_id,
            latest_v: vvec,
            data: HashMap::new(),
        }
    }

    pub fn write_entry(&mut self, key: &str, version_context: VerVec, value: &str) {
        // version context was what we passed to the client when they read

        if !self.latest_v.knew_of(&version_context) {
            println!("Client's version context is ahead of server's latest version");
        }

        self.latest_v.update(&version_context);

        // Only we increment our own server's version
        // If two entries across any servers have identical version vectors, then they are the same write some the same client
        self.latest_v.increment(&self.server_id);
        let new_entry = Entry {
            ver_client_saw: version_context,
            dot: (
                self.server_id.clone(),
                self.latest_v.get_server_ver(&self.server_id),
            ),
            value: value.to_string(),
        };
        let concurent_entries = self.data.entry(key.to_string()).or_insert_with(Vec::new);

        Self::combine(concurent_entries, &vec![new_entry]);
    }

    fn combine(a: &mut Vec<Entry>, b: &Vec<Entry>) {
        // Add entries from b into a, removing dominated entries
        for new_entry in b {
            // retain entries that are not dominated by the other entry
            a.retain(|entry| !new_entry.knew_of(&entry));

            let mut entries_that_knew_of_new_entry = a.iter().filter(|my_entry| {
                my_entry.knew_of(&new_entry) || my_entry.is_identical(&new_entry) // TODO: is this needed?
            });

            if entries_that_knew_of_new_entry.next().is_none() {
                a.push(new_entry.clone());
            }
        }
    }

    pub fn read_entry(&self, key: &str) -> (VerVec, Vec<String>) {
        // return version context and all concurrent values
        (
            self.latest_v.clone(),
            self.data
                .get(key)
                .map(|versions| versions.iter().map(|entry| entry.value.clone()).collect())
                .unwrap_or_else(Vec::new),
        )
    }

    pub fn gossip(&mut self, other: &Server) {
        if self.latest_v.knew_of(&other.latest_v) {
            // optimization, not strictly necessary
            return;
        }
        for (key, other_entries) in &other.data {
            let my_entries = self.data.entry(key.clone()).or_insert_with(Vec::new);
            Self::combine(my_entries, other_entries);
        }
        self.latest_v.update(&other.latest_v);
    }
}