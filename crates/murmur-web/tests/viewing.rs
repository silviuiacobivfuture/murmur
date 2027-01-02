//! What the page gets to show files. This program is its own viewer, as murmur is, so it
//! has no harness: it must look at its arguments before anything else.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[cfg(unix)]
mod common;
#[cfg(unix)]
#[path = "media/mod.rs"]
mod media;

fn main() {
    let arguments: Vec<_> = std::env::args().collect();
    if let Some(code) = murmur_view::child::run(&arguments) {
        std::process::exit(code.into());
    }
    #[cfg(unix)]
    tests::all(&arguments[1..]);
}

#[cfg(unix)]
mod tests {
    use std::{panic::AssertUnwindSafe, pin::Pin};

    use serde_json::{Value, json};

    use super::{
        common::{Setup, data::samples, files, setup},
        media,
    };

    type Test = (&'static str, fn() -> Pin<Box<dyn Future<Output = ()>>>);

    const TESTS: [Test; 8] = [
        ("only_paired_devices_see_a_file", || Box::pin(refused())),
        ("a_received_file_is_described_and_drawn", || {
            Box::pin(received())
        }),
        ("an_upload_is_shown_to_its_own_phone_only", || {
            Box::pin(uploaded())
        }),
        ("files_that_cannot_be_shown_say_why", || {
            Box::pin(unreadable())
        }),
        ("many_pages_at_once_all_arrive", || Box::pin(many())),
        ("only_paired_devices_play_a_file", || {
            Box::pin(media::refused())
        }),
        ("a_sound_comes_in_parts", || Box::pin(media::parts())),
        ("only_sound_and_video_are_played", || {
            Box::pin(media::others())
        }),
    ];

    /// Takes the same arguments as other tests: a part of a name, and `--list`.
    pub fn all(arguments: &[String]) {
        let wanted = arguments.iter().find(|one| !one.starts_with('-'));
        let wanted = TESTS
            .iter()
            .filter(|(name, _)| wanted.is_none_or(|wanted| name.contains(wanted.as_str())));
        let mut failed = 0;
        for (name, test) in wanted {
            if arguments.iter().any(|one| one == "--list") {
                println!("{name}: test");
                continue;
            }
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            let run = || runtime.block_on(test());
            let is_ok = std::panic::catch_unwind(AssertUnwindSafe(run)).is_ok();
            println!("test {name} ... {}", if is_ok { "ok" } else { "FAILED" });
            failed += i32::from(!is_ok);
        }
        std::process::exit(failed.min(1));
    }

    fn view(hash: u8) -> String {
        format!("/api/view/{}", format!("{hash:02x}").repeat(32))
    }

    async fn refused() {
        let setup = setup(0).await;
        let upload = format!("/api/view/upload/{}", "07".repeat(16));
        for path in [view(0xab), view(0xa1) + "/page/1", upload] {
            for cookie in ["", "murmur=1"] {
                let answer = setup.get(&path, cookie).await;
                assert_eq!(answer.status, 401, "{path}");
                assert!(answer.text().contains("web.signed_out"));
            }
        }
        // The daemon was not even asked for the file.
        assert!(setup.daemon.asked().is_empty());
        // What the daemon refuses, such as without the PIN, is refused here as it is for
        // the file itself.
        let locked = media::locked();
        setup.daemon.world.lock().unwrap().refuse = Some(locked);
        let cookie = setup.pair().await;
        let file = view(0xab).replace("view", "file");
        for path in [view(0xab), view(0xa1) + "/page/1", file] {
            let answer = setup.get(&path, &cookie).await;
            assert_eq!(answer.status, 409, "{path}");
            assert!(answer.text().contains("control.locked"));
        }
        // Nobody asks for it from another page.
        let answer = setup.post(&view(0xab), &cookie, "{}").await;
        assert_eq!(answer.status, 404);
    }

    async fn received() {
        let setup = setup(0).await;
        let cookie = setup.pair().await;
        let answer = setup.get(&view(0xa1), &cookie).await;
        assert_eq!(answer.status, 200, "{}", answer.text());
        let about: Value = serde_json::from_slice(&answer.body).unwrap();
        let size = files::file(&[0xa1; 32]).1.len();
        assert_eq!(
            about,
            json!({
                "name": "plan.pdf", "size": size, "cut": false, "exact": false,
                "kind": "pdf", "pages": [[200.0, 100.0], [200.0, 100.0]],
            })
        );
        let page = setup
            .get(&(view(0xa1) + "/page/2?width=360"), &cookie)
            .await;
        assert_eq!(page.status, 200);
        assert_eq!(page.header("content-type"), Some("image/png"));
        assert_eq!(page.header("x-content-type-options"), Some("nosniff"));
        assert_eq!(page.header("cache-control"), Some("no-store"));
        assert_eq!(page.body[16..20], 360_u32.to_be_bytes());

        // A page of somebody else is only ever a text.
        let answer = setup.get(&view(0xab), &cookie).await;
        assert_eq!(answer.header("content-type"), Some("application/json"));
        let about: Value = serde_json::from_slice(&answer.body).unwrap();
        assert_eq!(
            (&about["kind"], &about["language"]),
            (&json!("code"), &json!("html"))
        );
        assert!(about["text"].as_str().unwrap().starts_with("<script>"));
        // No copy stays.
        let folder = setup.folder.path().join("downloads");
        assert_eq!(std::fs::read_dir(folder).unwrap().count(), 0);
    }

    async fn upload(setup: &Setup, cookie: &str, name: &str, content: &[u8]) -> String {
        let answer = setup.upload(cookie, name, content).await;
        assert_eq!(answer.status, 200, "{}", answer.text());
        let id: String = serde_json::from_slice(&answer.body).unwrap();
        format!("/api/view/upload/{id}")
    }

    async fn uploaded() {
        let setup = setup(0).await;
        let cookie = setup.pair().await;
        let mine = upload(&setup, &cookie, "a.pdf", &samples::pdf(1, 99.0, 99.0)).await;
        let answer = setup.get(&mine, &cookie).await;
        assert!(
            answer.text().contains(r#""pages":[[99.0,99.0]]"#),
            "{}",
            answer.text()
        );
        assert_eq!(
            setup.get(&(mine.clone() + "/page/1"), &cookie).await.status,
            200
        );
        let table = upload(&setup, &cookie, "t.csv", b"a;b\n1;2").await;
        let answer = setup.get(&table, &cookie).await;
        assert!(
            answer
                .text()
                .contains(r#""separator":";","rows":[["a","b"],["1","2"]]"#)
        );
        let other = setup.pair().await;
        let answer = setup.get(&mine, &other).await;
        assert_eq!(answer.status, 409);
        assert!(answer.text().contains("web.unknown_upload"));
    }

    async fn unreadable() {
        let setup = setup(0).await;
        let cookie = setup.pair().await;
        let broken = upload(&setup, &cookie, "a.pdf", b"%PDF-1.7 and nothing else").await;
        let whole = upload(&setup, &cookie, "b.pdf", &samples::pdf(1, 99.0, 99.0)).await;
        for (path, status, code) in [
            (broken.clone(), 422, "view.unreadable"),
            (broken + "/page/1", 422, "view.unreadable"),
            (whole.clone() + "/page/2", 404, "view.no_page"),
            (whole.clone() + "/page/0", 404, "view.no_page"),
            (whole.clone() + "/page/x", 400, "web.invalid"),
            (whole + "/page/1?width=9999", 400, "web.invalid"),
            ("/api/view/../../etc/passwd".into(), 400, "web.invalid"),
        ] {
            let answer = setup.get(&path, &cookie).await;
            assert_eq!(answer.status, status, "{path}");
            assert!(answer.text().contains(code), "{path}: {}", answer.text());
        }
    }

    async fn many() {
        let setup = setup(0).await;
        let cookie = setup.pair().await;
        let page = view(0xa1) + "/page/1";
        let all = (0..8).map(|_| setup.get(&page, &cookie));
        let mut all: Vec<_> = all.map(Box::pin).collect();
        for answer in &mut all {
            assert_eq!(answer.await.status, 200);
        }
    }
}
