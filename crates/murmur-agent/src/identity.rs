//! Finds out which agent a Claude instance is.

use std::path::Path;

use murmur_client::Client;
use murmur_core::Address;
use murmur_proto::{Reply, Request, Status};

use crate::{AgentError, context::status};

pub(crate) struct Identity {
    pub(crate) address: Address,
    pub(crate) status: Status,
}

/// Asks the daemon which agent this instance is. Fails if it is not enabled.
/// Call it for every use, because a rename changes the address.
pub(crate) async fn identify(
    client: &mut Client,
    claude_session: &str,
) -> Result<Identity, AgentError> {
    let request = Request::FindAgent {
        claude_session: claude_session.into(),
    };
    let address = address(client, &request).await?;
    let status = status(client).await?;
    Ok(Identity { address, status })
}

pub(crate) async fn enable(
    client: &mut Client,
    claude_session: &str,
    name: Option<murmur_core::Label>,
    title: Option<&str>,
    folder: &Path,
    switch: bool,
) -> Result<Address, AgentError> {
    let request = Request::EnableAgent {
        claude_session: claude_session.into(),
        name,
        title: title.map(Into::into),
        folder: folder.into(),
        switch,
    };
    address(client, &request).await
}

async fn address(client: &mut Client, request: &Request) -> Result<Address, AgentError> {
    match client.request(request).await? {
        Reply::Enabled { address } => Ok(address),
        _ => Err(AgentError::UnexpectedReply),
    }
}
