//! Confirms messages that a tool returns, once Claude Code has them. A call can
//! be cancelled, or the server stopped, before that. Then they come again.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use murmur_client::Client;
use rmcp::{
    RoleServer,
    model::{JsonRpcMessage, RequestId},
    service::{RequestContext, RxJsonRpcMessage, TxJsonRpcMessage},
    transport::Transport,
};
use tokio::sync::oneshot;

/// How long writing an answer may take. The SDK does not say whether a call
/// ended because it was cancelled or because its answer is being written.
const WRITING: Duration = Duration::from_secs(5);

/// Calls whose answers contain messages.
#[derive(Clone, Default)]
pub(crate) struct Unwritten(Arc<Mutex<HashMap<RequestId, oneshot::Sender<()>>>>);

impl Unwritten {
    /// Confirms the messages on `client` once the call has been answered.
    pub(crate) fn expect(&self, call: &RequestContext<RoleServer>, mut client: Client) {
        let (written, is_written) = oneshot::channel();
        self.lock().insert(call.id.clone(), written);
        let (unwritten, id, ended) = (self.clone(), call.id.clone(), call.ct.clone());
        tokio::spawn(async move {
            let too_late = async {
                ended.cancelled().await;
                tokio::time::sleep(WRITING).await;
            };
            tokio::select! {
                Ok(()) = is_written => client.received().await,
                () = too_late => {
                    unwritten.lock().remove(&id);
                }
            }
        });
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<RequestId, oneshot::Sender<()>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Notices when an answer has been written.
pub(crate) struct Watched<T> {
    pub(crate) transport: T,
    pub(crate) unwritten: Unwritten,
}

impl<T: Transport<RoleServer>> Transport<RoleServer> for Watched<T> {
    type Error = T::Error;

    fn send(
        &mut self,
        item: TxJsonRpcMessage<RoleServer>,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send + 'static {
        let written = match &item {
            JsonRpcMessage::Response(response) => self.unwritten.lock().remove(&response.id),
            _ => None,
        };
        let sent = self.transport.send(item);
        async move {
            let result = sent.await;
            if let Some(written) = written.filter(|_| result.is_ok()) {
                let _ = written.send(());
            }
            result
        }
    }

    fn receive(&mut self) -> impl Future<Output = Option<RxJsonRpcMessage<RoleServer>>> + Send {
        self.transport.receive()
    }

    fn close(&mut self) -> impl Future<Output = Result<(), Self::Error>> + Send {
        self.transport.close()
    }
}
