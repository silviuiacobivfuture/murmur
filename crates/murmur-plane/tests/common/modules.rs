//! Modules that somebody makes with the API, as version 1.4.1 answers.

use serde_json::{Value, json};

use super::{
    id,
    plane::{Reply, World, conflict, missing, page},
};

impl World {
    pub fn is_made(&self, module: &str) -> bool {
        self.modules.iter().any(|one| one["id"] == module)
    }

    pub fn new_module(&mut self, body: &Value) -> Reply {
        if !self.has_modules {
            let text = "Modules are not enabled for this project";
            return (400, json!({"non_field_errors": [text]}));
        }
        // It looks at the ID first, and at the name only when it saves.
        let external = &body["external_id"];
        let mut all = self.modules.iter();
        if let Some(old) = all.find(|one| !external.is_null() && one["external_id"] == *external) {
            return conflict(&old["id"]);
        }
        if body["name"] == "M" || self.modules.iter().any(|one| one["name"] == body["name"]) {
            return (
                400,
                json!({"error": "Module with this name already exists"}),
            );
        }
        let mut module = json!({"id": self.new_id(), "description": "", "lead": null,
            "start_date": null, "target_date": null, "status": "backlog"});
        for (name, value) in body.as_object().unwrap() {
            module[name] = value.clone();
        }
        self.modules.push(module.clone());
        (201, module)
    }

    pub fn on_module(&mut self, method: &str, module: &str, body: &Value) -> Reply {
        let Some(found) = self.modules.iter_mut().find(|one| one["id"] == module) else {
            return missing();
        };
        match method {
            "GET" => (200, found.clone()),
            "PATCH" => {
                for (name, value) in body.as_object().unwrap() {
                    found[name] = value.clone();
                }
                (200, found.clone())
            }
            _ => missing(),
        }
    }

    pub fn in_made(&mut self, method: &str, module: &str, query: &str, body: &Value) -> Reply {
        if method == "POST" {
            for new in body["issues"].as_array().unwrap() {
                let pair = (module.to_owned(), new.as_str().unwrap().to_owned());
                let is_there = self.items.iter().any(|item| item["id"] == *new);
                if is_there && !self.in_modules.contains(&pair) {
                    self.in_modules.push(pair);
                }
            }
        }
        let inside = self.in_modules.iter().filter(|one| one.0 == module);
        match method {
            "POST" => {
                let entries = inside.map(|(_, item)| json!({"id": id(5), "issue": item}));
                (200, entries.collect())
            }
            "GET" => {
                let items: Vec<_> = inside.map(|(_, item)| json!({"id": item})).collect();
                (200, page(&items, query))
            }
            _ => missing(),
        }
    }
}
