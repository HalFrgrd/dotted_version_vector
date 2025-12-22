#![allow(unused)]

use std::collections::HashMap;

#[derive(Debug, Clone, Copy, Hash)]
struct Version(u64);

impl Version {
    fn increment(&mut self) {
        self.0 += 1;
    }

    fn dominates(&self, other: &Version) -> bool {
        self.0 > other.0
    }
}

#[derive(Debug, Clone)]
struct VerVec {
    // map from server id to latest known version of that server
    versions: HashMap<String, Version>,
}

impl VerVec {
    fn new() -> Self {
        VerVec {
            versions: HashMap::new(),
        }
    }

    fn get_v_for_server(&self, server_id: &str) -> Version {
        *self.versions.get(server_id).unwrap_or(&Version(0))
    }

    fn dominates(&self, other: &VerVec) -> bool {
        for (server_id, other_version) in &other.versions {
            let self_version = self.get_v_for_server(server_id);
            if !self_version.dominates(other_version) {
                return false;
            }
        }
        true
    }

    fn update(&mut self, other: &VerVec) {
        for (server_id, other_version) in &other.versions {
            let self_version = self.get_v_for_server(server_id);
            if other_version.dominates(&self_version) {
                self.versions.insert(server_id.clone(), *other_version);
            }
        }
    }

    fn increment(&mut self, server_id: &str) {
        let version = self
            .versions
            .entry(server_id.to_string())
            .or_insert(Version(0));
        version.increment();
    }
}

#[derive(Debug, Clone)]
struct Entry {
    server_v_client_observed: VerVec,
    server_v_when_added: VerVec,
    value: String,
}

#[derive(Debug)]
struct Server {
    server_id: String,
    latest_v: VerVec,
    data: HashMap<String, Vec<Entry>>,
}

impl Server {
    fn new(server_id: String) -> Self {
        let mut vvec = VerVec::new();
        vvec.versions.insert(server_id.clone(), Version(0));
        Server {
            server_id,
            latest_v: vvec,
            data: HashMap::new(),
        }
    }

    fn write_entry(&mut self, key: &str, version_context: VerVec, value: &str) {
        // version context was what we passed to the client when they read from us

        self.latest_v.update(&version_context);
        self.latest_v.increment(&self.server_id);
        let new_entry = Entry {
            server_v_client_observed: version_context,
            server_v_when_added: self.latest_v.clone(),
            value: value.to_string(),
        };
        match self.data.get_mut(key) {
            Some(versions) => {
                // see if this entry replaces any existing versions
                // retain entries that are not dominated by the new entry
                versions.retain(|entry| {
                    entry
                        .server_v_when_added
                        .dominates(&new_entry.server_v_client_observed)
                });
                versions.push(new_entry);
            }
            None => {
                self.data.insert(key.to_string(), vec![new_entry]);
            }
        }
    }

    fn read_entry(&self, key: &str) -> (VerVec, Option<Vec<String>>) {
        // return version context and all concurrent values
        (
            self.latest_v.clone(),
            self.data
                .get(key)
                .map(|versions| versions.iter().map(|entry| entry.value.clone()).collect()),
        )
    }
}

struct Client {
    last_seen_version: Option<VerVec>,
}

impl Client {
    fn new() -> Self {
        Client {
            last_seen_version: None,
        }
    }

    fn read_entry(&mut self, key: &str, server: &Server) -> Option<Vec<String>> {
        let (latest_v, values) = server.read_entry(key);
        self.last_seen_version = Some(latest_v);
        values
    }

    fn write_entry(&mut self, server: &mut Server, key: &str, value: &str) {
        server.write_entry(
            key,
            self.last_seen_version
                .as_ref()
                .expect("should have read before writing")
                .clone(),
            value,
        );
    }
}

fn main() {
    println!("Run tests with: cargo test");
}

#[cfg(test)]
mod tests {
    use std::result;

    use super::*;

    // vvec dominates test
    #[test]
    fn test_vvec_dominates() {
        let mut v1 = VerVec::new();
        v1.versions.insert("server1".to_string(), Version(20));
        v1.versions.insert("server2".to_string(), Version(20));

        let mut v2 = VerVec::new();
        v2.versions.insert("server1".to_string(), Version(1));
        v2.versions.insert("server2".to_string(), Version(1));
        assert!(v1.dominates(&v2), "v1 should dominate v2");
    }

    #[test]
    fn test_vvec_dominates_non_overlapping() {
        let mut v1 = VerVec::new();
        v1.versions.insert("server1".to_string(), Version(20));
        v1.versions.insert("server2".to_string(), Version(20));

        let mut v2 = VerVec::new();
        v2.versions.insert("server2".to_string(), Version(1));
        v2.versions.insert("server3".to_string(), Version(1));
        assert!(
            !v1.dominates(&v2),
            "v1 and v2 have no overlapping servers, so v1 should be concurrent with v2"
        );
    }

    // singke server, multiple clients writing concurrently
    #[test]
    fn test_concurrent_writes() {
        let mut server = Server::new("server1".to_string());
        let mut c1 = Client::new();
        let mut c2 = Client::new();
        let mut c3 = Client::new();

        c2.read_entry("x", &server);
        c3.read_entry("x", &server);
        c2.write_entry(&mut server, "x", "20");
        c1.read_entry("x", &server);
        c3.write_entry(&mut server, "x", "30");
        dbg!("{:?}", &server);
        c1.write_entry(&mut server, "x", "10"); // should be concurrent with c3. should dominate c2.

        // c1's write should be concurrent with c3 (both saw version 0) and dominate c2
        let result = server.read_entry("x");
        let values = result.1.unwrap();
        assert_eq!(values.len(), 2, "Should have 2 concurrent entries");
        assert!(
            values.contains(&"10".to_string()),
            "Should contain c1's value"
        );
        assert!(
            values.contains(&"30".to_string()),
            "Should contain c3's value"
        );
        assert!(
            !values.contains(&"20".to_string()),
            "c2's value should be dominated"
        );

        dbg!("{:?}", &server);
    }

    #[test]
    fn test_two_clients_concurrent_writes() {
        let mut server = Server::new("server1".to_string());
        let mut c1 = Client::new();
        let mut c2 = Client::new();

        // Both clients read at the same time (same version)
        c1.read_entry("x", &server);
        c2.read_entry("x", &server);

        // Both clients write with different values
        c1.write_entry(&mut server, "x", "client1");
        c2.write_entry(&mut server, "x", "client2");

        // Both writes should be concurrent since they saw the same version
        let result = server.read_entry("x");
        let values = result.1.unwrap();
        assert_eq!(values.len(), 2, "Should have 2 concurrent values");
        assert!(
            values.contains(&"client1".to_string()),
            "Should contain client1's value"
        );
        assert!(
            values.contains(&"client2".to_string()),
            "Should contain client2's value"
        );
    }

    #[test]
    fn test_single_client_concurrent_writes() {
        let mut server = Server::new("server1".to_string());
        let mut c1 = Client::new();

        // Client reads once
        c1.read_entry("x", &server);

        // Client writes twice without reading in between
        // Both writes use the same version context, so they should be concurrent
        c1.write_entry(&mut server, "x", "first");
        c1.write_entry(&mut server, "x", "second");

        // Both writes should be concurrent since they both used the same version context
        let result = server.read_entry("x");
        let values = result.1.unwrap();
        assert_eq!(values.len(), 2, "Should have 2 concurrent values");
        assert!(
            values.contains(&"first".to_string()),
            "Should contain first write"
        );
        assert!(
            values.contains(&"second".to_string()),
            "Should contain second write"
        );
    }

    // multiple servers, multiple clients
    #[test]
    fn test_multiple_servers_multiple_clients() {
        // from the Dotted Version Vectors paper by Preguiça et al.

        const KEY: &str = "k";

        let mut serverA = Server::new("serverA".to_string());
        let mut serverB = Server::new("serverB".to_string());

        let mut client1 = Client::new();
        let mut client2 = Client::new();
        let mut client3 = Client::new();

        client1.read_entry(KEY, &serverB);
        client2.read_entry(KEY, &serverB);

        client3.read_entry(KEY, &serverB);
        client1.write_entry(&mut serverB, KEY, "v (client1)");
        dbg!("{:?}", &serverB);
        client2.write_entry(&mut serverB, KEY, "w (client2)");
        dbg!("{:?}", &serverB);
        client3.write_entry(&mut serverA, KEY, "x (client3)");
        dbg!("{:?}", &serverA);

        let result = serverB.read_entry(KEY);
        let values = result.1.unwrap();
        assert_eq!(values.len(), 2, "Should have 2 concurrent entries");
        assert!(
            values.contains(&"v (client1)".to_string()),
            "Should contain 'v (client1)'"
        );
        assert!(
            values.contains(&"w (client2)".to_string()),
            "Should contain 'w (client2)'"
        );

        client1.read_entry(KEY, &serverA);
        client1.write_entry(&mut serverA, KEY, "y (client1)");
        dbg!("{:?}", &serverA);

        let result = serverA.read_entry(KEY);
        let values = result.1.unwrap();
        assert_eq!(values.len(), 1, "Should have 1 concurrent entries");
        assert!(
            values.contains(&"y (client1)".to_string()),
            "Should contain 'y (client1)'"
        );

        // assert!(false);
    }

    // Test cross-server synchronization with causal ordering
    #[test]
    fn test_cross_server_causality() {
        const KEY: &str = "data";

        let mut server1 = Server::new("server1".to_string());
        let mut server2 = Server::new("server2".to_string());
        let mut server3 = Server::new("server3".to_string());

        let mut client_a = Client::new();
        let mut client_b = Client::new();
        let mut client_c = Client::new();

        // Client A writes to server1
        client_a.read_entry(KEY, &server1);
        client_a.write_entry(&mut server1, KEY, "A1");

        // Client B reads from server1 (sees A1), then writes to server2
        client_b.read_entry(KEY, &server1);
        client_b.write_entry(&mut server2, KEY, "B1");

        // Client C reads from server2 (sees B1), then writes to server3
        client_c.read_entry(KEY, &server2);
        client_c.write_entry(&mut server3, KEY, "C1");

        // Now client A reads from server3 and writes back to server1
        // This should dominate A1 since it causally follows it
        client_a.read_entry(KEY, &server3);
        client_a.write_entry(&mut server1, KEY, "A2");

        // Server1 should only have A2 (which dominates A1)
        let result = server1.read_entry(KEY);
        let values = result.1.unwrap();
        assert_eq!(values.len(), 1, "Should have 1 entry after causally ordered writes");
        assert!(
            values.contains(&"A2".to_string()),
            "Should contain A2 which dominates A1"
        );
        assert!(
            !values.contains(&"A1".to_string()),
            "A1 should be dominated by A2"
        );
    }

    // Test network partition scenario with concurrent writes
    #[test]
    fn test_network_partition_concurrent_writes() {
        const KEY: &str = "counter";

        let mut server_east = Server::new("east".to_string());
        let mut server_west = Server::new("west".to_string());

        let mut client1 = Client::new();
        let mut client2 = Client::new();
        let mut client3 = Client::new();

        // Initial state: all clients read empty value
        client1.read_entry(KEY, &server_east);
        client2.read_entry(KEY, &server_east);
        client3.read_entry(KEY, &server_west);

        // Simulating partition: clients 1&2 write to east, client 3 writes to west
        client1.write_entry(&mut server_east, KEY, "east_v1");
        client2.write_entry(&mut server_east, KEY, "east_v2");
        client3.write_entry(&mut server_west, KEY, "west_v1");

        // Both east writes should be concurrent
        let east_result = server_east.read_entry(KEY);
        let east_values = east_result.1.unwrap();
        assert_eq!(east_values.len(), 2, "East server should have 2 concurrent values");
        assert!(east_values.contains(&"east_v1".to_string()));
        assert!(east_values.contains(&"east_v2".to_string()));

        // West should have its own value
        let west_result = server_west.read_entry(KEY);
        let west_values = west_result.1.unwrap();
        assert_eq!(west_values.len(), 1);
        assert!(west_values.contains(&"west_v1".to_string()));

        // Partition heals: client reads from both servers and reconciles
        let mut reconciler = Client::new();
        reconciler.read_entry(KEY, &server_east);
        reconciler.read_entry(KEY, &server_west);
        
        // Reconciler writes merged value to east
        reconciler.write_entry(&mut server_east, KEY, "reconciled");

        // After reconciliation, all previous values should be dominated
        let final_result = server_east.read_entry(KEY);
        let final_values = final_result.1.unwrap();
        assert_eq!(final_values.len(), 1, "After reconciliation should have 1 value");
        assert!(final_values.contains(&"reconciled".to_string()));
        assert!(!final_values.contains(&"east_v1".to_string()), "Old values should be dominated");
        assert!(!final_values.contains(&"east_v2".to_string()), "Old values should be dominated");
    }

    
}
