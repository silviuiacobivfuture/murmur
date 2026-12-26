//! Measures round-trip latency and throughput over loopback.
//! Run with `--release`.

use std::{error::Error, sync::Arc, time::Instant};

use murmur_core::MachineId;
use murmur_net::{Accepted, Endpoint, MachineKey, Members, Port, read_frame, write_frame};

const PINGS: usize = 20_000;
const BULK: usize = 1024 * 1024 * 1024;

struct Everyone;

impl Members for Everyone {
    fn contains(&self, _: &MachineId) -> bool {
        true
    }
}

fn endpoint(seed: u8) -> Result<Endpoint, Box<dyn Error>> {
    let key = MachineKey::from_seed(&[seed; 32])?;
    let port = Port::bind("127.0.0.1:0".parse()?)?;
    Ok(port.open(key, Arc::new(Everyone)))
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let (a, b) = (endpoint(1)?, endpoint(2)?);
    let address = b.port().local_address()?;
    let id = MachineKey::from_seed(&[2; 32])?.id();
    b.serve(Some(&[7; 16]));

    let server = tokio::spawn(async move {
        let handshake = b.port().accept().await?;
        let Accepted::Member(peer) = handshake.complete().await.ok()?.accepted else {
            return None;
        };
        let (mut send, mut receive) = peer.connection.accept_bi().await.ok()?;
        let mut buffer = Vec::new();
        for _ in 0..PINGS {
            read_frame(&mut receive, &mut buffer).await.ok()?;
            write_frame(&mut send, &buffer).await.ok()?;
        }
        let mut bulk = peer.connection.accept_uni().await.ok()?;
        let mut total = 0;
        while let Some(chunk) = bulk.read_chunk(usize::MAX, true).await.ok()? {
            total += chunk.bytes.len();
        }
        write_frame(&mut send, &[1]).await.ok()?;
        peer.connection.closed().await;
        Some(total)
    });

    let started = Instant::now();
    let peer = a.connect(address, &[7; 16], id).await?;
    println!("connect: {:?}", started.elapsed());

    let (mut send, mut receive) = peer.connection.open_bi().await?;
    let mut buffer = Vec::new();
    let mut samples = Vec::with_capacity(PINGS);
    for _ in 0..PINGS {
        let started = Instant::now();
        write_frame(&mut send, &[7; 256]).await?;
        read_frame(&mut receive, &mut buffer).await?;
        samples.push(started.elapsed());
    }
    samples.sort_unstable();
    println!(
        "round trip, 256 B: p50 {:?}, p99 {:?}",
        samples[PINGS / 2],
        samples[PINGS * 99 / 100]
    );

    let chunk = vec![0; 1024 * 1024];
    let started = Instant::now();
    let mut bulk = peer.connection.open_uni().await?;
    for _ in 0..BULK / chunk.len() {
        bulk.write_all(&chunk).await?;
    }
    bulk.finish()?;
    read_frame(&mut receive, &mut buffer).await?;
    let seconds = started.elapsed().as_secs_f64();
    println!("bulk: {:.0} MB/s", BULK as f64 / 1e6 / seconds);
    peer.connection.close(0_u32.into(), b"");
    assert_eq!(server.await?, Some(BULK));
    Ok(())
}
