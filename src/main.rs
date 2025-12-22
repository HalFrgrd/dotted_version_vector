
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Version(u64);

impl Version {
    fn increment(&mut self) {
        self.0 += 1;
    }
}

#[derive(Debug, Clone)]
struct Entry {
    server_v_client_observed: Version,
    server_v_when_added: Version,
    value: String,
}

#[derive(Debug)]
struct Server {
    latest_v: Version,
    data: HashMap<String, Vec<Entry>>,
}

impl Server {
    fn new() -> Self {
        Server {
            latest_v: Version(0),
            data: HashMap::new(),
        }
    }

    fn write_entry(&mut self, key: &str, version_context: Version, value: &str) {
        // version context was what we passed to the client when they read from us

        self.latest_v.increment();
        let new_entry = Entry {
            server_v_client_observed: version_context,
            server_v_when_added: self.latest_v,
            value: value.to_string(),
        };
        match self.data.get_mut(key) {
            Some(versions) => {
                // see if this entry replaces any existing versions
                // retain entries that are not dominated by the new entry
                versions.retain(|entry| {
                    entry.server_v_when_added.0 > new_entry.server_v_client_observed.0
                });
                versions.push(new_entry);
            }
            None => {
                self.data.insert(key.to_string(), vec![new_entry]);
            }
        }
    }

    fn read_entry(&self, key: &str) -> (Version, Option<Vec<String>>) {
        // return version context and all concurrent values
        (
            self.latest_v,
            self.data
                .get(key)
                .map(|versions| versions.iter().map(|entry| entry.value.clone()).collect()),
        )
    }
}

struct Client {
    last_seen_version: Version,
}

impl Client {
    fn new() -> Self {
        Client {
            last_seen_version: Version(0),
        }
    }

    fn read_entry(&mut self, key: &str, server: &Server) -> Option<Vec<String>> {
        let (latest_v, values) = server.read_entry(key);
        self.last_seen_version = latest_v;
        values
    }

    fn write_entry(&mut self, server: &mut Server, key: &str, value: &str) {
        server.write_entry(key, self.last_seen_version, value);
    }
}

fn main() {
    println!("Run tests with: cargo test");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_concurrent_writes() {
        let mut server = Server::new();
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
        assert!(values.contains(&"10".to_string()), "Should contain c1's value");
        assert!(values.contains(&"30".to_string()), "Should contain c3's value");
        assert!(!values.contains(&"20".to_string()), "c2's value should be dominated");
        
        dbg!("{:?}", &server);
    }

    #[test]
    fn test_two_clients_concurrent_writes() {
        let mut server = Server::new();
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
        assert!(values.contains(&"client1".to_string()), "Should contain client1's value");
        assert!(values.contains(&"client2".to_string()), "Should contain client2's value");
    }

    #[test]
    fn test_single_client_concurrent_writes() {
        let mut server = Server::new();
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
        assert!(values.contains(&"first".to_string()), "Should contain first write");
        assert!(values.contains(&"second".to_string()), "Should contain second write");
    }

    
}
