//! Under which limits an entry is kept.

use murmur_core::{Label, MachineId};
use murmur_proto::{EntryId, Event, RouterStep};

use crate::{
    Engine,
    history::{Bucket, Weight},
};

impl Engine {
    /// Notes an entry whose body will be deleted one day.
    pub(super) fn keep(&mut self, id: EntryId, event: &Event, weight: Weight) {
        match event {
            Event::Settled(settled) => self.keep(id, &settled.plain(), weight),
            Event::Message(message) | Event::ToSubagent { message, .. } => {
                let bucket = self.bucket_for(message.machine, &message.to.agent);
                let files = &message.attachments;
                self.history
                    .add(id, weight, bucket, message.reply_to, files);
            }
            Event::ClipFiles(files) => {
                self.history.add(id, weight, Bucket::Clips, None, files);
            }
            Event::ClipText(_) => self.history.add(id, weight, Bucket::Clips, None, &[]),
            // It counts towards the same agent's limit as the messages to it.
            Event::Answer(answer) => {
                let bucket = self.bucket_for(id.author, &answer.from);
                self.history.add(id, weight, bucket, Some(answer.to), &[]);
            }
            Event::Question(question) => {
                let bucket = self.bucket_for(id.author, &question.from);
                self.history.add(id, weight, bucket, None, &[]);
            }
            Event::Dialog(dialog) => {
                let bucket = self.bucket_for(id.author, &dialog.from);
                self.history.add(id, weight, bucket, None, &[]);
            }
            Event::DialogAnswer { dialog, .. } | Event::DialogClosed { dialog, .. } => {
                self.history.add_about(*dialog, id, weight);
            }
            Event::Progress { message, .. }
            | Event::TakenBack { message }
            | Event::Decision { message, .. }
            | Event::Reason { message, .. } => {
                self.history.add_about(*message, id, weight);
            }
            Event::Personal { to, note } => self.keep_note(id, *to, note, weight),
            Event::Routed(step) => match step.read() {
                Ok(RouterStep::Handed(handed)) => {
                    self.history.add_about(handed.message, id, weight);
                }
                Ok(RouterStep::Needed) => self.history.add_useless(id, weight),
                Ok(RouterStep::Quick(_)) | Err(_) => {
                    self.history.add(id, weight, Bucket::Unknown, None, &[]);
                }
            },
            // It was carried out when it arrived, or newer ones replace it.
            Event::Order { .. } | Event::LeadNotes(_) => self.history.add_useless(id, weight),
            // `Board::kept` says for how long. One that cannot be read may be about
            // an open task.
            Event::Task(entry) if entry.read().is_ok() => self.history.add_useless(id, weight),
            // What is not understood here yet is kept as if it was unknown.
            Event::Task(_) | Event::Later { .. } => {
                self.history.add(id, weight, Bucket::Unknown, None, &[]);
            }
            _ => {}
        }
    }

    /// An agent here is recognised by its former names too. Of those elsewhere
    /// only the name in the message is known.
    fn bucket_for(&self, machine: MachineId, agent: &Label) -> Bucket {
        let session = (machine == self.id())
            .then(|| self.agents.session_of(agent))
            .flatten();
        session.map_or_else(|| Bucket::Agent(machine, agent.clone()), Bucket::Session)
    }
}
