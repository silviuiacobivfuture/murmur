//! What can go wrong with an invitation.

use std::fmt;

use murmur_core::Diagnostic;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvitationError {
    /// The code is not an invitation.
    Invalid,
    /// It would make this a machine of whoever made the invitation.
    JoinsInviter,
    /// The invitation was used or cancelled, or is too old.
    Gone,
    TooMany,
    /// The owner's own machines need no invitation.
    OwnMachine,
    /// The owner needs a name before another Human joins.
    NameNeeded,
    PasswordNeeded,
    PinNeeded,
}

impl InvitationError {
    /// Code, message, reason and fix.
    fn parts(self) -> (&'static str, &'static str, &'static str, &'static str) {
        match self {
            Self::Invalid => (
                "invite.invalid",
                "this is not a complete invitation",
                "it begins with murmur- and is easily cut off or mistyped",
                "copy all of it again, from `murmur-` to its end",
            ),
            Self::JoinsInviter => (
                "invite.joins_inviter",
                "this invitation makes this machine one of the person who made it",
                "they could then read its messages and decide for its agents",
                "if you made it yourself, confirm that; otherwise ask for an invitation in your name",
            ),
            Self::Gone => (
                "invite.gone",
                "this invitation is not valid any more",
                "each one works once and for one day, or it was cancelled",
                "ask for a new one, which `murmur invite` makes",
            ),
            Self::TooMany => (
                "invite.too_many",
                "too many invitations are open",
                "there can be 32 at once",
                "cancel one with `murmur invite --cancel <name>`",
            ),
            Self::OwnMachine => (
                "invite.own_machine",
                "your own machines need no invitation",
                "whoever owns the session has its password",
                "run `murmur join` on the other machine, or name the Human to invite",
            ),
            Self::NameNeeded => (
                "invite.name_needed",
                "the other Human would not know who you are",
                "you have no name in this session yet",
                "run `murmur invite <their name> --as <your name>`",
            ),
            Self::PasswordNeeded => (
                "invite.password_needed",
                "inviting another Human needs the session password",
                "an agent must not be able to do it",
                "run `murmur invite` in a terminal",
            ),
            Self::PinNeeded => (
                "invite.pin_needed",
                "adding a machine needs a PIN here",
                "you have no session password, so nothing else shows that it is you",
                "run `murmur pin set`, then try again",
            ),
        }
    }
}

impl fmt::Display for InvitationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.parts().1)
    }
}

impl std::error::Error for InvitationError {}

impl Diagnostic for InvitationError {
    fn code(&self) -> &'static str {
        self.parts().0
    }

    fn why(&self) -> String {
        self.parts().2.into()
    }

    fn fix(&self) -> String {
        self.parts().3.into()
    }
}
