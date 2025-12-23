#![allow(unused)]

use std::collections::HashMap;
use std::{fmt, vec};

#[derive(Clone, Copy, Hash, PartialEq, Eq)]
struct Version(u64);

impl fmt::Debug for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Ver({})", self.0)
    }
}

impl Version {
    fn increment(&mut self) {
        self.0 += 1;
    }

    fn dominates(&self, other: &Version) -> bool {
        self.0 > other.0
    }

    fn knew_of(&self, other: &Version) -> bool {
        self.0 >= other.0
    }
}

#[derive(Clone)]
struct VerVec {
    // map from server id to latest known version of that server
    versions: HashMap<String, Version>,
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
            if other_version.dominates(&self_version) {
                return false;
            }
        }
        // at least one must be strictly greater
        for (server_id, self_version) in &self.versions {
            let other_version = other.get_v_for_server(server_id);
            if self_version.dominates(&other_version) {
                return true;
            }
        }
        // all equal
        false
    }

    fn knew_of(&self, other: &VerVec) -> bool {
        for (server_id, other_version) in &other.versions {
            let self_version = self.get_v_for_server(server_id);
            if !self_version.knew_of(other_version) {
                return false;
            }
        }
        true
    }

    fn is_identical(&self, other: &VerVec) -> bool {
        self.versions.len() == other.versions.len()
            && self
                .versions
                .iter()
                .all(|(server_id, version)| other.versions.get(server_id) == Some(version))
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
    ver_client_saw: VerVec,
    ver_when_added: VerVec,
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
            ver_when_added: self.latest_v.clone(),
            value: value.to_string(),
        };
        let concurent_entries = self.data.entry(key.to_string()).or_insert_with(Vec::new);

        // Get rid of entries that client knew of when writing this new entry
        concurent_entries.retain(|entry| !new_entry.ver_client_saw.knew_of(&entry.ver_when_added));
        concurent_entries.push(new_entry);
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

    fn gossip(&mut self, other: &Server) {
        println!(
            "Gossip: {} hearing gossip from {}",
            self.server_id, other.server_id
        );
        if self.latest_v.knew_of(&other.latest_v) {
            println!(
                "Gossip: {} already knew all from {}",
                self.server_id, other.server_id
            );
            return;
        }

        for (key, other_entries) in &other.data {
            let my_entries = self.data.entry(key.clone()).or_insert_with(Vec::new);
            for other_entry in other_entries {
                // retain entries that are not dominated by the other entry
                my_entries.retain(|entry| {
                    let retain = !other_entry.ver_client_saw.knew_of(&entry.ver_when_added);
                    if !retain {
                        println!(
                            "Retain check: Other entry {:?} knew of my entry {:?}",
                            other_entry.ver_client_saw, entry.ver_when_added
                        );
                    }
                    retain
                });

                let mut my_entries_that_knew_of_other_entry =
                    my_entries.iter().filter(|my_entry| {
                        my_entry.ver_client_saw.knew_of(&other_entry.ver_when_added)
                            || my_entry
                                .ver_when_added
                                .is_identical(&other_entry.ver_when_added)
                    });

                if my_entries_that_knew_of_other_entry.next().is_none() {
                    println!("Adding entry from gossip: {:?}", other_entry);
                    println!("Current entries for key '{}': {:?}", key, my_entries);
                    my_entries.push(other_entry.clone());
                }
            }
        }
        self.latest_v.update(&other.latest_v);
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

    fn test_gossip() {}

    fn check_concurrent_values(
        server: &Server,
        key: &str,
        expected_values: Vec<&str>,
        disallowed_values: Vec<&str>,
    ) {
        let result = server.read_entry(key);
        let values = result.1.unwrap();
        assert_eq!(
            values.len(),
            expected_values.len(),
            "Number of concurrent values does not match"
        );
        for expected in expected_values {
            assert!(
                values.contains(&expected.to_string()),
                "Expected value '{}' not found",
                expected
            );
        }
        for disallowed in disallowed_values {
            assert!(
                !values.contains(&disallowed.to_string()),
                "Disallowed value '{}' found",
                disallowed
            );
        }
    }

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
            "v1 and v2 have non overlapping servers, so v1 should be concurrent with v2"
        );
    }

    #[test]
    fn test_vvec_identical_not_dominate() {
        let mut v1 = VerVec::new();
        v1.versions.insert("server1".to_string(), Version(10));
        v1.versions.insert("server2".to_string(), Version(20));

        // Identical version vectors should not dominate each other
        assert!(
            !v1.dominates(&v1),
            "Identical version vectors should not dominate"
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
        c2.write_entry(&mut server, "x", "20 client2");
        c1.read_entry("x", &server);
        c3.write_entry(&mut server, "x", "30 client3");
        dbg!("{:?}", &server);
        c1.write_entry(&mut server, "x", "10 client1");

        dbg!("{:?}", &server);

        // c1's write should be concurrent with c3 (both saw version 0) and dominate c2
        check_concurrent_values(
            &server,
            "x",
            vec!["10 client1", "30 client3"],
            vec!["20 client2"],
        );
    }

    #[test]
    fn test_asd() {
        let mut server = Server::new("server1".to_string());
        let mut c1 = Client::new();
        let mut c2 = Client::new();

        c1.read_entry("x", &server);
        c2.read_entry("x", &server);

        c1.write_entry(&mut server, "x", "value1");
        dbg!("{:?}", &server);
        c1.read_entry("x", &server);
        c2.write_entry(&mut server, "x", "value2");
        dbg!("{:?}", &server);
        c1.write_entry(&mut server, "x", "value3");
        dbg!("{:?}", &server);
        //  assert!(false);

        check_concurrent_values(&server, "x", vec!["value2", "value3"], vec![]);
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
        check_concurrent_values(&server, "x", vec!["client1", "client2"], vec![]);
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
        check_concurrent_values(&server, "x", vec!["first", "second"], vec![]);
    }

    // multiple servers, multiple clients
    #[test]
    fn test_multiple_servers_multiple_clients() {
        // from the Dotted Version Vectors paper by Preguiça et al.

        const KEY: &str = "k";

        let mut server_a = Server::new("server_a".to_string());
        let mut server_b = Server::new("server_b".to_string());

        let mut client1 = Client::new();
        let mut client2 = Client::new();
        let mut client3 = Client::new();

        client1.read_entry(KEY, &server_b);
        client2.read_entry(KEY, &server_b);

        client3.read_entry(KEY, &server_b);
        client1.write_entry(&mut server_b, KEY, "v (client1)");
        dbg!("{:?}", &server_b);
        client2.write_entry(&mut server_b, KEY, "w (client2)");
        dbg!("{:?}", &server_b);
        client3.write_entry(&mut server_a, KEY, "x (client3)");
        dbg!("{:?}", &server_a);

        check_concurrent_values(
            &server_b,
            KEY,
            vec!["v (client1)", "w (client2)"],
            vec!["x (client3)"],
        );

        client1.read_entry(KEY, &server_a);
        client1.write_entry(&mut server_a, KEY, "y (client1)");
        dbg!("{:?}", &server_a);

        check_concurrent_values(&server_a, KEY, vec!["y (client1)"], vec!["x (client3)"]);

        server_a.gossip(&server_b);
        check_concurrent_values(
            &server_a,
            KEY,
            vec!["y (client1)", "v (client1)", "w (client2)"],
            vec![],
        );

        client2.read_entry(KEY, &server_b);
        client2.write_entry(&mut server_a, KEY, "z (client2)");
        check_concurrent_values(&server_a, KEY, vec!["y (client1)", "z (client2)"], vec![]);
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
        check_concurrent_values(&server1, KEY, vec!["A2"], vec!["A1"]);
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
        check_concurrent_values(&server_east, KEY, vec!["east_v1", "east_v2"], vec![]);

        // West should have its own value
        check_concurrent_values(&server_west, KEY, vec!["west_v1"], vec![]);

        // Partition heals: client reads from both servers and reconciles
        let mut reconciler = Client::new();
        reconciler.read_entry(KEY, &server_west);
        reconciler.write_entry(&mut server_east, KEY, "reconciled");

        //   dbg!("{:?}", &server_east);

        reconciler.read_entry(KEY, &server_east);
        reconciler.write_entry(&mut server_east, KEY, "reconciled");

        dbg!("{:?}", &server_east);

        // After reconciliation, all previous values should be dominated
        check_concurrent_values(
            &server_east,
            KEY,
            vec!["reconciled"],
            vec!["east_v1", "east_v2", "west_v1"],
        );

        //  check_concurrent_values(
        //      &server_west,
        //      KEY,
        //       vec!["reconciled"],
        //       vec!["east_v1", "east_v2", "west_v1"],
        //    );
    }

    #[test]
    fn test_gossip_sync_two_servers() {
        const KEY: &str = "k";

        let mut server_a = Server::new("server_a".to_string());
        let mut server_b = Server::new("server_b".to_string());

        let mut client = Client::new();

        // Client writes to server1
        client.read_entry(KEY, &server_a);
        client.write_entry(&mut server_a, KEY, "first_value");

        // Client reads from server1 (sees first_value)
        client.read_entry(KEY, &server_a);

        // Client writes to server2 (this should dominate the first write)
        client.write_entry(&mut server_b, KEY, "second_value");

        // Before gossip, servers have different values
        check_concurrent_values(&server_a, KEY, vec!["first_value"], vec![]);
        check_concurrent_values(&server_b, KEY, vec!["second_value"], vec![]);
        // Server_a gossips with server_b
        server_a.gossip(&server_b);

        // After gossip, server_a should only have second_value (which dominates first_value)
        check_concurrent_values(&server_a, KEY, vec!["second_value"], vec!["first_value"]);

        // Server_b gossips with server_a
        server_b.gossip(&server_a);

        // Both servers should have only the final version
        check_concurrent_values(&server_b, KEY, vec!["second_value"], vec!["first_value"]);

        // Check nothing changes on further gossip
        server_a.gossip(&server_b);
        check_concurrent_values(&server_a, KEY, vec!["second_value"], vec!["first_value"]);
        server_b.gossip(&server_a);
        check_concurrent_values(&server_b, KEY, vec!["second_value"], vec!["first_value"]);
    }

    #[test]
    fn test_identical_versions_different_entries() {
        const KEY: &str = "k";

        let mut server_a = Server::new("server_a".to_string());
        let mut server_b = Server::new("server_b".to_string());

        let mut client1 = Client::new();
        let mut client2 = Client::new();

        // Both clients read from their respective servers at the same initial state
        client1.read_entry(KEY, &server_a);
        client2.read_entry(KEY, &server_b);

        // Both clients write concurrently to different servers
        client1.write_entry(&mut server_a, KEY, "value_from_a");
        client2.write_entry(&mut server_b, KEY, "value_from_b");
        check_concurrent_values(&server_a, KEY, vec!["value_from_a"], vec![]);
        check_concurrent_values(&server_b, KEY, vec!["value_from_b"], vec![]);

        // After gossip, both servers should recognize both values as concurrent
        server_a.gossip(&server_b);
        dbg!(&server_a);

        check_concurrent_values(&server_a, KEY, vec!["value_from_a", "value_from_b"], vec![]);

        server_b.gossip(&server_a);
        dbg!(&server_b);

        check_concurrent_values(&server_b, KEY, vec!["value_from_a", "value_from_b"], vec![]);

        client1.read_entry(KEY, &server_a);
        client1.write_entry(&mut server_a, KEY, "reconciled_value");
        check_concurrent_values(&server_a, KEY, vec!["reconciled_value"], vec![]);

        server_b.gossip(&server_a);
        check_concurrent_values(&server_b, KEY, vec!["reconciled_value"], vec![]);
    }

    #[test]
    fn test_client_read_from_a_write_to_b() {
        const KEY: &str = "k";

        let mut server_a = Server::new("server_a".to_string());
        let mut server_b = Server::new("server_b".to_string());

        let mut client = Client::new();

        // Client writes to server_a
        client.read_entry(KEY, &server_a);
        client.write_entry(&mut server_a, KEY, "value sent to a");
        client.read_entry(KEY, &server_a);
        {
            let mut client_temp = Client::new();
            client_temp.read_entry(KEY, &server_b);
            client_temp.write_entry(&mut server_b, KEY, "other value in b");
        }

        // Client writes to server_b without reading from b
        client.write_entry(&mut server_b, KEY, "value sent to b");

        // After gossip, both servers should recognize both values as concurrent
        server_a.gossip(&server_b);
        dbg!(&server_a);

        check_concurrent_values(
            &server_a,
            KEY,
            vec!["other value in b", "value sent to b"],
            vec![],
        );
        check_concurrent_values(
            &server_b,
            KEY,
            vec!["other value in b", "value sent to b"],
            vec![],
        );
    }

    #[test]
    fn test_dotted_vv_scenario_1() {
        // https://github.com/ricardobcl/Dotted-Version-Vectors?tab=readme-ov-file#real-world-with-riak

        const KEY: &str = "k";

        let mut server = Server::new("server".to_string());

        let mut client_1 = Client::new();
        let mut client_2 = Client::new();
        client_2.read_entry(KEY, &server);
        client_1.read_entry(KEY, &server);

        client_1.write_entry(&mut server, KEY, "v1 from client 1");
        client_1.read_entry(KEY, &server);
        client_2.write_entry(&mut server, KEY, "v2 from client 2");

        client_1.write_entry(&mut server, KEY, "v3 from client 1");
        client_1.read_entry(KEY, &server);
        client_2.write_entry(&mut server, KEY, "v4 from client 2");

        client_1.write_entry(&mut server, KEY, "v5 from client 1");
        client_1.read_entry(KEY, &server);

        check_concurrent_values(
            &server,
            KEY,
            vec!["v5 from client 1", "v5 from client 1"],
            vec![],
        );
    }

    #[test]
    fn test_self_gossip_no_effect() {
        const KEY: &str = "k";
        let mut server = Server::new("server".to_string());
        let mut client = Client::new();
        client.read_entry(KEY, &server);
        client.write_entry(&mut server, KEY, "v");

        let mut server_clone = Server::new("server".to_string()); // same server id
        let mut client_clone = Client::new();
        client_clone.read_entry(KEY, &server_clone);
        client_clone.write_entry(&mut server_clone, KEY, "v");

        server.gossip(&server_clone);
        check_concurrent_values(&server, KEY, vec!["v"], vec![]);
    }
}
