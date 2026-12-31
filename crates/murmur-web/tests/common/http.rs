//! A small HTTP client that can send exactly what a test wants, including
//! what a browser never would.

use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    net::TcpStream,
};

use super::Setup;

pub struct Answer {
    pub status: u16,
    pub head: String,
    pub body: Vec<u8>,
}

impl Answer {
    pub fn text(&self) -> String {
        String::from_utf8(self.body.clone()).unwrap()
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.head.lines().find_map(|line| {
            let (key, value) = line.split_once(": ")?;
            key.eq_ignore_ascii_case(name).then_some(value)
        })
    }
}

pub async fn exchange(host: &str, request: &[u8]) -> Answer {
    converse(TcpStream::connect(host).await.unwrap(), request).await
}

/// The same on a connection that the test opened itself.
pub async fn converse(mut stream: impl AsyncRead + AsyncWrite + Unpin, request: &[u8]) -> Answer {
    stream.write_all(request).await.unwrap();
    let mut all = Vec::new();
    // A refused upload may reset the connection after the answer.
    let _ = stream.read_to_end(&mut all).await;
    let end = all.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let head = String::from_utf8(all[..end].to_vec()).unwrap();
    Answer {
        status: head[9..12].parse().unwrap(),
        head,
        body: all[end + 4..].to_vec(),
    }
}

impl Setup {
    pub async fn get(&self, path: &str, cookie: &str) -> Answer {
        let host = &self.host;
        let request = format!(
            "GET {path} HTTP/1.1\r\nHost: {host}\r\nCookie: {cookie}\r\nConnection: close\r\n\r\n"
        );
        exchange(host, request.as_bytes()).await
    }

    pub async fn post(&self, path: &str, cookie: &str, body: &str) -> Answer {
        let origin = format!("http://{}", self.host);
        self.post_from(&self.host, Some(&origin), path, cookie, body)
            .await
    }

    pub async fn post_from(
        &self,
        host: &str,
        origin: Option<&str>,
        path: &str,
        cookie: &str,
        body: &str,
    ) -> Answer {
        let origin = origin.map_or(String::new(), |origin| format!("Origin: {origin}\r\n"));
        let request = format!(
            "POST {path} HTTP/1.1\r\nHost: {host}\r\n{origin}Cookie: {cookie}\r\n\
             Content-Type: application/json\r\nContent-Length: {}\r\n\
             Connection: close\r\n\r\n{body}",
            body.len()
        );
        exchange(&self.host, request.as_bytes()).await
    }

    /// Sends a file as the page does.
    pub async fn upload(&self, cookie: &str, name: &str, content: &[u8]) -> Answer {
        let host = &self.host;
        let mut request = format!(
            "POST /api/upload?name={name} HTTP/1.1\r\nHost: {host}\r\nOrigin: http://{host}\r\n\
             Cookie: {cookie}\r\nContent-Type: application/octet-stream\r\n\
             Content-Length: {}\r\nConnection: close\r\n\r\n",
            content.len()
        )
        .into_bytes();
        request.extend(content);
        exchange(host, &request).await
    }

    pub fn code(&self) -> String {
        let url = self.server.pair_phone().unwrap().url;
        url.split_once("/#pair=").unwrap().1.to_owned()
    }

    pub async fn redeem(&self, code: &str) -> Answer {
        let body = format!(r#"{{"code":"{code}","name":"pixel"}}"#);
        self.post("/api/pair", "", &body).await
    }

    /// Pairs a phone and returns its cookie.
    pub async fn pair(&self) -> String {
        let answer = self.redeem(&self.code()).await;
        assert_eq!(answer.status, 200, "{}", answer.text());
        let cookie = answer.header("set-cookie").unwrap();
        cookie.split(';').next().unwrap().to_owned()
    }

    /// Opens the live stream and reads its headers.
    pub async fn stream(&self, cookie: &str) -> TcpStream {
        self.stream_at("/api/events", cookie).await
    }

    pub async fn stream_of(&self, room: &str, cookie: &str) -> TcpStream {
        self.stream_at(&format!("/api/{room}/events"), cookie).await
    }

    async fn stream_at(&self, path: &str, cookie: &str) -> TcpStream {
        let mut stream = TcpStream::connect(&self.host).await.unwrap();
        let host = &self.host;
        let request = format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nCookie: {cookie}\r\n\r\n");
        stream.write_all(request.as_bytes()).await.unwrap();
        let seen = read_until(&mut stream, "\"beat\"").await;
        assert!(seen.starts_with("HTTP/1.1 200"), "{seen}");
        stream
    }
}

/// Reads until some text arrives, or panics after a few seconds.
pub async fn read_until(stream: &mut (impl AsyncRead + Unpin), text: &str) -> String {
    let mut seen = String::new();
    let read = async {
        let mut chunk = [0; 4096];
        while !seen.contains(text) {
            let length = stream.read(&mut chunk).await.unwrap();
            assert!(length > 0, "the stream ended after {seen:?}");
            seen.push_str(&String::from_utf8_lossy(&chunk[..length]));
        }
    };
    let result = tokio::time::timeout(std::time::Duration::from_secs(5), read).await;
    assert!(result.is_ok(), "no {text:?} in {seen:?}");
    seen
}
