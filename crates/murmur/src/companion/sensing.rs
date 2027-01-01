//! Tells the daemon when somebody used this computer last, each time that it asks. The
//! daemon may have no display, and only this part can see it.

use std::time::Duration;

use murmur_client::{Client, ClientError};
use murmur_proto::{Reply, Request, SoundAsk, SoundReply};

const RETRY: Duration = Duration::from_secs(5);

pub(super) async fn keep() {
    loop {
        // The daemon may be starting, or be an older one that does not ask.
        let _ = answer().await;
        tokio::time::sleep(RETRY).await;
    }
}

async fn answer() -> Result<(), ClientError> {
    let mut client = Client::connect(&murmur_client::default_path()).await?;
    let mut said = client.request(&Request::Sounds(SoundAsk::Desk)).await?;
    while let Reply::Sounds(SoundReply::Measure) = said {
        let used = tokio::task::spawn_blocking(murmur_desktop::sound::used).await;
        let ago = used.ok().flatten().map(|ago| ago.as_millis() as u64);
        said = client
            .request(&Request::Sounds(SoundAsk::Used { ago }))
            .await?;
    }
    Err(ClientError::Malformed)
}
