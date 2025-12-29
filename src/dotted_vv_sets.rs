use std::collections::HashMap;

use crate::ServerId;
use crate::common::{Dot, VerVec, Version};

#[derive(Debug)]
struct Siblings {
    top_vector: VerVec,
    entries: Vec<(Dot, String)>,
}

impl Siblings {
    fn new() -> Self {
        Siblings {
            // top_vector is the join of the dots and causal histories of all entries
            top_vector: VerVec::new(), // TODO: can this the join of causal histories? why do we need to also join dots?
            entries: Vec::new(),
        }
    }

    fn discard(&mut self, version_context: &VerVec) {
        self.entries
            .retain(|(dot, _)| !version_context.knew_of_dot(dot));
        self.top_vector.update(version_context);
    }

    pub fn add_entry(&mut self, dot: Dot, value: String) {
        self.top_vector
            .strictly_update_server(&dot.server_id, dot.version);
        self.entries.push((dot, value));
    }

    pub fn combine(&mut self, other: &Siblings) {
        dbg!(&self);
        dbg!(&other);

        // retain entries that are not dominated by the other entry
        self.entries.retain(|(self_dot, _)| {
            !other.top_vector.knew_of_dot(&self_dot)
                || other
                    .entries
                    .iter()
                    .any(|(other_dot, _)| other_dot == self_dot)
        });

        // Consider adding entries from the other sibling set
        for (other_dot, other_value) in &other.entries {
            // only add if not dominated by current top_vector
            if !self.top_vector.knew_of_dot(other_dot) {
                self.entries.push((other_dot.clone(), other_value.clone()));
            }
        }

        self.top_vector.update(&other.top_vector);
    }
}

#[derive(Debug)]
pub struct Server {
    server_id: ServerId,
    latest_version: Version,
    data: HashMap<String, Siblings>,
}

impl Server {
    pub fn new(server_id: ServerId) -> Self {
        Server {
            server_id: server_id.clone(),
            latest_version: Version(0),
            data: HashMap::new(),
        }
    }

    pub fn write_entry(&mut self, key: &str, version_context: VerVec, value: &str) {
        let concurrent_entries = self
            .data
            .entry(key.to_string())
            .or_insert_with(Siblings::new);
        concurrent_entries.discard(&version_context);

        self.latest_version.increment();
        let new_dot = Dot::new(self.server_id.clone(), self.latest_version);
        concurrent_entries.add_entry(new_dot, value.to_string());
    }

    pub fn read_entry(&self, key: &str) -> (VerVec, Vec<String>) {
        // return version context and all concurrent values
        let data = self.data.get(key);
        (
            data.map_or(VerVec::new(), |siblings| siblings.top_vector.clone()),
            data.map_or(Vec::new(), |siblings| {
                siblings
                    .entries
                    .iter()
                    .map(|(_, value)| value.clone())
                    .collect()
            }),
        )
    }

    pub fn gossip(&mut self, other: &Server) {
        for (key, other_entries) in &other.data {
            let my_entries = self.data.entry(key.clone()).or_insert_with(Siblings::new);
            my_entries.combine(other_entries);
        }
    }
}
