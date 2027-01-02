//! Connecting Plane in the terminal, in the five steps of the window and the page.
//! The key is only in memory here, and only until murmur has it.

use std::{path::Path, time::Duration};

use murmur_core::Label;
use murmur_proto::{PlaneAsk, PlaneCheck, PlanePerson, Reply, Request, Secret, Status};
use tokio::time::sleep;

use super::{
    address::{page, read},
    key::{KEPT, KEY_PAGE, key_in, typed_key},
    projects,
};
use crate::{
    CliError, Env,
    commands::{
        Outcome,
        changes::{by_hand, code},
        finish,
    },
    daemon::Daemon,
    prompt::Offer,
    text::{clean, count},
};

const STEPS: [&str; 5] = [
    "Give murmur an account of its own",
    "Where is your Plane?",
    "Make the account",
    "Make a key",
    "Look at what was found",
];
const TERMINAL: &str = "a terminal";
/// Longer, in seconds, and somebody should decide whether to wait.
const MAX_WAIT: u64 = 120;

const SENT: &str = "Goes to Plane: a task's title, text and state, the names of your agents \
                    without their machines, and what they say about the result.";
const NOT_SENT: &str = "Never goes there: messages, questions and what agents do, files, and the \
                        names of your machines, folders and rooms.";
const READERS: &str = "Plane is not part of murmur. What is in a task can be read by everybody in \
                       that project and by whoever runs the server, and is not encrypted by murmur.";

/// What was said on the command line.
pub struct Wanted {
    pub address: Option<String>,
    pub name: Option<Label>,
    pub switch: bool,
}

pub async fn run(env: &mut Env, wanted: Wanted, key_file: Option<&Path>) -> Outcome {
    by_hand(env)?;
    let mut daemon = Daemon::connect(env).await?;
    let status = daemon.status().await?;
    if status.room.is_none() {
        return finish(env, &Reply::Done, crate::commands::NO_ROOM);
    }
    // What was typed is checked before anybody has to answer something.
    let known = wanted.address.as_deref().map(read).transpose();
    let known = known.map_err(|failure| CliError::Usage {
        message: failure.message,
        fix: failure.fix,
    })?;
    let from_file = key_file.map(|path| key_in(env, path)).transpose()?;
    env.note(
        "Plane is a program for projects that you or your company runs, or its paid cloud. Your \
         agents get their tasks from it, and you see them here and there. It takes about ten \
         minutes.",
    );
    // One whose key is not here yet gets it with this.
    let is_used = status.plane.as_ref();
    let is_used = is_used.filter(|plane| plane.connection.is_some());
    if let Some(now) = is_used {
        let what = match wanted.switch {
            true => "It changes to the one that you connect now, and its tasks with it.",
            false => {
                "You connect a further account, and the room stays as it is. `--switch` changes \
                 the room too. For a new key of the same account, use `murmur plane key`."
            }
        };
        env.note(&format!(
            "This room is connected to {}/{} already. {what}",
            clean(&now.address),
            clean(&now.workspace)
        ));
        env.confirm_with("Go on?", false)?;
    }

    env.plan(&STEPS);
    let is_own = whose(env)?;
    let (address, workspace) = place(env, known)?;
    account(env, &address, &workspace, is_own)?;
    key_page(env, &address, is_own);
    // Before the key, so that a wrong PIN does not cost a second paste.
    daemon.unlock(env, &status).await?;
    let (key, found) = look(env, &mut daemon, &address, &workspace, from_file).await?;

    env.step();
    show(env, &found);
    if !found.projects.iter().any(|project| project.writes) {
        return Err(CliError::Usage {
            message: "the key opens no project where agents could work".into(),
            fix: "add the account to a project in Plane with the role Member, and run `murmur \
                  plane connect` again"
                .into(),
        });
    }
    let own_account = found.is_own_account || found.is_admin;
    if own_account {
        env.confirm_with("I know that, and want to use it", false)?;
    }
    let mut people = found.people;
    if is_own && people.iter().all(|one| one.id != found.account.id) {
        people.insert(0, found.account);
    }
    let you = you(env, &people)?;
    for text in [SENT, NOT_SENT, READERS] {
        env.note(text);
    }
    env.confirm_with("Connect Plane?", true)?;
    let ask = Request::Plane(PlaneAsk::Connect {
        address,
        workspace,
        key,
        you,
        own_account: own_account || is_own,
        name: wanted.name,
        account: None,
        switch: wanted.switch,
    });
    let reply = send(env, &mut daemon, &ask).await?;
    if is_used.is_some() && !wanted.switch {
        return finish(
            env,
            &reply,
            "The account is connected. `murmur plane accounts` shows all, and `murmur plane use` \
             chooses the one of a room.",
        );
    }
    finish(
        env,
        &reply,
        "Plane is connected. Next, choose the project of an agent with `murmur room project \
         <agent@machine>`, and turn tasks on with `murmur room tasks on`.",
    )
}

/// Goes on by itself if Plane only had too many requests.
pub(super) async fn send(
    env: &mut Env,
    daemon: &mut Daemon,
    ask: &Request,
) -> Result<Reply, CliError> {
    loop {
        match daemon.perform(env, ask).await {
            Err(error) if wait(env, &error).await => {}
            reply => return reply,
        }
    }
}

/// Whether the Human wants to use their own account.
fn whose(env: &mut Env) -> Result<bool, CliError> {
    env.step();
    let look = env.err_look();
    let accounts: [(&str, &[&str], &[&str]); 2] = [
        (
            "An account only for murmur (better)",
            &[
                "In Plane you see what your agents did, and what you did.",
                "Its key opens only the projects that you choose.",
            ],
            &["You make it once. It counts as one more user of your Plane."],
        ),
        (
            "Your own account",
            &["Nothing to set up."],
            &[
                "What agents do looks as if you did it.",
                "Whoever has the key can do all that you can, in every project.",
            ],
        ),
    ];
    for (title, pros, cons) in accounts {
        env.note(&format!(
            "{}{}",
            look.heading(title),
            look.sides(pros, cons)
        ));
    }
    let offers = [
        Offer::new("An account only for murmur", "Better."),
        Offer::new("Your own account", ""),
    ];
    Ok(env.choose("Which account?", &offers, TERMINAL)? == 1)
}

fn place(env: &mut Env, known: Option<(String, String)>) -> Result<(String, String), CliError> {
    env.step();
    let place = match known {
        Some(place) => place,
        None => {
            env.note(
                "Open your projects in Plane, and copy the address from the browser, such as \
                 https://plane.example.com/shop/projects.",
            );
            let check = |text: &str| read(text).map(|_| ());
            let question = "The address of any page of it";
            let typed = env.ask_checked((question, ""), &check, "an address", TERMINAL)?;
            read(&typed).map_err(|failure| CliError::Usage {
                message: failure.message,
                fix: failure.fix,
            })?
        }
    };
    env.finished(&format!("{}/{}", clean(&place.0), clean(&place.1)));
    Ok(place)
}

fn account(env: &mut Env, address: &str, workspace: &str, is_own: bool) -> Result<(), CliError> {
    env.step();
    if is_own {
        env.note("You use your own, so there is nothing to make.");
        return Ok(());
    }
    let members = page(address, &format!("{workspace}/settings/members"));
    let projects = page(address, &format!("{workspace}/settings/projects"));
    env.note(&format!(
        "1. Invite it to Plane: open {members} and press “Add member”. Give an e-mail address \
         that is not your own, and the role Member."
    ));
    env.note(
        "2. Do you sign in with Gitea, GitHub, Google or a company login? Then murmur needs a \
         user there first, with that e-mail address. Sign in to Plane with it once, best in a \
         private window.",
    );
    env.note(&format!(
        "3. Add it to the projects for your agents: open {projects}, choose the project, then \
         “Members”, and add the account as Member. Leave it out of all other projects."
    ));
    env.ask_line(
        "Press Enter once the account is there. ",
        "an answer",
        TERMINAL,
    )?;
    Ok(())
}

fn key_page(env: &mut Env, address: &str, is_own: bool) {
    env.step();
    let keys = page(address, KEY_PAGE);
    if is_own {
        env.note(&format!("1. Open {keys} in Plane."));
    } else {
        env.note(&format!(
            "1. Sign in to Plane as murmur's account, best in a private window, because you are signed in as yourself in the other one. Then open {keys} there."
        ));
    }
    env.note(
        "2. Press “Add personal access token”. Call it murmur, without an end date. Plane shows \
         the key only once: copy it.",
    );
    env.note(KEPT);
}

/// Waits until Plane takes requests again, if it only had too many. It counts them for
/// each key and minute, so nothing that was typed is wrong. The key stays in memory.
pub(super) async fn wait(env: &mut Env, error: &CliError) -> bool {
    let Some(seconds) = error.failure().wait().filter(|wait| *wait <= MAX_WAIT) else {
        return false;
    };
    let seconds = seconds + 1;
    env.busy(&format!(
        "Plane allows only so many requests a minute. murmur goes on by itself in {seconds} s, \
         and you need not type anything again. Ctrl+C stops it."
    ));
    sleep(Duration::from_secs(seconds)).await;
    true
}

/// Asks for a key until Plane takes one, or the Human stops.
async fn look(
    env: &mut Env,
    daemon: &mut Daemon,
    address: &str,
    workspace: &str,
    mut from_file: Option<Secret>,
) -> Result<(Secret, PlaneCheck), CliError> {
    let mut is_again = false;
    loop {
        // One that Plane had no time for was typed as well.
        let was_typed = from_file.is_none() || is_again;
        let key = match from_file.take() {
            Some(key) => key,
            None => typed_key(env)?,
        };
        env.busy("Looking what it opens...");
        let ask = Request::Plane(PlaneAsk::Check {
            address: address.into(),
            key: key.clone(),
            workspace: Some(workspace.into()),
        });
        match daemon.request(env, &ask).await {
            Ok(Reply::PlaneCheck(found)) => return Ok((key, found)),
            Ok(_) => return Err(CliError::UnexpectedReply),
            Err(error) if wait(env, &error).await => {
                is_again = was_typed;
                from_file = Some(key);
            }
            Err(error) if was_typed && code(&error).starts_with("plane.") => {
                env.warn(&error.failure());
                if !env.agree("Try it again?", true, TERMINAL)? {
                    return Err(CliError::Declined);
                }
            }
            Err(error) => return Err(error),
        }
    }
}

fn show(env: &mut Env, found: &PlaneCheck) {
    let version = match clean(&found.version) {
        none if none.trim().is_empty() => String::new(),
        version => format!(", Plane {version}"),
    };
    env.finished(&format!(
        "The key is that of {}{version}.",
        clean(&found.account.name)
    ));
    if found.is_own_account {
        env.note(
            "! This is your own account. What your agents do in Plane will look as if you did \
             it, and the key opens all that you can.",
        );
    } else if found.is_admin {
        env.note(
            "! This account manages the whole workspace. Whoever has the key can change \
             everything there. An account with the role Member is enough.",
        );
    }
    // Said above, with what it means.
    let findings = found.findings.iter();
    for one in findings.filter(|one| one.code != "plane.own_account") {
        env.note(&format!(
            "! {}: {}. What to do: {}.",
            clean(&one.message),
            clean(&one.why),
            clean(&one.fix)
        ));
    }
    let size = count(found.projects.len(), "project", "projects");
    let list = projects(&env.err_look(), &found.projects, &Status::default());
    env.note(&format!("It opens {size}:\n{list}"));
}

fn you(env: &mut Env, people: &[PlanePerson]) -> Result<Option<PlanePerson>, CliError> {
    if people.is_empty() {
        return Ok(None);
    }
    env.note(
        "Tasks that you write in Plane then start without asking you. Those of others wait for \
         your yes.",
    );
    let mut offers: Vec<_> = people
        .iter()
        .map(|one| Offer::new(clean(&one.name), ""))
        .collect();
    offers.push(Offer::new(
        "None of them",
        "Every task there then waits for your yes.",
    ));
    let place = env.choose("Who are you there?", &offers, TERMINAL)?;
    Ok(people.get(place).cloned())
}
