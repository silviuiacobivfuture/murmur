//! Labels, modules, single work items and comments of the small Plane.

use murmur_plane::Id;
use serde_json::{Value, json};

use super::{
    PROJECT, id,
    plane::{Reply, World, conflict, missing, page, text},
};

impl World {
    /// As this person would do it.
    pub fn edit_as(&mut self, who: u32, item: Id, name: &str, value: Value) {
        self.item(item)["updated_by"] = json!(id(who));
        self.edit(item, name, value);
    }

    /// Of several changes of a description in a row Plane keeps the first value.
    pub fn remember(&mut self, item: &Value, by: Value, (name, value): (&str, Value), time: &str) {
        let field = match name {
            "name" | "state" | "labels" | "priority" => name,
            "description_html" => "description",
            _ => return,
        };
        let mut of_item = self.history.iter_mut().filter(|one| one["issue"] == *item);
        if let Some(last) = of_item.next_back()
            && field == "description"
            && last["field"] == field
            && last["actor"] == by
        {
            last["created_at"] = json!(time);
            return;
        }
        // Plane writes a list as a text.
        let value = match value {
            Value::Array(_) => json!(value.to_string()),
            _ => value,
        };
        self.history.push(
            json!({"issue": item, "field": field, "new_value": value, "actor": by,
            "created_at": time, "verb": "updated"}),
        );
    }

    pub fn labels(&mut self, method: &str, path: &[&str], query: &str, body: &Value) -> Reply {
        let same = self
            .labels
            .iter()
            .find(|label| label["name"] == body["name"]);
        let at = path
            .first()
            .and_then(|id| self.labels.iter().position(|one| one["id"] == *id));
        match (method, at) {
            ("GET", _) if path.is_empty() => (200, page(&self.labels, query)),
            ("POST", _) => match same {
                Some(label) => conflict(&label["id"]),
                None => {
                    let label =
                        json!({"id": self.new_id(), "name": body["name"], "color": body["color"]});
                    self.labels.push(label.clone());
                    (201, label)
                }
            },
            ("GET", Some(at)) => (200, self.labels[at].clone()),
            ("PATCH", Some(at)) => {
                self.labels[at]["name"] = body["name"].clone();
                self.labels[at]["color"] = body["color"].clone();
                (200, self.labels[at].clone())
            }
            ("DELETE", Some(at)) => {
                let gone = self.labels.remove(at)["id"].clone();
                // It vanishes from the work items, whose time does not move.
                for item in &mut self.items {
                    item["labels"]
                        .as_array_mut()
                        .unwrap()
                        .retain(|one| *one != gone);
                }
                (204, Value::Null)
            }
            _ => missing(),
        }
    }

    pub fn module(&mut self, method: &str, path: &[&str], query: &str, body: &Value) -> Reply {
        match method {
            "POST" => {
                for new in body["issues"].as_array().unwrap() {
                    if self.items.iter().any(|item| item["id"] == *new) {
                        self.in_module.push(new.as_str().unwrap().into());
                    }
                }
                let entries = self
                    .in_module
                    .iter()
                    .map(|item| json!({"id": id(5), "issue": item}));
                (200, entries.collect())
            }
            "DELETE" => {
                let item = path.first().copied().unwrap_or_default();
                self.in_module.retain(|one| one != item);
                // Only this moves the time, and putting it there does not.
                self.edit(item.parse().unwrap(), "x", Value::Null);
                (204, Value::Null)
            }
            _ => {
                let items: Vec<_> = self
                    .in_module
                    .iter()
                    .map(|item| json!({"id": item}))
                    .collect();
                (200, page(&items, query))
            }
        }
    }

    pub fn on_item(
        &mut self,
        method: &str,
        item: &str,
        path: &[&str],
        query: &str,
        body: &Value,
    ) -> Reply {
        let found = self.items.iter().find(|one| one["id"] == item);
        let Some(found) = found.filter(|one| one["archived_at"].is_null()).cloned() else {
            return missing();
        };
        let own: Id = item.parse().unwrap();
        match (method, path) {
            ("GET", []) => (200, found),
            ("PATCH", []) => {
                self.write(own, body);
                (200, self.item(own).clone())
            }
            ("DELETE", []) => {
                self.delete(own);
                (204, Value::Null)
            }
            (_, ["comments", rest @ ..]) => self.on_comment(method, own, rest, query, body),
            ("GET", ["activities"]) => {
                let of_item = self.history.iter().filter(|one| one["issue"] == item);
                let newest: Vec<_> = of_item.rev().cloned().collect();
                (200, page(&newest, query))
            }
            ("GET", ["relations"]) => {
                let mut all = json!({"blocking": [], "blocked_by": []});
                let other = |kind: &str| match kind {
                    "blocked_by" => "blocking".to_owned(),
                    "blocking" => "blocked_by".to_owned(),
                    other => other.to_owned(),
                };
                let of_item = self.relations.iter().filter_map(|(from, kind, to)| {
                    if from == item {
                        return Some((kind.clone(), to));
                    }
                    (to == item).then(|| (other(kind), from))
                });
                for (kind, to) in of_item {
                    if all[&kind].is_null() {
                        all[&kind] = json!([]);
                    }
                    let end = json!({"project_id": id(PROJECT), "issue_id": to});
                    all[kind].as_array_mut().unwrap().push(end);
                }
                (200, all)
            }
            ("POST", ["relations"]) => {
                let kind = text(body, "relation_type");
                let mut made = Vec::new();
                for other in body["issues"].as_array().unwrap() {
                    let other = other.as_str().unwrap();
                    let old = self
                        .relations
                        .iter()
                        .find(|one| one.0 == item && one.2 == other);
                    if old.is_none_or(|old| old.1 == kind) {
                        self.relations
                            .push((item.into(), kind.into(), other.into()));
                        made.push(json!({"id": other, "relation_type": kind}));
                    }
                }
                (201, made.into())
            }
            _ => missing(),
        }
    }

    pub fn on_comment(
        &mut self,
        method: &str,
        item: Id,
        path: &[&str],
        query: &str,
        body: &Value,
    ) -> Reply {
        let is_here = |one: &&Value| one["issue"] == json!(item);
        let at = path
            .first()
            .and_then(|id| self.comments.iter().position(|one| one["id"] == *id));
        match (method, at) {
            ("GET", _) if path.is_empty() => {
                let all: Vec<_> = self
                    .comments
                    .iter()
                    .filter(is_here)
                    .rev()
                    .cloned()
                    .collect();
                (200, page(&all, query))
            }
            ("GET", Some(at)) if is_here(&&self.comments[at]) => (200, self.comments[at].clone()),
            ("POST", _) => {
                let external = &body["external_id"];
                let old = self
                    .comments
                    .iter()
                    .find(|one| one["external_id"] == *external);
                if let (false, Some(old)) = (external.is_null(), old) {
                    return conflict(&old["id"]);
                }
                self.comment(item, text(body, "comment_html"));
                let comment = self.comments.last_mut().unwrap();
                comment["external_id"] = external.clone();
                comment["external_source"] = body["external_source"].clone();
                (201, comment.clone())
            }
            ("PATCH", Some(at)) => {
                let time = self.tick();
                self.comments[at]["comment_html"] = body["comment_html"].clone();
                self.comments[at]["updated_at"] = json!(time);
                self.edit(item, "x", Value::Null);
                (200, self.comments[at].clone())
            }
            ("DELETE", Some(at)) => {
                self.comments.remove(at);
                self.edit(item, "x", Value::Null);
                (204, Value::Null)
            }
            _ => missing(),
        }
    }
}
