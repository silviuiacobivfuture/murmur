//! Reads and writes the texts for agents, and asks Claude about them.

use std::time::Instant;

use murmur_core::Address;
use murmur_proto::{
    ContextAsk, ContextOf, ContextReply, Failure, HelpAsk, HelpTurn, MAX_HELP_TURNS, Reply,
    Request, Sender,
};

use super::{Before, Doc, FRESH, Key, Proposing, Tab, Telling, name, own, when_it_counts};
use crate::{
    app::{App, View},
    kit::Undo,
    names, text,
};

impl App {
    pub(crate) fn text_key(&self) -> Key {
        (self.here(), name(&self.texts.of))
    }

    /// Opens a text, at one of its parts if that is named.
    pub(crate) fn open_text(&mut self, of: ContextOf, tab: Option<Tab>) {
        self.texts.of = of;
        let room = self.here();
        let doc = self.texts.doc(&room);
        doc.tab = tab.unwrap_or(doc.tab);
        doc.version = None;
        doc.at = None;
        self.go(View::Text);
    }

    pub(crate) fn on_text(&mut self, telling: Telling, ask: ContextAsk) -> bool {
        self.act(telling.into(), Request::Context(ask))
    }

    /// Reads the shown text again now and then.
    pub(crate) fn tend_text(&mut self) {
        let key = self.text_key();
        let doc = self.texts.doc(&key.0);
        if doc.at.is_some_and(|at| at.elapsed() < FRESH) || !self.model.is_online() {
            return;
        }
        doc.at = Some(Instant::now());
        let of = doc.of.clone();
        self.on_text(Telling::Read(key.clone()), ContextAsk::Show { of });
        self.on_text(Telling::Proposals(key.0), ContextAsk::Proposals);
        self.read_whole();
    }

    /// Whose view of all texts is shown.
    pub(crate) fn text_reader(&mut self) -> Option<Address> {
        let room = self.here();
        let doc = self.texts.doc(&room);
        if let ContextOf::Agent(agent) = &doc.of {
            return Some(agent.clone());
        }
        let wanted = doc.reader.clone();
        let status = self.model.status.as_ref()?;
        let all = own(status).into_iter();
        let all: Vec<_> = all.map(|(one, agent)| names::address(one, agent)).collect();
        let is_there = wanted.filter(|wanted| all.contains(wanted));
        is_there.or_else(|| all.first().cloned())
    }

    /// What one agent gets of all texts, as its Claude reads it.
    pub(crate) fn read_whole(&mut self) {
        let key = self.text_key();
        if self.texts.doc(&key.0).tab == Tab::Counts
            && let Some(agent) = self.text_reader()
        {
            let ask = ContextAsk::AsRead {
                agent: agent.clone(),
                whole: false,
            };
            self.on_text(Telling::Whole(key, agent), ask);
        }
    }

    pub(crate) fn save_text(&mut self, text: String) {
        let key = self.text_key();
        let doc = self.texts.doc(&key.0);
        let (of, over) = (doc.of.clone(), doc.over.clone());
        self.write_text(key, of, text, over);
    }

    pub(crate) fn write_text(&mut self, key: Key, of: ContextOf, text: String, over: String) {
        let when = self.when_text_counts(&of);
        let ask = ContextAsk::Set {
            from: Sender::User,
            of,
            text: text.clone(),
            over: Some(over),
        };
        self.on_text(Telling::Save(key, text, when), ask);
    }

    pub(crate) fn when_text_counts(&self, of: &ContextOf) -> String {
        let status = self.model.status.as_ref();
        status.map_or_else(String::new, |status| when_it_counts(status, of))
    }

    /// Changes what is in the editor, with a line that takes it back.
    pub(crate) fn replace_draft(&mut self, words: &str, change: impl FnOnce(&mut Doc)) {
        let key = self.text_key();
        let doc = self.texts.doc(&key.0);
        let before = Before {
            key,
            draft: doc.draft.clone(),
            over: doc.over.clone(),
        };
        change(doc);
        self.texts.undo = Some((Undo::new(words), before));
    }

    pub(crate) fn undo_draft(&mut self, before: Before) {
        if let Some(doc) = self.texts.of_key(&before.key) {
            (doc.draft, doc.over) = (before.draft, before.over);
        }
    }

    pub(crate) fn ask_claude(&mut self) {
        let key = self.text_key();
        self.texts.count += 1;
        let id = format!("window-{}-{}", std::process::id(), self.texts.count);
        let doc = self.texts.doc(&key.0);
        let text = doc.shown().to_owned();
        let of = doc.of.clone();
        let help = &mut doc.help;
        if let Some((text, _)) = &help.text {
            let wish = std::mem::take(&mut help.asked);
            let text = text.clone();
            help.turns.push(HelpTurn { wish, text });
        }
        let extra = help.turns.len().saturating_sub(MAX_HELP_TURNS);
        help.turns.drain(..extra);
        help.asked = help.wish.trim().to_owned();
        doc.tab = Tab::Claude;
        (help.id, help.since, help.failure) = (id.clone(), text::now(), None);
        let ask = HelpAsk {
            id: id.clone(),
            text,
            wish: help.asked.clone(),
            turns: help.turns.clone(),
            facts: !help.is_without_facts,
            folder: help.folder && matches!(of, ContextOf::Agent(_)),
            of,
        };
        self.on_text(Telling::Help(key, id), ContextAsk::Help(ask));
    }

    /// Returns the failure if it still has to be shown.
    pub(crate) fn telling_refused(
        &mut self,
        telling: &Telling,
        failure: Failure,
    ) -> Option<Failure> {
        let doc = telling.key().and_then(|key| self.texts.of_key(key));
        match telling {
            Telling::Proposals(_) | Telling::StopHelp => return None,
            Telling::Read(_) => {
                if let Some(doc) = doc {
                    doc.failure = Some(failure);
                }
                return None;
            }
            Telling::Whole(_, who) => {
                if let Some(doc) = doc {
                    doc.read = Some((who.clone(), Err(failure)));
                }
                return None;
            }
            Telling::Help(_, id) => {
                if let Some(doc) = doc.filter(|doc| doc.help.id == *id)
                    && failure.code != "context.help_stopped"
                {
                    doc.help.failure = Some(failure);
                }
                return None;
            }
            _ => {}
        }
        // The other text is read, so that both can be compared.
        let is_changed = failure.code == "context.changed";
        if let Some(doc) = doc.filter(|_| is_changed) {
            doc.at = None;
            return None;
        }
        Some(failure)
    }

    /// Returns whether to say that it worked.
    pub(crate) fn told_text(&mut self, telling: Telling, reply: Reply) -> bool {
        let reply = match reply {
            Reply::Context(reply) => Some(reply),
            _ => None,
        };
        let here = self.here();
        match (telling, reply) {
            (Telling::Proposals(room), Some(ContextReply::Proposals { proposals })) => {
                if room == here {
                    self.texts.proposals = proposals;
                }
                false
            }
            (Telling::Read(key), Some(ContextReply::Text(info))) => {
                if let Some(doc) = self.texts.of_key(&key) {
                    (doc.info, doc.failure) = (Some(info), None);
                    if !doc.is_unsaved() {
                        doc.draft = None;
                    }
                }
                false
            }
            (Telling::Whole(key, who), Some(ContextReply::Read(read))) => {
                if let Some(doc) = self.texts.of_key(&key) {
                    doc.read = Some((who, Ok(read)));
                }
                false
            }
            (Telling::Help(key, id), Some(ContextReply::Help(answer))) => {
                let doc = self.texts.of_key(&key).filter(|doc| doc.help.id == id);
                let Some(doc) = doc else {
                    return false;
                };
                doc.help.text = Some((answer.text, answer.note));
                doc.help.wish.clear();
                // Whoever looks at it needs no note about it.
                let is_open = doc.tab == Tab::Claude;
                !(is_open && self.view == View::Text && self.text_key() == key)
            }
            (Telling::Proposals(_) | Telling::StopHelp, _) => false,
            (telling, _) => {
                self.text_changed(&telling);
                true
            }
        }
    }

    /// Something was written, so it is read again.
    fn text_changed(&mut self, telling: &Telling) {
        let Some(doc) = telling.key().and_then(|key| self.texts.of_key(key)) else {
            return;
        };
        doc.at = None;
        match telling {
            Telling::Save(_, text, _) if doc.draft.as_ref() == Some(text) => doc.draft = None,
            Telling::Back(..) => (doc.version, doc.draft) = (None, None),
            Telling::Yes(_, id) | Telling::No(_, id, _) => {
                doc.answers.remove(id);
                doc.tab = Tab::Text;
            }
            Telling::Propose(..) => doc.wish = Proposing::default(),
            _ => {}
        }
    }
}
