//! A phone's browser, as far as the daemon can tell.

use std::time::Duration;

use murmur_proto::{Pass, Reply, Request, Secret};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};

use super::{Machine, PATIENCE, pages::host, pages::page_of};

#[derive(Debug, Clone)]
pub struct Browser {
    pub host: String,
    pub name: String,
    token: String,
}

/// Sends a request as the page itself does. Returns the status and the answer.
async fn http(host: &str, method: &str, path: &str, more: &str, body: &str) -> (u16, String) {
    let request = format!(
        "{method} {path} HTTP/1.1\r\nHost: {host}\r\n{more}Content-Type: application/json\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let Ok(mut stream) = TcpStream::connect(host).await else {
        return (0, String::new());
    };
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).await.unwrap();
    let code = answer.split(' ').nth(1).unwrap_or("0").parse().unwrap();
    (code, answer)
}

pub fn body(answer: &str) -> serde_json::Value {
    let (_, body) = answer.split_once("\r\n\r\n").unwrap();
    serde_json::from_str(body).unwrap()
}

/// A pass with this code for the page at `host`, as the machine that gave it says.
pub fn pass_to(host: &str, code: &str) -> Pass {
    let hash = *blake3::hash(code.as_bytes()).as_bytes();
    let url = format!("http://{host}/");
    Pass {
        machine: "alpha".parse().unwrap(),
        seal: murmur_web::seal_of(hash, &url),
        url,
        secure_url: None,
        code: Secret(code.into()),
        mark: murmur_web::mark_of(hash),
    }
}

/// What the page of another machine learns: `None` if the page is not there, or
/// somebody else is, and otherwise whether the pass is still good.
pub async fn is_serving(pass: &Pass) -> Option<bool> {
    let path = format!("/api/here?pass={}", &pass.mark[..32]);
    let origin = "Origin: http://100.64.0.9:47801\r\n";
    let (code, answer) = http(&host(&pass.url), "GET", &path, origin, "").await;
    assert_eq!(
        code == 200,
        answer.contains("access-control-allow-origin: *")
    );
    if code != 200 {
        return None;
    }
    let said = body(&answer);
    let is_theirs = said["seal"] == *pass.seal;
    is_theirs.then(|| said["good"].as_bool().unwrap())
}

pub async fn until_known(pass: &Pass) {
    let known = async {
        while is_serving(pass).await.is_none() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::time::timeout(PATIENCE, known).await.unwrap();
}

impl Browser {
    pub fn with_token(host: &str, token: &str) -> Self {
        Self {
            host: host.into(),
            name: String::new(),
            token: token.into(),
        }
    }

    /// The same cookie shown at another address. Browsers do that only if the
    /// address differs in nothing but the port, as it does in tests.
    pub fn at(&self, host: &str) -> Self {
        Self {
            host: host.into(),
            ..self.clone()
        }
    }

    /// With a code from the machine that has the page.
    pub async fn pair(machine: &Machine, name: &str) -> Self {
        let Reply::PairCode { url, .. } = machine.ask(Request::PairPhone).await.unwrap() else {
            panic!("no code");
        };
        let code = url.split_once("#pair=").unwrap().1;
        Self::redeem(&page_of(machine).await, code, name)
            .await
            .unwrap()
    }

    /// Fails with the code of the error.
    pub async fn redeem(host: &str, code: &str, name: &str) -> Result<Self, String> {
        let body = format!(r#"{{"code":"{code}","name":"{name}"}}"#);
        let paired = Self::with_token(host, "").come("/api/pair", &body).await?;
        Ok(paired.expect("no cookie"))
    }

    /// A code from another machine takes a moment to arrive.
    pub async fn until_redeemed(host: &str, code: &str, name: &str) -> Self {
        for _ in 0..8 {
            if let Ok(phone) = Self::redeem(host, code, name).await {
                return phone;
            }
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
        panic!("the code never arrived");
    }

    pub async fn enter(pass: &Pass) -> Result<Self, String> {
        let new = Self::with_token(&host(&pass.url), "");
        Ok(Self::enter_with(pass, &new).await?.expect("no cookie"))
    }

    /// `None` if it keeps the cookie that it has there.
    pub async fn enter_with(pass: &Pass, had: &Self) -> Result<Option<Self>, String> {
        let body = format!(r#"{{"pass":"{}"}}"#, pass.code.0);
        had.at(&host(&pass.url)).come("/api/enter", &body).await
    }

    async fn come(&self, path: &str, with: &str) -> Result<Option<Self>, String> {
        let (code, answer) = self.post(path, with).await;
        assert_ne!(code, 0, "nobody answers at {} for {path}", self.host);
        let said = body(&answer);
        if code != 200 {
            assert!(!answer.contains("set-cookie: murmur"), "{answer}");
            return Err(said["code"].as_str().unwrap().into());
        }
        let mut lines = answer.lines();
        let cookie = lines.find_map(|line| line.strip_prefix("set-cookie: "));
        Ok(cookie.map(|cookie| {
            assert!(cookie.contains("HttpOnly") && cookie.contains("SameSite=Strict"));
            let token = cookie.split(['=', ';']).nth(1).unwrap();
            Self {
                host: self.host.clone(),
                name: said["name"].as_str().unwrap().into(),
                token: token.into(),
            }
        }))
    }

    /// The line of a request that has its cookie.
    pub fn cookie(&self) -> String {
        let headers = self.headers();
        headers[headers.find("Cookie").unwrap()..].to_owned()
    }

    fn headers(&self) -> String {
        let port = self.host.rsplit(':').next().unwrap();
        let (host, token) = (&self.host, &self.token);
        let cookie = match token.is_empty() {
            true => String::new(),
            false => format!("Cookie: murmur-{port}={token}\r\n"),
        };
        format!("Origin: http://{host}\r\n{cookie}")
    }

    pub async fn post(&self, path: &str, body: &str) -> (u16, String) {
        http(&self.host, "POST", path, &self.headers(), body).await
    }

    /// The status code of an answer that shows a room.
    pub async fn status(&self) -> u16 {
        let headers = self.headers();
        http(&self.host, "GET", "/api/status", &headers, "").await.0
    }

    pub async fn passes(&self, held: &[&str]) -> Vec<Pass> {
        let held = serde_json::json!({ "held": held }).to_string();
        let (code, answer) = self.post("/api/passes", &held).await;
        assert_eq!(code, 200, "{answer}");
        serde_json::from_value(body(&answer)).unwrap()
    }

    /// Its machine has to hear first where the page of that one is.
    pub async fn until_pass_for(&self, machine: &str) -> Pass {
        for _ in 0..8 {
            let passes = self.passes(&[]).await.into_iter();
            let mut passes = passes.filter(|pass| pass.machine.as_str() == machine);
            if let Some(pass) = passes.next() {
                return pass;
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        panic!("no pass for {machine}");
    }
}
