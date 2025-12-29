#![allow(unused)]

mod common;
mod dotted_vv;
mod dotted_vv_sets;

pub use common::{VerVec, Version};
pub use dotted_vv::Server;
// pub use dotted_vv_sets::Server;

pub type ServerId = String;
pub type Value = String;

pub struct Client {
    last_seen_version: Option<VerVec>,
}

impl Client {
    pub fn new() -> Self {
        Client {
            last_seen_version: None,
        }
    }

    pub fn read_entry(&mut self, key: &str, server: &Server) -> Vec<Value> {
        let (latest_v, values) = server.read_entry(key);
        self.last_seen_version = Some(latest_v);
        values
    }

    pub fn write_entry(&mut self, server: &mut Server, key: &str, value: &str) {
        server.write_entry(
            key,
            self.last_seen_version
                .as_ref()
                .expect("should have read before writing")
                .clone(),
            &value.to_string(),
        );
    }
}

#[cfg(test)]
mod tests {
    use std::result;

    use super::*;

    fn test_gossip() {}

    fn check_concurrent_values(server: &Server, key: &str, expected_values: Vec<&str>) {
        let result = server.read_entry(key);
        let values = result.1;

        let sorted_values = {
            let mut v = values.clone();
            v.sort();
            v
        };
        let sorted_expected = {
            let mut v: Vec<Value> = expected_values.iter().map(|s| s.to_string()).collect();
            v.sort();
            v
        };
        assert!(
            sorted_values == sorted_expected,
            "mismatched values: expected {:?}, got {:?}",
            expected_values,
            values
        );
    }

    // single server, multiple clients writing concurrently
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
        check_concurrent_values(&server, "x", vec!["10 client1", "30 client3"]);
    }

    #[test]
    fn test_asd() {
        const KEY: &str = "k";
        let mut server = Server::new("server1".to_string());
        let mut c1 = Client::new();
        let mut c2 = Client::new();

        c1.read_entry(KEY, &server);
        c2.read_entry(KEY, &server);

        c1.write_entry(&mut server, KEY, "value1");
        dbg!(&server);
        // c1.read_entry(KEY, &server);
        c2.write_entry(&mut server, KEY, "value2");
        dbg!(&server);
        // c1.write_entry(&mut server, KEY, "value3");
        // dbg!(&server);

        check_concurrent_values(&server, KEY, vec!["value1", "value2"]);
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
        check_concurrent_values(&server, "x", vec!["client1", "client2"]);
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
        dbg!(&server);
        c1.write_entry(&mut server, "x", "second");
        dbg!(&server);

        // Both writes should be concurrent since they both used the same version context
        check_concurrent_values(&server, "x", vec!["first", "second"]);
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

        check_concurrent_values(&server_b, KEY, vec!["v (client1)", "w (client2)"]);

        client1.read_entry(KEY, &server_a);
        client1.write_entry(&mut server_a, KEY, "y (client1)");
        dbg!("{:?}", &server_a);

        check_concurrent_values(&server_a, KEY, vec!["y (client1)"]);

        server_a.gossip(&server_b);
        check_concurrent_values(
            &server_a,
            KEY,
            vec!["y (client1)", "v (client1)", "w (client2)"],
        );

        client2.read_entry(KEY, &server_b);
        client2.write_entry(&mut server_a, KEY, "z (client2)");
        check_concurrent_values(&server_a, KEY, vec!["y (client1)", "z (client2)"]);
    }

    // Test cross-server synchronization with causal ordering
    #[test]
    fn test_cross_server_causality() {
        const KEY: &str = "k";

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
        check_concurrent_values(&server1, KEY, vec!["A2"]);
    }

    // Test network partition scenario with concurrent writes
    #[test]
    fn test_network_partition_concurrent_writes() {
        const KEY: &str = "k";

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
        check_concurrent_values(&server_east, KEY, vec!["east_v1", "east_v2"]);

        // West should have its own value
        check_concurrent_values(&server_west, KEY, vec!["west_v1"]);

        // Partition heals: client reads from both servers and reconciles
        let mut reconciler = Client::new();
        reconciler.read_entry(KEY, &server_west);
        reconciler.write_entry(&mut server_east, KEY, "reconciled");

        //   dbg!("{:?}", &server_east);

        reconciler.read_entry(KEY, &server_east);
        reconciler.write_entry(&mut server_east, KEY, "reconciled");

        dbg!("{:?}", &server_east);

        // After reconciliation, all previous values should be dominated
        check_concurrent_values(&server_east, KEY, vec!["reconciled"]);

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
        check_concurrent_values(&server_a, KEY, vec!["first_value"]);
        check_concurrent_values(&server_b, KEY, vec!["second_value"]);
        // Server_a gossips with server_b
        server_a.gossip(&server_b);

        // After gossip, server_a should only have second_value (which dominates first_value)
        check_concurrent_values(&server_a, KEY, vec!["second_value"]);

        // Server_b gossips with server_a
        server_b.gossip(&server_a);

        // Both servers should have only the final version
        check_concurrent_values(&server_b, KEY, vec!["second_value"]);

        // Check nothing changes on further gossip
        server_a.gossip(&server_b);
        check_concurrent_values(&server_a, KEY, vec!["second_value"]);
        server_b.gossip(&server_a);
        check_concurrent_values(&server_b, KEY, vec!["second_value"]);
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
        check_concurrent_values(&server_a, KEY, vec!["value_from_a"]);
        check_concurrent_values(&server_b, KEY, vec!["value_from_b"]);

        // After gossip, both servers should recognize both values as concurrent
        server_a.gossip(&server_b);
        dbg!(&server_a);

        check_concurrent_values(&server_a, KEY, vec!["value_from_a", "value_from_b"]);

        server_b.gossip(&server_a);
        dbg!(&server_b);

        check_concurrent_values(&server_b, KEY, vec!["value_from_a", "value_from_b"]);

        client1.read_entry(KEY, &server_a);
        client1.write_entry(&mut server_a, KEY, "reconciled_value");
        check_concurrent_values(&server_a, KEY, vec!["reconciled_value"]);

        server_b.gossip(&server_a);
        check_concurrent_values(&server_b, KEY, vec!["reconciled_value"]);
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

        check_concurrent_values(&server_a, KEY, vec!["other value in b", "value sent to b"]);
        check_concurrent_values(&server_b, KEY, vec!["other value in b", "value sent to b"]);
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

        check_concurrent_values(&server, KEY, vec!["v5 from client 1", "v4 from client 2"]);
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
        dbg!(&server);
        check_concurrent_values(&server, KEY, vec!["v"]);
    }

    #[test]
    fn test_multi_key_operations() {
        const KEY1: &str = "k1";
        const KEY2: &str = "k2";

        let mut server = Server::new("server".to_string());

        // write to key1 once
        {
            let mut client_temp = Client::new();
            client_temp.read_entry(KEY1, &server);
            client_temp.write_entry(&mut server, KEY1, "initial value");
        }

        // write to key2 a couple of times
        {
            let mut client_temp = Client::new();
            client_temp.read_entry(KEY2, &server);
            client_temp.write_entry(&mut server, KEY2, "value A");
            client_temp.read_entry(KEY2, &server);
            client_temp.write_entry(&mut server, KEY2, "value B");
        }
        // check_concurrent_values(&server, KEY2, vec!["value B"]); // not the point of this test

        // Read key2 then write to key1
        {
            let mut client_temp = Client::new();
            client_temp.read_entry(KEY2, &server);
            // client_temp.read_entry(KEY1, &server); // skip the read from key1
            client_temp.write_entry(&mut server, KEY1, "value C");
        }
        // the client didnt read from key1. So should the write to key1 be concurrent with the initial write?
        check_concurrent_values(&server, KEY1, vec!["value C"]);
        // the altnerative to expect is:
        // check_concurrent_values(&server, KEY1, vec!["initial value", "value C"]);

        // https://inria.hal.science/hal-01287733v1/document touches on it:
        // As we do not aim to track the causality between different keys [...] all data structures
        // in servers all data structures in servers that we will describe are per key.
    }
}
