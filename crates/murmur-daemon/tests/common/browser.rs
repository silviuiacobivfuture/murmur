//! A browser on a paired phone, which talks to the real page.

use murmur_proto::{EntryId, Reply, Request};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};

use super::{Machine, pages::page_of};

pub struct Browser {
    pub host: String,
    cookie: String,
}

async fn post(host: &str, cookie: &str, path: &str, body: &str) -> (u16, String) {
    let request = format!(
        "POST /api/{path} HTTP/1.1\r\nHost: {host}\r\nOrigin: http://{host}\r\n\
         Cookie: {cookie}\r\nContent-Type: application/json\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let mut stream = TcpStream::connect(host).await.unwrap();
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).await.unwrap();
    let code = answer.split(' ').nth(1).unwrap().parse().unwrap();
    (code, answer)
}

impl Browser {
    /// Pairs a phone with the page of a machine that has no PIN yet.
    pub async fn pair(machine: &Machine, name: &str) -> Self {
        let host = page_of(machine).await;
        let Reply::PairCode { url, .. } = machine.ask(Request::PairPhone).await.unwrap() else {
            panic!("no code");
        };
        let code = url.split_once("#pair=").unwrap().1;
        let body = format!(r#"{{"code":"{code}","name":"{name}"}}"#);
        let (status, answer) = post(&host, "", "pair", &body).await;
        assert_eq!(status, 200, "{answer}");
        let mut lines = answer.lines();
        let cookie = lines.find_map(|line| line.strip_prefix("set-cookie: "));
        let cookie = cookie.unwrap().split(';').next().unwrap().to_owned();
        Self { host, cookie }
    }

    pub async fn post(&self, path: &str, body: &str) -> (u16, String) {
        post(&self.host, &self.cookie, path, body).await
    }

    /// Fails the test unless it worked.
    pub async fn done(&self, path: &str, body: &str) {
        let (status, answer) = self.post(path, body).await;
        assert_eq!(status, 204, "{path}: {answer}");
    }

    pub async fn answer(&self, id: EntryId, allow: bool) -> (u16, String) {
        let body = serde_json::json!({ "id": id, "allow": allow });
        self.post("answer", &body.to_string()).await
    }
}
