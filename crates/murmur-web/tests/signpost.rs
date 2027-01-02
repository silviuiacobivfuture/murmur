//! What is left at the address of a machine that does not serve the page any more.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::setup;
use murmur_core::Diagnostic;
use murmur_web::{Config, Https, Server, Signpost};

fn to(machine: Option<&str>, url: Option<&str>) -> Signpost {
    Signpost {
        machine: machine.map(|machine| machine.parse().unwrap()),
        url: url.map(Into::into),
        secure_url: None,
        waits: "No machine that may serve the page is on.",
    }
}

#[tokio::test]
async fn it_tells_where_the_page_is_and_nothing_else() {
    let mut setup = setup(0).await;
    let cookie = setup.pair().await;
    assert_eq!(setup.get("/api/status", &cookie).await.status, 200);
    let port = setup.host.split_once(':').unwrap().1.parse().unwrap();
    let config = Config {
        listen: ([127, 0, 0, 1], port).into(),
        names: Vec::new(),
        daemon: setup.daemon.socket.clone(),
        downloads: setup.folder.path().join("downloads"),
        pass: Some(murmur_proto::Secret("pass-of-the-page".into())),
        book: None,
        https: Https::default(),
    };
    let page = Server::can_start(config.listen).await.unwrap_err();
    assert_eq!(page.code(), "web.address_in_use");
    let (phones, url) = (setup.phones.clone(), "http://100.64.0.2:47801/");
    let old = &mut setup.server;
    // In the same place, as soon as the page has stopped.
    let free = Config {
        listen: ([127, 0, 0, 1], 0).into(),
        ..clone(&config)
    };
    let parked = Server::start(free, phones.clone()).await.unwrap();
    std::mem::replace(old, parked).stop().await;
    let start = Server::start_signpost(config, phones, to(Some("laptop"), Some(url)));
    let post = start.await.unwrap();

    let page = setup.get("/", "").await;
    assert_eq!(page.status, 200);
    assert!(page.text().contains("laptop serves the page"));
    assert!(page.text().contains(&format!("href=\"{url}\"")));
    let policy = page.header("content-security-policy").unwrap();
    assert!(policy.contains("default-src 'none'"));
    assert_eq!(page.header("cache-control"), Some("no-store"));
    assert_eq!(setup.get("/page.css", "").await.status, 200);
    assert_eq!(page.header("set-cookie"), None);

    // A signed-in phone gets its own page, which knows how to go on, and a pass.
    let own = setup.get("/", &cookie).await.text();
    assert!(own.contains("/page.js") && !own.contains("refresh"));
    let passes = setup.post("/api/passes", &cookie, r#"{"held":[]}"#).await;
    assert_eq!(passes.status, 200, "{}", passes.text());
    assert!(passes.text().contains(&"c".repeat(64)));
    for stranger in ["", "murmur=1", &format!("{cookie}0")] {
        let refused = setup.post("/api/passes", stranger, r#"{"held":[]}"#).await;
        assert_eq!(refused.status, 409);
        assert!(!refused.text().contains("ccc"));
    }

    // A page that is still open learns it from any request, signed in or not.
    for cookie in [cookie.as_str(), ""] {
        let status = setup.get("/api/status", cookie).await;
        assert_eq!(status.status, 409);
        assert!(status.header("set-cookie").is_none(), "it stays signed in");
        let failure: serde_json::Value = serde_json::from_str(&status.text()).unwrap();
        assert_eq!(failure["code"], "page.elsewhere");
        assert_eq!(failure["machine"], "laptop");
        assert_eq!(failure["url"], url);
        assert_eq!(setup.post("/api/policy", cookie, "{}").await.status, 409);
    }
    let elsewhere = setup.post_from("evil.example", None, "/api/signin", "", "{}");
    assert_eq!(elsewhere.await.status, 403);
    // Nobody can type the password at a machine that does not serve the page.
    let typed = setup.type_in(common::nets::PASSWORD).await;
    assert_eq!(typed.status, 409);
    assert!(typed.header("set-cookie").is_none());

    // While nobody serves it, the page says why and looks again.
    post.point(to(None, None));
    let page = setup.get("/", "").await.text();
    assert!(page.contains("No machine serves the page"), "{page}");
    assert!(page.contains("No machine that may serve the page is on."));
    assert!(
        page.contains("http-equiv=\"refresh\" content=\"3\""),
        "{page}"
    );
}

fn clone(config: &Config) -> Config {
    Config {
        listen: config.listen,
        names: config.names.clone(),
        daemon: config.daemon.clone(),
        downloads: config.downloads.clone(),
        pass: config.pass.clone(),
        book: config.book.clone(),
        https: config.https.clone(),
    }
}
