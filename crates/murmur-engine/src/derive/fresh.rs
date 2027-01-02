//! Forgets all that follows from the log, before it is read from the start.

use murmur_core::VersionVector;

use crate::{
    Engine, answers::Answers, arrange::Arranged, bound::Bound, chats::Chats, contexts::Contexts,
    conversation::Talks, dialogs::Dialogs, history::History, index::Index, leads::Leads,
    lend::Lends, messages::Messages, nets::Nets, people::Names, phones::Phones, roles::Roles,
    room_log::RoomLog, router::Router, share::Shares, templates::Templates,
};

impl Engine {
    pub(super) fn start_over(&mut self) {
        self.members.clear_names();
        self.room_log = RoomLog::default();
        self.nets = Nets::default();
        self.names = Names::default();
        self.unsure.clear();
        self.leads = Leads::default();
        self.router = Router::default();
        self.roles = Roles::default();
        self.phones = Phones::default();
        self.dialogs = Dialogs::default();
        self.messages = Messages::reading();
        self.history = History::default();
        self.talks = Talks::default();
        self.index = Index::default();
        self.answers = Answers::default();
        self.arranged = Arranged::default();
        self.shares = Shares::default();
        self.chats = Chats::default();
        self.lends = Lends::default();
        self.templates = Templates::default();
        self.contexts = Contexts::default();
        self.bound = Bound::default();
        self.releases.begin();
        self.board.clear();
        self.read = Some(VersionVector::default());
    }
}
