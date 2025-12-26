use vvector::{Client, Server};

fn main() {
    // Example usage of the vvector library
    let mut server = Server::new("server1".to_string());
    let mut client = Client::new();
    
    // Read initial value
    let values = client.read_entry("mykey", &server);
    println!("Initial read: {:?}", values);
    
    // Write a value
    client.write_entry(&mut server, "mykey", "Hello, vvector!");
    
    // Read again
    client.read_entry("mykey", &server);
    let result = server.read_entry("mykey");
    println!("After write: {:?}", result.1);
    
    println!("\nRun tests with: cargo test");
}
