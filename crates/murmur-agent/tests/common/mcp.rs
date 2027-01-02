//! Claude Code's end of the MCP connection.

use murmur_agent::{Context, For, serve_mcp_on};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream, ReadHalf, WriteHalf, split},
    task::JoinHandle,
};

pub struct Client {
    pub output: BufReader<ReadHalf<DuplexStream>>,
    pub input: Option<WriteHalf<DuplexStream>>,
    pub server: JoinHandle<Result<(), murmur_agent::AgentError>>,
    next: u32,
}

impl Client {
    pub fn start(context: &Context) -> Self {
        Self::with_space(context, 1 << 20)
    }

    /// As the router gets it.
    pub fn for_router(context: &Context) -> Self {
        Self::with(context, For::Router, 1 << 20)
    }

    /// As `start`. No more than this much can be written before it is read.
    pub fn with_space(context: &Context, bytes: usize) -> Self {
        Self::with(context, For::Agents, bytes)
    }

    fn with(context: &Context, whom: For, bytes: usize) -> Self {
        let (near, far) = tokio::io::duplex(bytes);
        let (far_in, far_out) = split(far);
        let (output, input) = split(near);
        Self {
            output: BufReader::new(output),
            input: Some(input),
            server: tokio::spawn(serve_mcp_on(context.clone(), whom, far_in, far_out)),
            next: 0,
        }
    }

    pub async fn write(&mut self, message: &Value) {
        let line = format!("{message}\n");
        self.input
            .as_mut()
            .unwrap()
            .write_all(line.as_bytes())
            .await
            .unwrap();
    }

    pub async fn read(&mut self) -> Value {
        let mut line = String::new();
        self.output.read_line(&mut line).await.unwrap();
        serde_json::from_str(&line).unwrap()
    }

    /// Sends a request and checks that the answer belongs to it.
    pub async fn raw(&mut self, method: &str, params: Value) -> Value {
        self.next += 1;
        let id = self.next;
        self.write(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))
            .await;
        let answer = self.read().await;
        assert_eq!(answer["id"], id);
        answer
    }

    pub async fn modern(&mut self, method: &str, mut params: Value) -> Value {
        params["_meta"] = meta();
        self.raw(method, params).await
    }

    /// Calls a tool and returns its text and whether it failed.
    pub async fn call(&mut self, name: &str, arguments: Value) -> (String, bool) {
        let params = json!({"name": name, "arguments": arguments});
        let result = &self.modern("tools/call", params).await["result"];
        assert_eq!(result["resultType"], "complete");
        let text = result["content"][0]["text"].as_str().unwrap().to_owned();
        (text, result["isError"] == true)
    }
}

pub fn meta() -> Value {
    json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientCapabilities": {},
    })
}
