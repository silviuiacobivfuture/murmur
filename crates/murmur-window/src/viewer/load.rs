//! Gets what is in the file, and hears what was made beside the frame.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use eframe::egui::{Context, OpenUrl};
use murmur_proto::{Failure, Reply, Request};
use murmur_view::{Content as Kind, View, ViewError};

use super::{
    Viewer,
    content::{Content, Played},
    edit::Edit,
    formatted::Formatted,
    pages::Pages,
    paper::Paper,
    picture::{PictureView, Shown},
    plain::Plain,
    source::{self, First, Private, Seen, Source},
    table::Table,
    words::{kind_of, much_of},
};
use crate::{app::App, overlays::Overlay, text};

pub(super) enum Load {
    Begins,
    /// The daemon was asked with this number.
    Asked(u64, For),
    Reads,
    Done,
}

pub(super) enum For {
    Picture,
    File(Arc<Private>),
    /// To give it to the program that plays it.
    Player(Arc<Private>),
}

pub(super) enum Heard {
    Seen(Result<Ready, ViewError>),
    /// A picture or a page that is changed next, and the name of the new file.
    Base(Result<(Shown, String), ViewError>),
    /// A new file for a message.
    Made(Result<(String, Vec<u8>), Failure>),
    /// A new file in the Human's folder.
    Saved(Result<PathBuf, Failure>),
}

pub(super) enum Ready {
    Other(Seen),
    Picture(Shown),
}

/// The copy for the screen is made beside the frame too.
fn ready(ctx: &Context, seen: Seen) -> Ready {
    match seen {
        Seen::Picture(picture) => Ready::Picture(Shown::new(ctx, picture)),
        seen => Ready::Other(seen),
    }
}

fn busy() -> Failure {
    Failure {
        code: "window.busy".into(),
        message: "too many requests are waiting".into(),
        why: "the murmur daemon is answering slowly".into(),
        fix: "wait a moment and try again; if it repeats, run `murmur doctor`".into(),
    }
}

impl Viewer {
    fn fails(&mut self, failure: Failure) {
        (self.load, self.failure) = (Load::Done, Some(failure));
    }

    pub(super) fn beside(
        &self,
        ctx: &Context,
        work: impl FnOnce(&Context) -> Heard + Send + 'static,
    ) {
        let (tells, ctx) = (self.tells.clone(), ctx.clone());
        std::thread::spawn(move || {
            // Nobody hears it once the viewer shows something else.
            let _ = tells.send(work(&ctx));
            ctx.request_repaint();
        });
    }

    /// Begins with the file, and takes what is ready.
    pub(super) fn tend(&mut self, app: &mut App, ctx: &Context) {
        while let Ok(heard) = self.heard.try_recv() {
            self.hear(app, ctx, heard);
        }
        if !matches!(self.load, Load::Begins) {
            return;
        }
        let Some(file) = self.file() else {
            self.closes = true;
            return;
        };
        match source::first(file) {
            Ok(First::Done(seen)) => self.take(app, Ready::Other(seen)),
            Ok(First::Ask(request)) => self.ask(app, request, For::Picture),
            Ok(First::Save) => self.save(app, false),
            Ok(First::Read(path)) => self.read(ctx, path, None),
            Err(error) => self.fails(source::failure(&error)),
        }
    }

    fn ask(&mut self, app: &mut App, request: Request, what: For) {
        let room = match &request {
            Request::Preview { hash, .. } | Request::SaveFile { hash, .. } => {
                app.loaded.room_of(hash)
            }
            _ => None,
        };
        match app.link.ask_in(room, request) {
            Some(id) => self.load = Load::Asked(id, what),
            None => self.fails(busy()),
        }
    }

    /// Has the daemon write the file to a folder of its own.
    fn save(&mut self, app: &mut App, plays: bool) {
        let Some(Source::Sent(file)) = self.file().cloned() else {
            return;
        };
        match Private::new(&self.folder, plays).map(Arc::new) {
            Ok(private) => {
                let request = source::save(&file, private.folder());
                let what = match plays {
                    true => For::Player(private),
                    false => For::File(private),
                };
                self.ask(app, request, what);
            }
            Err(error) => self.fails(source::failure(&ViewError::Io(error.to_string()))),
        }
    }

    fn read(&mut self, ctx: &Context, path: PathBuf, private: Option<Arc<Private>>) {
        self.load = Load::Reads;
        self.beside(ctx, move |ctx| {
            Heard::Seen(source::read(path, private).map(|seen| ready(ctx, seen)))
        });
    }

    fn hear(&mut self, app: &mut App, ctx: &Context, heard: Heard) {
        match heard {
            Heard::Seen(Ok(seen)) => self.take(app, seen),
            Heard::Seen(Err(error)) => self.fails(source::failure(&error)),
            Heard::Base(base) => {
                self.is_busy = false;
                match base {
                    Ok((shown, name)) => {
                        self.edit = Some(Edit::Paper(Box::new(Paper::new(shown, name))))
                    }
                    Err(error) => {
                        let title = "The file cannot be changed now".into();
                        app.notices.problem(title, source::failure(&error));
                    }
                }
            }
            Heard::Made(Ok((name, contents))) => {
                if let Some(goal) = self.goal.clone() {
                    (self.edit, self.closes) = (None, true);
                    app.take_changed(ctx, &goal, &name, contents);
                }
            }
            Heard::Saved(Ok(path)) => {
                self.is_busy = false;
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                let words = format!("Saved {}", text::one_line(&name, 80));
                app.notices.done(words, Some(path));
            }
            Heard::Made(Err(failure)) | Heard::Saved(Err(failure)) => {
                self.is_busy = false;
                let title = "The new file was not made".into();
                app.notices.problem(title, failure);
            }
        }
    }

    fn take(&mut self, app: &mut App, ready: Ready) {
        self.load = Load::Done;
        let is_own = self.file().is_some_and(Source::is_own);
        let seen = match ready {
            Ready::Picture(shown) => {
                let size = shown.size();
                self.kind = "Picture".into();
                self.much = Some(format!("{} × {}", size.x, size.y));
                self.content = Some(Content::Picture(Box::new(PictureView::new(shown))));
                return;
            }
            Ready::Other(seen) => seen,
        };
        if source::is_picture(&seen)
            && let Some(Source::Sent(file)) = self.file()
        {
            let request = source::preview(file);
            return self.ask(app, request, For::Picture);
        }
        self.content = Some(match seen {
            Seen::Empty => Content::Words("This file is empty."),
            Seen::Folder => {
                self.kind = "Folder".into();
                Content::Words("The folder is packed and sent with everything in it.")
            }
            Seen::Played(is_video) => {
                self.kind = if is_video { "Video" } else { "Sound" }.into();
                Content::Played(Played { is_video })
            }
            Seen::View(view, path, private) => {
                (self.kind, self.much) = (kind_of(&view), much_of(&view));
                self.is_cut = view.cut;
                content_of(view, path, private, is_own)
            }
            // It was taken above.
            Seen::Picture(_) => Content::Words("This file is empty."),
        });
    }

    /// Has the system open a sound or a video.
    pub(super) fn play(&mut self, app: &mut App, ctx: &Context) {
        match self.file().cloned() {
            Some(Source::Own(path)) => self.give_to_player(ctx, &path),
            Some(Source::Sent(_)) => self.save(app, true),
            None => {}
        }
    }

    fn give_to_player(&mut self, ctx: &Context, path: &Path) {
        self.load = Load::Done;
        if source::is_playable(path) {
            let path = path.display().to_string();
            ctx.open_url(OpenUrl::new_tab(path));
        } else {
            self.content = None;
            self.fails(source::failure(&ViewError::Unreadable));
        }
    }

    /// Whether a sound or a video is on its way to its program.
    pub(super) fn is_asked(&self) -> bool {
        matches!(self.load, Load::Asked(..))
    }

    fn answered(&mut self, ctx: &Context, what: For, result: Result<Reply, Failure>) {
        self.load = Load::Done;
        let reply = match result {
            Ok(reply) => reply,
            Err(failure) => {
                self.content = None;
                return self.fails(failure);
            }
        };
        match what {
            For::Picture => {
                self.load = Load::Reads;
                self.beside(ctx, move |ctx| {
                    Heard::Seen(source::copy(reply).map(|seen| ready(ctx, seen)))
                });
            }
            For::File(private) => match source::saved(reply, private.folder()) {
                Some(path) => self.read(ctx, path, Some(private)),
                None => self.fails(source::failure(&ViewError::Unreadable)),
            },
            For::Player(private) => match source::saved(reply, private.folder()) {
                Some(path) => self.give_to_player(ctx, &path),
                None => self.fails(source::failure(&ViewError::Unreadable)),
            },
        }
    }
}

fn content_of(view: View, path: PathBuf, private: Option<Arc<Private>>, is_own: bool) -> Content {
    let View { content, exact, .. } = view;
    let plain = |text: String, language: Option<String>| {
        let shown = Plain::new(&text, language.as_deref());
        let source = exact.then_some(text);
        Content::Plain(Box::new(shown), source, language.is_some())
    };
    match content {
        Kind::Pdf { pages } if !pages.is_empty() => {
            Content::Pages(Box::new(Pages::new(&pages, path, private)))
        }
        Kind::Markdown { text } => Content::Markdown {
            formatted: Some(Box::new(Formatted::new(&text))),
            plain: None,
            text,
            exact,
        },
        Kind::Code { language, text } => plain(text, Some(language)),
        Kind::Text { text } => plain(text, None),
        // Only its text is known, so it cannot be changed.
        Kind::Office { text, .. } => Content::Plain(Box::new(Plain::new(&text, None)), None, false),
        Kind::Table { separator, rows } => {
            let table = Box::new(Table::new(rows));
            Content::Table(table, exact.then_some(separator))
        }
        Kind::Sound => Content::Played(Played { is_video: false }),
        Kind::Video => Content::Played(Played { is_video: true }),
        Kind::Pdf { .. } | Kind::Picture | Kind::Other => Content::Words(match is_own {
            true => "murmur cannot show this kind of file. You can still send it.",
            false => {
                "murmur cannot show this kind of file. Save it, and open it in another program."
            }
        }),
    }
}

impl App {
    /// Returns the answer if it belongs to somebody else.
    pub(crate) fn viewer_answered(
        &mut self,
        ctx: &Context,
        id: u64,
        result: Result<Reply, Failure>,
    ) -> Option<Result<Reply, Failure>> {
        let Some(Overlay::Viewer(viewer)) = &mut self.overlay else {
            return Some(result);
        };
        match std::mem::replace(&mut viewer.load, Load::Done) {
            Load::Asked(asked, what) if asked == id => {
                viewer.answered(ctx, what, result);
                None
            }
            load => {
                viewer.load = load;
                Some(result)
            }
        }
    }
}
