use super::*;

fn options(folder: &std::path::Path) -> Options {
    Options {
        socket: folder.join("none.sock"),
        preferences: None,
        downloads: folder.into(),
        hotkeys: Vec::new(),
        stream: || None,
        copied: || crate::Copied::Nothing,
        key: Default::default(),
    }
}

#[test]
fn input_after_ten_quiet_minutes_finds_the_window_locked() {
    let ctx = egui::Context::default();
    let folder = tempfile::tempdir().unwrap();
    let mut app = App::new(&ctx, options(folder.path())).unwrap();
    app.model.unlocked = true;
    let key = || egui::RawInput {
        events: vec![egui::Event::Text("a".into())],
        ..Default::default()
    };
    let frame = |app: &mut App, input| {
        let mut output = ctx.run_ui(input, |ui| app.note_input(ui.ctx()));
        output.textures_delta.clear();
    };
    frame(&mut app, key());
    assert!(app.model.unlocked, "just used");
    app.link.rewind(control::IDLE_MILLIS + 1);
    frame(&mut app, egui::RawInput::default());
    assert!(app.model.unlocked, "only input counts here");
    frame(&mut app, key());
    assert!(!app.model.unlocked);
}

#[test]
fn a_floating_window_closes_at_once_and_keeps_what_is_unsent() {
    let ctx = egui::Context::default();
    let folder = tempfile::tempdir().unwrap();
    let mut app = App::new(&ctx, options(folder.path())).unwrap();
    let draft = app.talk.drafts.entry("docs@desk".parse().unwrap());
    draft.or_default().text = "half a thought".into();
    app.close(&ctx);
    assert!(app.overlay.take().is_some(), "asks first");
    app.chrome = Chrome::by_system(false);
    app.close(&ctx);
    assert!(app.overlay.is_none());
}

#[test]
fn the_code_of_an_invitation_gives_back_what_was_open() {
    use crate::overlays::{Overlay, invite::Invite};
    let ctx = egui::Context::default();
    let folder = tempfile::tempdir().unwrap();
    let mut app = App::new(&ctx, options(folder.path())).unwrap();
    let open = crate::starting::stop(&"api@desk".parse().unwrap());
    Invite::above(Some(open)).close(&mut app);
    assert!(matches!(app.overlay, Some(Overlay::AskFirst(_))));
    Invite::above(None).close(&mut app);
    assert!(app.overlay.is_none());
}
