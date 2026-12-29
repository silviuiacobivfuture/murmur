//! Everything an attacker, a broken server or a broken download can change.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fs;

use common::{Reply, World, archive_name, healthy, keys, serve};
use murmur_core::Diagnostic;
use murmur_update::{Limits, Outcome, Source, Updater, Version};

/// Installs, expects this error, and checks that nothing ran or changed.
fn refused(world: &World, updater: &Updater, wanted: Option<&str>, code: &str) {
    let error = updater.install(wanted, &mut healthy).unwrap_err();
    assert_eq!(error.code(), code, "{error}: {}", error.why());
    assert!(!world.has_run("0.3.0"), "a refused program was run");
    world.assert_untouched();
}

#[test]
fn changed_checksums_are_refused() {
    let world = World::new();
    world.publish("0.3.0");
    let sums = world.release("0.3.0").join("SHA256SUMS");
    let text = fs::read_to_string(&sums).unwrap();
    fs::write(&sums, text.replace("install.sh", "install.SH")).unwrap();
    refused(&world, &world.updater(), None, "update.signature");
    assert_eq!(
        world.updater().check().unwrap_err().code(),
        "update.signature"
    );
}

#[test]
fn another_key_is_refused() {
    let world = World::new();
    world.publish("0.3.0");
    world.sign("0.3.0", &keys(), "murmur v0.3.0");
    world.make_latest("0.3.0");
    refused(&world, &world.updater(), None, "update.signature");
}

#[test]
fn a_changed_version_in_the_signature_is_refused() {
    let world = World::new();
    world.publish("0.1.0");
    // The old release is offered as a new one by editing the signed comment.
    let from = world.release("0.1.0");
    let to = world.release("0.3.0");
    fs::create_dir_all(&to).unwrap();
    for name in ["SHA256SUMS", "SHA256SUMS.minisig", &archive_name()] {
        fs::copy(from.join(name), to.join(name)).unwrap();
    }
    let signature = to.join("SHA256SUMS.minisig");
    let text = fs::read_to_string(&signature).unwrap();
    assert!(text.contains("murmur v0.1.0"));
    fs::write(&signature, text.replace("v0.1.0", "v0.3.0")).unwrap();
    world.make_latest("0.3.0");
    refused(&world, &world.updater(), None, "update.signature");
    refused(&world, &world.updater(), Some("0.3.0"), "update.signature");
}

#[test]
fn a_changed_archive_is_refused_before_it_is_unpacked() {
    let world = World::new();
    world.publish("0.3.0");
    let archive = world.release("0.3.0").join(archive_name());
    let mut bytes = fs::read(&archive).unwrap();
    let middle = bytes.len() / 2;
    bytes[middle] ^= 1;
    fs::write(&archive, &bytes).unwrap();
    refused(&world, &world.updater(), None, "update.checksum");
    fs::write(&archive, &bytes[..middle]).unwrap();
    refused(&world, &world.updater(), None, "update.checksum");
}

#[test]
fn damaged_and_foreign_signatures_are_refused() {
    let world = World::new();
    world.publish("0.3.0");
    let latest = world.path("site/latest/download/SHA256SUMS.minisig");
    for text in ["", "untrusted comment: x\nAAAA\n", "\u{0}\u{1}"] {
        fs::write(&latest, text).unwrap();
        refused(&world, &world.updater(), None, "update.signature");
    }
    // Signed with the right key, but for something else.
    for comment in ["other v0.3.0", "murmur v../../evil", "murmur 0.3.0"] {
        world.sign("0.3.0", &world.keys, comment);
        world.make_latest("0.3.0");
        refused(&world, &world.updater(), None, "update.malformed");
    }
}

#[test]
fn what_is_new_is_only_told_if_it_was_signed() {
    let world = World::new();
    world.publish("0.3.0");
    assert_eq!(world.updater().check().unwrap().notes, "");
    world.publish_notes("0.4.0", "faster", "faster");
    assert_eq!(world.updater().check().unwrap().notes, "faster");
    world.publish_notes("0.5.0", "type your password here", "faster");
    let latest = world.updater().check().unwrap();
    assert_eq!((latest.newer, latest.notes.as_str()), (true, ""));
}

#[test]
fn an_old_release_is_not_the_latest() {
    let world = World::new();
    world.publish("0.1.0");
    refused(&world, &world.updater(), None, "update.downgrade");
    assert!(!world.has_run("0.1.0"));
    let latest = world.updater().check().unwrap();
    assert_eq!(
        (latest.version, latest.newer),
        (Version::new(0, 1, 0), false)
    );

    // It is fine for someone who asks for it.
    let outcome = world
        .updater()
        .install(Some("v0.1.0"), &mut healthy)
        .unwrap();
    let from = Version::new(0, 2, 0);
    let to = Version::new(0, 1, 0);
    assert_eq!(outcome, Outcome::Changed { from, to });
    assert_eq!(world.installed(), "0.1.0");
}

#[test]
fn another_release_than_requested_is_refused() {
    let world = World::new();
    world.publish("0.3.0");
    fs::rename(world.release("0.3.0"), world.release("0.4.0")).unwrap();
    world.publish("0.3.0");
    refused(
        &world,
        &world.updater(),
        Some("0.4.0"),
        "update.wrong_version",
    );
}

#[test]
fn every_download_has_a_size_limit() {
    let world = World::new();
    world.publish("0.3.0");
    let normal = Limits::default();
    let text = Limits { text: 50, ..normal };
    let archive = Limits {
        archive: 50,
        ..normal
    };
    let program = Limits {
        program: 10,
        ..normal
    };
    for limits in [text, archive, program] {
        let updater = world.updater().with_limits(limits);
        refused(&world, &updater, None, "update.too_large");
    }

    // A server that does not tell the size, or never stops sending.
    let site = world.path("site");
    let base = serve(move |path| {
        let mut reply = Reply::file(&site.join(path.trim_start_matches('/')));
        reply.head = "200 OK".into();
        if path.ends_with(".tar.gz") {
            reply.body = vec![0; 3 * 1024 * 1024];
        }
        reply
    });
    let limits = Limits {
        archive: 1024 * 1024,
        ..normal
    };
    let updater = world.updater_at(base).with_limits(limits);
    refused(&world, &updater, None, "update.too_large");
}

#[test]
fn a_program_with_another_version_or_none_is_not_installed() {
    let world = World::new();
    for program in [
        "#!/bin/sh\necho murmur 0.9.9\n",
        "#!/bin/sh\necho hello\n",
        "#!/bin/sh\nexit 3\n",
        "\u{7f}not a program",
    ] {
        world.publish_program("0.3.0", program);
        refused(&world, &world.updater(), None, "update.not_runnable");
    }
}

#[test]
fn addresses_and_settings_are_checked_first() {
    let world = World::new();
    world.publish("0.3.0");
    let plain = world.updater_at("http://example.com/releases".into());
    refused(&world, &plain, None, "update.address");

    let empty = Updater::new(Source::github(None, None), "0.2.0", world.program()).unwrap();
    refused(&world, &empty, None, "update.not_configured");
    assert_eq!(empty.check().unwrap_err().code(), "update.not_configured");
    for key in ["", "RWnonsense"] {
        let source = Source {
            public_key: key.into(),
            ..world.source()
        };
        let updater = Updater::new(source, "0.2.0", world.program()).unwrap();
        refused(&world, &updater, None, "update.not_configured");
    }
    refused(&world, &world.updater(), Some("../0.3.0"), "update.version");
    let source = Source::github(Some("someone"), Some("key"));
    assert_eq!(
        source.base_url,
        "https://github.com/someone/murmur/releases"
    );
}
