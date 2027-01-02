//! Rules, hooks and plugins in the settings of Claude Code.

use std::collections::BTreeMap;

use murmur_proto::{
    ClaudeHook, ClaudePlugin, ClaudeRefused, ClaudeRule, ClaudeScope, LiveParts, MAX_LISTED,
    PluginState, RuleKind, hide_keys,
};
use serde_json::Value;

use super::{
    files::{Places, look, read_json, shown, write},
    ordered::Ordered,
};

fn texts(list: &Value) -> impl Iterator<Item = String> {
    let all = list.as_array().into_iter().flatten();
    all.filter_map(|one| one.as_str().map(Into::into))
}

/// A command line without its keys.
fn hidden(line: &str) -> String {
    let words: Vec<String> = line.split(' ').map(Into::into).collect();
    hide_keys(&words).join(" ")
}

pub(super) fn rules_and_hooks(
    places: &Places,
    unread: &mut Vec<String>,
) -> (Vec<ClaudeRule>, Vec<ClaudeHook>) {
    let (mut rules, mut hooks) = (Vec::new(), Vec::new());
    for scope in ClaudeScope::ALL {
        let Some(file) = places.settings(scope) else {
            continue;
        };
        let settings = look(&file, unread);
        for kind in RuleKind::ALL {
            let all = texts(&settings["permissions"][kind.word()]);
            rules.extend(all.map(|rule| ClaudeRule { kind, rule, scope }));
        }
        for (event, groups) in settings["hooks"].as_object().into_iter().flatten() {
            for group in groups.as_array().into_iter().flatten() {
                let matcher = group["matcher"].as_str().unwrap_or_default();
                for hook in group["hooks"].as_array().into_iter().flatten() {
                    let what = ["command", "url", "prompt"];
                    let what = what.iter().find_map(|key| hook[*key].as_str());
                    let args = texts(&hook["args"]);
                    let line = what.map(Into::into).into_iter().chain(args);
                    hooks.push(ClaudeHook {
                        event: event.clone(),
                        matcher: matcher.to_owned(),
                        runs: hidden(&line.collect::<Vec<_>>().join(" ")),
                        scope,
                    });
                }
            }
        }
    }
    rules.truncate(MAX_LISTED);
    hooks.truncate(MAX_LISTED);
    (rules, hooks)
}

pub(super) fn plugins(
    places: &Places,
    live: Option<&LiveParts>,
    unread: &mut Vec<String>,
) -> Vec<ClaudePlugin> {
    let list = look(&places.config("plugins/installed_plugins.json"), unread);
    let mut on = BTreeMap::new();
    // The nearest one counts, so it comes last.
    for scope in ClaudeScope::ALL.into_iter().rev() {
        let settings = places.settings(scope).map(|file| look(&file, unread));
        let settings = settings.unwrap_or_default();
        for (name, is_on) in settings["enabledPlugins"].as_object().into_iter().flatten() {
            on.insert(name.clone(), *is_on != Value::Bool(false));
        }
    }
    let keys = places.keys();
    let mut all = Vec::new();
    for (name, installed) in list["plugins"].as_object().into_iter().flatten() {
        for one in installed.as_array().into_iter().flatten() {
            let folder = one["projectPath"].as_str();
            if folder.is_some_and(|folder| !keys.iter().any(|key| key == folder)) {
                continue;
            }
            let parts = live.into_iter().flat_map(|live| &live.plugins);
            let said = parts.filter(|part| part.name == *name).map(|part| {
                serde_json::from_value::<PluginState>(part.state.clone().into()).unwrap_or_default()
            });
            all.push(ClaudePlugin {
                name: name.clone(),
                scope: ClaudeScope::from_flag(one["scope"].as_str().unwrap_or("user")),
                state: match (said.last(), on.get(name)) {
                    // Turned on or off since the start of the agent.
                    (_, Some(false)) | (None, None) => PluginState::Disabled,
                    (Some(PluginState::Failed), _) => PluginState::Failed,
                    _ => PluginState::Enabled,
                },
                version: one["version"].as_str().unwrap_or_default().into(),
            });
        }
    }
    all.truncate(MAX_LISTED);
    all
}

pub(super) fn markets(places: &Places, unread: &mut Vec<String>) -> BTreeMap<String, String> {
    let list = look(&places.config("plugins/known_marketplaces.json"), unread);
    let all = list.as_object().into_iter().flatten().take(MAX_LISTED);
    all.map(|(name, market)| {
        let source = &market["source"];
        let from = ["repo", "url", "path"];
        let from = from.iter().find_map(|key| source[*key].as_str());
        (name.clone(), hidden(from.unwrap_or_default()))
    })
    .collect()
}

/// Puts a rule into the settings, or takes it out. All else in the file stays.
pub(super) fn change_rule(
    places: &Places,
    (kind, rule, scope): (RuleKind, &str, ClaudeScope),
    is_new: bool,
) -> Result<(), ClaudeRefused> {
    let file = places.settings(scope);
    let file = file.ok_or_else(|| ClaudeRefused::NotYours(rule.to_owned()))?;
    let missing = || ClaudeRefused::Missing(rule.to_owned());
    let mut settings = match read_json(&file)? {
        Some(settings) => settings,
        None if is_new => Ordered::empty(),
        None => return Err(missing()),
    };
    let rules = settings
        .part("permissions", Ordered::empty())
        .and_then(|all| all.part(kind.word(), Ordered::List(Vec::new())));
    let Some(Ordered::List(rules)) = rules else {
        return Err(ClaudeRefused::Unreadable(shown(&file)));
    };
    let one = Ordered::One(rule.into());
    match (is_new, rules.contains(&one)) {
        (true, true) => return Ok(()),
        (true, false) => rules.push(one),
        (false, true) => rules.retain(|known| *known != one),
        (false, false) => return Err(missing()),
    }
    let text = serde_json::to_string_pretty(&settings);
    let text = text.map_err(|_| ClaudeRefused::Unreadable(shown(&file)))?;
    write(&file, format!("{text}\n").as_bytes())
}
