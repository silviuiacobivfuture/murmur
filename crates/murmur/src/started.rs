//! `murmur started`: runs in the window that murmur opened for an agent. It gets
//! everything from the daemon and shows only the number of the start for it, once.

use std::{ffi::OsString, io::Read, path::PathBuf};

use clap::ArgMatches;
use murmur_client::Client;
use murmur_daemon::StartError;
use murmur_proto::{Failure, Reply, Request, StartAsk, StartReply, StartRun};

use crate::{
    Outcome, arguments,
    companion::terminal,
    launch::{self, Begin, Ended},
};

pub async fn run(matches: ArgMatches) -> Outcome {
    let id = arguments(&matches).pop().unwrap_or_default();
    if id.chars().all(|c| c.is_ascii_alphanumeric()) {
        // Only a Mac has one.
        let _ = std::fs::remove_file(terminal::script(&id));
    }
    let run = match ask(StartAsk::Take { id: id.clone() }).await {
        Ok(StartReply::Run(run)) => run,
        Ok(_) => return stay(Failure::from(&StartError::Over)),
        Err(failure) => return stay(failure),
    };
    let ended = begin(&id, run).await;
    // Of no interest once the agent joined. Without it, screens would wait in vain.
    let failure = match &ended {
        Err(failure) => failure.clone(),
        Ok(_) => Failure::from(&StartError::Closed),
    };
    let _ = ask(StartAsk::Ran {
        id,
        failure: Some(failure),
    })
    .await;
    match ended {
        Err(failure) => stay(failure),
        Ok(Ended::Itself(0)) => Ok(0),
        Ok(Ended::Itself(code)) => {
            eprintln!("\nClaude ended with an error. Its last words are above.");
            wait_for_enter();
            Ok(code)
        }
        Ok(Ended::Wanted) => Ok(0),
    }
}

async fn begin(id: &str, run: StartRun) -> Result<Ended, Failure> {
    std::env::set_current_dir(&run.folder).map_err(|error| Failure {
        code: "start.window".into(),
        message: format!("the folder {} could not be used", run.folder),
        why: error.to_string(),
        fix: "check that it is there, then start the agent again".into(),
    })?;
    let known = std::env::var_os("PATH").unwrap_or_default();
    let own = run.path.iter().map(PathBuf::from);
    let path = std::env::join_paths(own.chain(std::env::split_paths(&known)));
    let begin = Begin {
        program: OsString::from(&run.program),
        path: path.ok(),
        key: Some(run.key.0).filter(|key| !key.is_empty()),
        marks: Some(run.marks).filter(|marks| !marks.is_empty()),
        restarts: run.own,
        is_new: true,
    };
    launch::keep(run.arguments, begin, async || {
        let ran = StartAsk::Ran {
            id: id.to_owned(),
            failure: None,
        };
        let _ = ask(ran).await;
    })
    .await
}

async fn ask(ask: StartAsk) -> Result<StartReply, Failure> {
    let failed = |error: murmur_client::ClientError| error.failure();
    let mut client = Client::connect(&murmur_client::default_path())
        .await
        .map_err(failed)?;
    match client.request(&Request::Start(ask)).await.map_err(failed)? {
        Reply::Start(reply) => Ok(reply),
        _ => Err(Failure::from(&StartError::Over)),
    }
}

/// The window would close before anybody could read why.
fn stay(failure: Failure) -> Outcome {
    eprintln!(
        "murmur: {}\n{}\n{}",
        failure.message, failure.why, failure.fix
    );
    eprintln!("\nMore about it: murmur explain {}", failure.code);
    wait_for_enter();
    Ok(murmur_cli::exit::FAILED)
}

fn wait_for_enter() {
    eprintln!("Press Enter to close this window.");
    let _ = std::io::stdin().read(&mut [0]);
}
