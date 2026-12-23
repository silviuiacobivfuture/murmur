//! Prints the machines murmur would look at on this tailnet.

#[tokio::main(flavor = "current_thread")]
async fn main() {
    match murmur_tailnet::Client::default().status().await {
        Ok(status) => {
            println!("this machine: {}", status.this.hostname);
            for node in status.candidates() {
                println!("candidate: {} ({})", node.hostname, node.os);
            }
        }
        Err(error) => eprintln!("{}", murmur_core::render(&error)),
    }
}
