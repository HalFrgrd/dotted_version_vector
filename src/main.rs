use std::collections::{HashMap, HashSet};
use std::rc::Rc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Version (u64);

impl Version {
    fn increment(&mut self) {
        self.0 += 1;
    }
}

#[derive(Debug, Clone)]
struct Entry {
    version_client_saw: Version,
    version_of_server_when_added: Version,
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

    fn add_entry(&mut self, key: &str, version_context: Version, value: &str) {
        // version context was what we passed to the client when they read from us
        
        self.latest_v.increment();
        let new_entry = Entry {
            version_client_saw: version_context,
            version_of_server_when_added: self.latest_v,
            value: value.to_string(),
        };
        match self.data.get_mut(key) {
            Some(versions) => {
            
                // see if this entry replaces any existing versions
                // retain entries that are not dominated by the new entry
                versions.retain(|entry| entry.version_client_saw.0 >= version_context.0);
                versions.push(new_entry);
            }
            None => {
                self.data.insert(
                    key.to_string(),
                    vec![new_entry],
                );
            }
        }
    }

    fn read_entry(&self, key: &str) -> (Version, Option<Vec<String>>) {
        (self.latest_v, self.data.get(key).map(|versions| versions.iter().map(|entry| entry.value.clone()).collect()))
    }
}

struct Client {
    server: Rc<Server>,
    last_seen_version: Version,
}

impl Client {
    fn new(server: Rc<Server>) -> Self {
        Client { server, last_seen_version: Version(0) }
    }

    fn read_entry(&mut self, key: &str) -> Option<Vec<String>> {
        let (latest_v, values) = self.server.read_entry(key);
        self.last_seen_version = latest_v;
        values
    }

    fn add_entry(&mut self, key: &str, value: &str) {
        Rc::get_mut(&mut self.server).unwrap().add_entry(key, self.last_seen_version, value);
    }
}

fn main() {
    let server = Rc::new(Server::new());
    let mut c1 = Client::new(Rc::clone(&server));
    let mut c2 = Client::new(Rc::clone(&server));
    c1.read_entry("x");
    c2.read_entry("x");
    c1.add_entry("x", "10");
    c2.add_entry("x", "20");
    dbg!("{:?}", server);
}
