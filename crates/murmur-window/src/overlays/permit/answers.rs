//! What the machines answer to the one yes, one after the other.

use murmur_core::Label;
use murmur_proto::{ControlReply, Failure, Reply};

use super::{super::Overlay, Closed, label};
use crate::app::App;

/// Then the password of the room helps.
const PASSWORD: [&str; 4] = [
    "proof.password",
    "proof.paused",
    "proof.wrong_password",
    "control.password_needed",
];

/// One machine answered, so the next one follows. Returns whether that was the last,
/// and all is open.
pub fn answered(app: &mut App, machine: &Label, result: Result<&Reply, Failure>) -> bool {
    let Some(mut open) = app.overlay.take() else {
        return result.is_ok();
    };
    let Overlay::Permit(sheet) = &mut open else {
        app.overlay = Some(open);
        return result.is_ok();
    };
    let mut is_done = false;
    match result {
        // One more try would only count.
        Err(failure) if PASSWORD.contains(&failure.code.as_str()) => {
            sheet.left.clear();
            sheet.password.clear();
            let is_first = !std::mem::replace(&mut sheet.needs_password, true);
            // At first it is asked for in place of an error.
            sheet.failure =
                (!is_first || failure.code == "proof.wrong_password").then_some(failure);
            sheet.focused = false;
        }
        Err(failure) if sheet.left.len() + sheet.closed.len() < 2 => {
            sheet.left.clear();
            sheet.failure = Some(failure);
        }
        result => {
            match result {
                Ok(Reply::Control(ControlReply::Permitted { parts })) => {
                    let failed = parts.iter().filter_map(|one| {
                        Some(Closed {
                            machine: machine.clone(),
                            what: format!("“{}”", label(one.part)),
                            failure: one.problem.clone()?,
                        })
                    });
                    sheet.closed.extend(failed);
                }
                Ok(_) => {}
                Err(failure) => sheet.closed.push(Closed {
                    machine: machine.clone(),
                    what: "All of this".into(),
                    failure,
                }),
            }
            sheet.left.retain(|one| one != machine);
            if sheet.left.is_empty() {
                sheet.password.clear();
                is_done = sheet.closed.is_empty();
            } else {
                sheet.send(app);
            }
        }
    }
    app.overlay = Some(open);
    if is_done && let Some(Overlay::Permit(sheet)) = app.overlay.take() {
        sheet.close(app);
    }
    is_done
}
