//! Installing, going back, and what happens when either is cut short.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::Path,
    process::Command,
    sync::{Barrier, mpsc},
    thread,
};

use common::{Reply, World, archive_name, healthy, serve};
use murmur_core::Diagnostic;
use murmur_update::{Outcome, Progress, Service, Source, UpdateError, Updater, Version};

fn changed(from: &str, to: &str) -> Outcome {
    Outcome::Changed {
        from: Version::parse(from).unwrap(),
        to: Version::parse(to).unwrap(),
    }
}

/// Fails for one version, and remembers every call.
#[derive(Default)]
struct Picky {
    broken: Vec<&'static str>,
    calls: Vec<String>,
    progress: Vec<Progress>,
}

impl Service for Picky {
    fn confirm(&mut self, _: &Path, version: &Version) -> Result<(), String> {
        self.calls.push(version.to_string());
        if self.broken.contains(&version.to_string().as_str()) {
            return Err("it did not answer".into());
        }
        Ok(())
    }

    fn progress(&mut self, progress: Progress) {
        self.progress.push(progress);
    }
}

#[test]
fn installs_the_latest_and_goes_back_and_forth() {
    let world = World::new();
    world.publish("0.3.0");
    let updater = world.updater();
    let latest = updater.check().unwrap();
    assert_eq!(
        (latest.version, latest.newer),
        (Version::new(0, 3, 0), true)
    );
    world.assert_untouched();

    let mut service = Picky::default();
    assert_eq!(
        updater.install(None, &mut service),
        Ok(changed("0.2.0", "0.3.0"))
    );
    assert_eq!(service.calls, ["0.3.0"]);
    assert!(matches!(
        service.progress[..],
        [
            Progress::Downloading { .. },
            Progress::Installing,
            Progress::Confirming
        ]
    ));
    assert_eq!(world.installed(), "0.3.0");
    assert_eq!(world.previous().as_deref(), Some("0.2.0"));
    world.assert_tidy();

    // The running process is still the old one, but the disk is up to date.
    let again = updater.install(None, &mut healthy);
    assert_eq!(again, Ok(Outcome::UpToDate(Version::new(0, 3, 0))));
    assert_eq!(world.previous().as_deref(), Some("0.2.0"));

    // Going back needs neither a site nor a key.
    let updater = Updater::new(Source::default(), "0.3.0", world.program()).unwrap();
    assert_eq!(
        updater.roll_back(&mut healthy),
        Ok(changed("0.3.0", "0.2.0"))
    );
    assert_eq!(world.installed(), "0.2.0");
    assert_eq!(
        updater.roll_back(&mut healthy),
        Ok(changed("0.2.0", "0.3.0"))
    );
    assert_eq!(world.previous().as_deref(), Some("0.2.0"));
    world.assert_tidy();
}

#[test]
fn works_over_http_with_redirects() {
    let world = World::new();
    world.publish("0.3.0");
    // More than the size at which some clients stop reading.
    let padding = "#".repeat(12 * 1024 * 1024);
    let program = format!("#!/bin/sh\n{padding}\necho murmur 0.3.0\n");
    world.publish_program("0.3.0", &program);
    let site = world.path("site");
    let base = serve(move |path| match path.strip_prefix("/files") {
        Some(path) => Reply::file(&site.join(path.trim_start_matches('/'))),
        None => Reply::status(&format!(
            "302 Found\r\nLocation: /files{path}\r\nContent-Length: 0"
        )),
    });
    let updater = world.updater_at(base);
    assert_eq!(
        updater.install(None, &mut healthy),
        Ok(changed("0.2.0", "0.3.0"))
    );
    assert_eq!(fs::read_to_string(world.program()).unwrap(), program);
}

#[test]
fn server_problems_are_told_apart() {
    let world = World::new();
    let code = |base: String, wanted| {
        let error = world
            .updater_at(base)
            .install(wanted, &mut healthy)
            .unwrap_err();
        world.assert_untouched();
        error.code()
    };
    let reply = |head: &'static str| serve(move |_| Reply::status(head));
    let missing = reply("404 Not Found\r\nContent-Length: 0");
    assert_eq!(code(missing.clone(), None), "update.not_found");
    assert_eq!(code(missing, Some("0.9.0")), "update.not_found");
    assert_eq!(
        code(reply("500 Oops\r\nContent-Length: 0"), None),
        "update.download"
    );
    let looping = "302 Found\r\nLocation: /again\r\nContent-Length: 0";
    assert_eq!(code(reply(looping), None), "update.download");
    let local = "302 Found\r\nLocation: file:///etc/passwd\r\nContent-Length: 0";
    assert_eq!(code(reply(local), None), "update.address");
    let elsewhere = "302 Found\r\nLocation: http://example.com/\r\nContent-Length: 0";
    assert_eq!(code(reply(elsewhere), None), "update.address");
    // A connection that ends early, and one that nobody accepts.
    assert_eq!(
        code(reply("200 OK\r\nContent-Length: 90"), None),
        "update.download"
    );
    assert_eq!(code("http://127.0.0.1:1".into(), None), "update.download");

    world.publish("0.3.0");
    fs::remove_file(world.release("0.3.0").join(archive_name())).unwrap();
    let error = world.updater().install(None, &mut healthy).unwrap_err();
    assert_eq!(error.code(), "update.not_found");
    world.assert_untouched();
}

#[test]
fn a_failed_health_check_restores_the_old_version() {
    let world = World::new();
    world.publish("0.3.0");
    let mut service = Picky {
        broken: vec!["0.3.0"],
        ..Picky::default()
    };
    let error = world.updater().install(None, &mut service).unwrap_err();
    assert_eq!(error.code(), "update.unhealthy");
    assert_eq!(service.calls, ["0.3.0", "0.2.0"]);
    world.assert_untouched();

    service.broken.push("0.2.0");
    let error = world.updater().install(None, &mut service).unwrap_err();
    assert_eq!(error.code(), "update.service_down");
    world.assert_untouched();
}

#[test]
fn a_failed_roll_back_keeps_both_versions() {
    let world = World::new();
    world.publish("0.3.0");
    let error = world.updater().roll_back(&mut healthy).unwrap_err();
    assert_eq!(error.code(), "update.no_previous");
    world.updater().install(None, &mut healthy).unwrap();

    let mut service = Picky {
        broken: vec!["0.2.0"],
        ..Picky::default()
    };
    let error = world.updater().roll_back(&mut service).unwrap_err();
    assert_eq!(error.code(), "update.unhealthy");
    assert_eq!(world.installed(), "0.3.0");
    assert_eq!(world.previous().as_deref(), Some("0.2.0"));

    fs::write(world.path("bin/murmur.previous"), "#!/bin/sh\nexit 1\n").unwrap();
    let error = world.updater().roll_back(&mut healthy).unwrap_err();
    assert_eq!(error.code(), "update.not_runnable");
    assert_eq!(world.installed(), "0.3.0");
}

/// Not a test of its own: the next one starts it as a process and it dies in
/// the middle of an update.
#[test]
fn dying_process() {
    let Ok(program) = std::env::var("MURMUR_TEST_DIE") else {
        return;
    };
    let source = Source {
        base_url: std::env::var("MURMUR_TEST_BASE").unwrap(),
        public_key: std::env::var("MURMUR_TEST_KEY").unwrap(),
    };
    let mut die = |_: &Path, _: &Version| -> Result<(), String> { std::process::abort() };
    let _ = Updater::new(source, "0.2.0", program)
        .unwrap()
        .install(None, &mut die);
}

fn die_while_updating(world: &World) {
    let status = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "dying_process"])
        .env("MURMUR_TEST_DIE", world.program())
        .env("MURMUR_TEST_BASE", world.source().base_url)
        .env("MURMUR_TEST_KEY", world.source().public_key)
        .output()
        .unwrap()
        .status;
    assert!(!status.success());
    assert_eq!(world.installed(), "0.3.0");
    assert_eq!(world.previous().as_deref(), Some("0.2.0"));
}

#[test]
fn a_killed_update_is_finished_by_the_next_one() {
    let world = World::new();
    world.publish("0.3.0");
    die_while_updating(&world);
    world.publish("0.4.0");
    let mut service = Picky::default();
    let outcome = world.updater().install(None, &mut service);
    assert_eq!(outcome, Ok(changed("0.3.0", "0.4.0")));
    assert_eq!(service.calls, ["0.3.0", "0.4.0"]);
    assert_eq!(world.previous().as_deref(), Some("0.3.0"));
    world.assert_tidy();
}

#[test]
fn a_killed_update_to_a_broken_version_is_undone() {
    let world = World::new();
    world.publish("0.3.0");
    die_while_updating(&world);
    let mut service = Picky {
        broken: vec!["0.3.0"],
        ..Picky::default()
    };
    let error = world.updater().roll_back(&mut service).unwrap_err();
    assert_eq!(error.code(), "update.unhealthy");
    assert_eq!(world.installed(), "0.2.0");
    world.assert_tidy();
}

#[test]
fn a_missing_program_is_repaired_by_the_previous_one() {
    let world = World::new();
    world.publish("0.3.0");
    world.updater().install(None, &mut healthy).unwrap();
    fs::remove_file(world.program()).unwrap();
    let previous = world.path("bin/murmur.previous");
    let updater = Updater::new(Source::default(), "0.2.0", previous).unwrap();
    updater.roll_back(&mut healthy).unwrap();
    assert_eq!(world.installed(), "0.2.0");
}

#[test]
fn a_second_update_does_not_wait_or_interfere() {
    let world = World::new();
    world.publish("0.3.0");
    let (started, wait) = mpsc::channel();
    let (finish, finished) = mpsc::channel();
    let shared = &world;
    thread::scope(|scope| {
        // The channels move in, so a failure ends the test instead of hanging.
        let first = scope.spawn(move || {
            let mut slow = |_: &Path, _: &Version| {
                started.send(()).unwrap();
                finished.recv().unwrap();
                Ok(())
            };
            shared.updater().install(None, &mut slow)
        });
        wait.recv().unwrap();
        let busy = Err(UpdateError::Busy);
        assert_eq!(world.updater().install(None, &mut healthy), busy);
        assert_eq!(world.updater().roll_back(&mut healthy), busy);
        finish.send(()).unwrap();
        assert_eq!(first.join().unwrap(), Ok(changed("0.2.0", "0.3.0")));
    });
    assert_eq!(world.previous().as_deref(), Some("0.2.0"));
}

#[test]
fn many_updates_at_once_install_it_once() {
    let world = World::new();
    world.publish("0.3.0");
    let start = Barrier::new(8);
    let results: Vec<_> = thread::scope(|scope| {
        let threads: Vec<_> = (0..8)
            .map(|_| {
                scope.spawn(|| {
                    start.wait();
                    world.updater().install(None, &mut healthy)
                })
            })
            .collect();
        threads.into_iter().map(|t| t.join().unwrap()).collect()
    });
    let installed = results
        .iter()
        .filter(|r| **r == Ok(changed("0.2.0", "0.3.0")));
    assert_eq!(installed.count(), 1, "{results:?}");
    for result in &results {
        assert!(
            matches!(result, Ok(_) | Err(UpdateError::Busy)),
            "{result:?}"
        );
    }
    assert_eq!(world.installed(), "0.3.0");
    assert_eq!(world.previous().as_deref(), Some("0.2.0"));
    world.assert_tidy();
}

#[test]
fn a_folder_that_cannot_be_written_is_reported() {
    let world = World::new();
    world.publish("0.3.0");
    let bin = world.path("bin");
    fs::set_permissions(&bin, fs::Permissions::from_mode(0o555)).unwrap();
    // Root can write anywhere, so there is nothing to see as root.
    let can_write = fs::write(bin.join("probe"), "").is_ok();
    let result = world.updater().install(None, &mut healthy);
    fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).unwrap();
    if !can_write {
        assert_eq!(result.unwrap_err().code(), "update.read_only");
        assert_eq!(world.installed(), "0.2.0");
    }
}
