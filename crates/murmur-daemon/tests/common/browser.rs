//! A browser on a phone that is signed in, which talks to the real page.

use std::time::Duration;

use murmur_proto::EntryId;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::sleep,
};

use super::{Machine, PASSWORD, pages::page_of};

pub struct Browser {
    pub host: String,
    cookie: String,
}

/// `None` if the page went away meanwhile.
async fn try_post(host: &str, cookie: &str, path: &str, body: &str) -> Option<(u16, String)> {
    let request = format!(
        "POST /api/{path} HTTP/1.1\r\nHost: {host}\r\nOrigin: http://{host}\r\n\
         Cookie: {cookie}\r\nContent-Type: application/json\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let mut stream = TcpStream::connect(host).await.ok()?;
    stream.write_all(request.as_bytes()).await.ok()?;
    let mut answer = String::new();
    stream.read_to_string(&mut answer).await.ok()?;
    let code = answer.split(' ').nth(1)?.parse().unwrap();
    Some((code, answer))
}

/// The page begins again when the machine comes into the group of another one, so somebody
/// who signs in just then does it again.
async fn post(host: &str, cookie: &str, path: &str, body: &str) -> (u16, String) {
    for _ in 0..100 {
        if let Some(answer) = try_post(host, cookie, path, body).await {
            return answer;
        }
        sleep(Duration::from_millis(100)).await;
    }
    panic!("the page stayed away: {path}");
}

impl Browser {
    /// Signs in on the page of a machine, as the Human does.
    pub async fn pair(machine: &Machine, name: &str) -> Self {
        let host = page_of(machine).await;
        let body = format!(r#"{{"password":"{PASSWORD}","name":"{name}"}}"#);
        let (status, answer) = post(&host, "", "signin", &body).await;
        assert_eq!(status, 200, "{answer}");
        let mut lines = answer.lines();
        let cookie = lines.find_map(|line| line.strip_prefix("set-cookie: "));
        let cookie = cookie.unwrap_or_else(|| panic!("no cookie: {answer}"));
        let cookie = cookie.split(';').next().unwrap().to_owned();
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
