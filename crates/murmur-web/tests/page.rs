//! Runs the page's own scripts in Node, with a stand-in for the browser.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::process::Command;

use murmur_core::Address;
use murmur_proto::{NamedAct, TaskAct, TaskDraft, TaskPart, TaskState};

fn run(script: &str) {
    run_with(script, &[]);
}

fn run_with(script: &str, given: &[(&str, String)]) {
    let folder = env!("CARGO_MANIFEST_DIR");
    let run = Command::new("node")
        .arg(script)
        .current_dir(folder)
        .envs(given.iter().map(|(name, value)| (name, value)))
        .output();
    let output = match run {
        Ok(output) => output,
        // Building murmur does not need Node, but CI must not skip this.
        Err(error) if std::env::var_os("CI").is_none() => {
            eprintln!("skipped, because Node did not start: {error}");
            return;
        }
        Err(error) => panic!("Node did not start: {error}"),
    };
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{said}");
}

#[test]
fn the_page_never_offers_somebody_who_cannot_be_reached() {
    run("tests/page.mjs");
}

#[test]
fn the_module_in_claude_code_reads_what_claude_code_gives() {
    run("tests/told.mjs");
}

#[test]
fn the_window_and_the_page_use_the_same_words() {
    run("tests/words.mjs");
}

#[test]
fn the_settings_have_tabs_and_a_search() {
    run("tests/settings.mjs");
}

#[test]
fn the_inbox_groups_chooses_and_keeps_what_was_answered() {
    run("tests/inbox.mjs");
}

#[test]
fn a_shared_room_offers_what_its_owner_allows_and_loses_no_text() {
    run("tests/share.mjs");
}

#[test]
fn a_person_has_a_chat_apart_from_agents() {
    run("tests/persons.mjs");
}

#[test]
fn what_agents_write_and_do_stands_in_their_chats() {
    run("tests/steps.mjs");
}

#[test]
fn what_people_ask_each_other_for_is_text_and_a_yes_needs_the_password() {
    run("tests/around.mjs");
}

#[test]
fn a_machine_says_what_an_update_did_and_what_waits() {
    run("tests/moved.mjs");
}

#[test]
fn limits_say_what_stops_and_money_is_an_estimate() {
    run("tests/limits.mjs");
}

#[test]
fn the_chats_say_where_each_agent_is_and_the_removed_ones_can_only_be_read() {
    run("tests/talks.mjs");
}

#[test]
fn what_is_pasted_is_shown_and_checked() {
    run("tests/pasted.mjs");
}

#[test]
fn what_waits_in_another_room_is_answered_from_home() {
    run("tests/home.mjs");
}

#[test]
fn the_map_is_clear_and_a_move_says_what_changes() {
    run("tests/map.mjs");
}

#[test]
fn the_log_asks_for_the_password_and_says_what_is_not_known() {
    run("tests/log.mjs");
}

#[test]
fn a_phone_finds_the_machine_that_took_over() {
    run("tests/passes.mjs");
}

#[test]
fn a_key_never_answers_what_was_not_marked() {
    run("tests/keys.mjs");
}

#[test]
fn the_keys_come_back_and_one_button_is_strong() {
    run("tests/focus.mjs");
}

#[test]
fn a_phone_signs_what_it_asks_for() {
    run("tests/signing.mjs");
}

#[test]
fn the_page_checks_names_as_the_program_does() {
    run("tests/names.mjs");
}

#[test]
fn the_style_of_a_late_script_comes_first() {
    run("tests/late.mjs");
}

#[test]
fn the_parts_of_the_last_copy_go_one_by_one_or_all() {
    run("tests/clips.mjs");
}

#[test]
fn an_agent_is_never_named_without_its_machine() {
    run("tests/who.mjs");
}

#[test]
fn a_wish_to_somebody_else_says_what_became_of_it() {
    run("tests/agents.mjs");
}

#[test]
fn commands_and_the_model_of_an_agent_are_set_from_its_chat() {
    run("tests/drive.mjs");
}

#[test]
fn the_texts_for_agents_are_written_and_never_lost() {
    run("tests/context.mjs");
}

#[test]
fn a_message_without_an_address_is_sent_once_and_never_lost() {
    run("tests/route.mjs");
}

#[test]
fn the_page_shows_all_that_the_window_shows() {
    run("tests/shown.mjs");
}

#[test]
fn no_sentence_on_a_screen_is_too_long() {
    run("tests/sentences.mjs");
}

#[test]
fn the_shared_controls_do_what_they_say() {
    run("tests/gallery.mjs");
}

/// Every act that is about a task, as the page names it.
fn acts() -> Vec<(&'static str, NamedAct)> {
    let task = || "SHOP-1".to_owned();
    let text = String::new;
    let agent = || "api@desk".parse::<Address>().unwrap();
    let draft = TaskDraft {
        title: text(),
        why: text(),
        done_when: text(),
        not: text(),
    };
    let to = |state| TaskAct::Move {
        task: task(),
        to: state,
        why: text(),
    };
    vec![
        (
            "comment",
            TaskAct::Comment {
                task: task(),
                text: text(),
            },
        ),
        (
            "edit",
            TaskAct::Edit {
                task: task(),
                draft,
            },
        ),
        (
            "give",
            TaskAct::Give {
                task: task(),
                to: agent(),
                note: text(),
            },
        ),
        ("begin", TaskAct::Begin { task: task() }),
        (
            "finish",
            TaskAct::Finish {
                task: task(),
                result: text(),
                checked: text(),
            },
        ),
        (
            "give_back",
            TaskAct::GiveBack {
                task: task(),
                missing: text(),
            },
        ),
        ("accept", TaskAct::Accept { task: task() }),
        (
            "wait",
            TaskAct::Wait {
                task: task(),
                what: text(),
            },
        ),
        (
            "stop",
            TaskAct::Stop {
                task: task(),
                why: text(),
            },
        ),
        (
            "review",
            TaskAct::Review {
                task: task(),
                by: agent(),
            },
        ),
        ("to_do", to(TaskState::ToDo)),
        ("later", to(TaskState::Later)),
        (
            "cancel",
            TaskAct::Cancel {
                task: task(),
                why: text(),
            },
        ),
        (
            "unclear",
            TaskAct::Unclear {
                task: task(),
                what: text(),
            },
        ),
        (
            "allow",
            TaskAct::Allow {
                task: task(),
                text: None,
            },
        ),
        (
            "put_away",
            TaskAct::PutAway {
                task: task(),
                acts: vec![],
            },
        ),
    ]
}

#[test]
fn tasks_and_plane_offer_what_is_possible_and_keep_no_key() {
    let letter = |part: &TaskPart| match part {
        TaskPart::Human => 'h',
        TaskPart::Lead => 'l',
        TaskPart::Worker => 'w',
        TaskPart::Reviewer => 'r',
        TaskPart::Murmur => 'm',
    };
    let mut rules = String::new();
    for (name, act) in acts() {
        for state in TaskState::ALL {
            let who = act.allowed(state).map_or(String::new(), |(parts, _)| {
                parts.iter().map(letter).collect::<String>()
            });
            let state = serde_json::to_value(state).unwrap();
            rules += &format!("{name} {} {who}\n", state.as_str().unwrap());
        }
    }
    run_with("tests/tasks.mjs", &[("TASK_RULES", rules)]);
}

#[test]
fn the_password_and_the_machines_of_the_human_are_in_the_settings() {
    run("tests/own.mjs");
}

#[test]
fn backups_and_a_lost_machine_are_asked_for_step_by_step() {
    run("tests/backup.mjs");
}

#[test]
fn nets_are_listed_and_a_room_moves_after_a_second_yes() {
    run("tests/nets.mjs");
}

#[test]
fn files_are_shown_searched_and_changed() {
    run("tests/viewer.mjs");
}
