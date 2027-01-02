//! What the small Plane knows and how it answers.

use murmur_plane::Id;
use serde_json::{Map, Value, json};

use super::{PROJECT, Seen, id};

pub struct World {
    pub key: String,
    pub items: Vec<Value>,
    pub comments: Vec<Value>,
    /// What was done to work items, as Plane keeps it.
    pub history: Vec<Value>,
    /// Plane names whoever changed something last, also for the API. Off for tests from
    /// before murmur looked at that.
    pub names_all: bool,
    pub labels: Vec<Value>,
    pub members: Vec<Value>,
    /// Pairs with a kind: the first is `kind` to the second.
    pub relations: Vec<(String, String, String)>,
    pub in_module: Vec<String>,
    /// Those that somebody made with the API, besides the one that is always there.
    pub modules: Vec<Value>,
    /// Pairs of a module and a work item, for those.
    pub in_modules: Vec<(String, String)>,
    pub has_modules: bool,
    /// The steps of the scale. Empty: the project uses no estimates.
    pub points: Vec<Value>,
    pub is_archived: bool,
    /// The account of the key was taken out of the project.
    pub is_out: bool,
    /// The project was deleted.
    pub is_gone: bool,
    /// Of the account, in the project.
    pub role: u16,
    /// Further projects that the account sees. It is no member of them.
    pub others: Vec<Value>,
    pub states: Vec<Value>,
    /// Items with the same time come in another order on every second request, as
    /// a database may do it.
    pub turn: usize,
    pub now: u32,
    /// The day by its clock, such as 2026-03-01.
    pub day: String,
    next: u32,
}

pub type Reply = (u16, Value);

pub fn text<'a>(value: &'a Value, name: &str) -> &'a str {
    value[name].as_str().unwrap_or_default()
}

pub fn state(number: u32, name: &str, group: &str, sequence: f64) -> Value {
    json!({"id": id(number), "name": name, "group": group, "sequence": sequence,
        "default": number == 20})
}

/// A project that everybody in the workspace sees.
pub fn open_project(number: u32, name: &str) -> Value {
    json!({"id": id(number), "name": name, "identifier": "OPEN", "description": "",
        "is_member": false, "member_role": null, "network": 2, "archived_at": null,
        "module_view": true, "cycle_view": false})
}

pub fn missing() -> Reply {
    (
        404,
        json!({"error": "The requested resource does not exist."}),
    )
}

pub fn conflict(id: &Value) -> Reply {
    (409, json!({"error": "already exists", "id": id}))
}

impl World {
    pub fn new() -> Self {
        let member = |number, role, active| {
            json!({"id": id(number), "first_name": "A", "last_name": "B", "display_name": "",
                "email": "a@b.example", "role": role, "is_active": active, "is_bot": false})
        };
        Self {
            key: String::new(),
            items: Vec::new(),
            comments: Vec::new(),
            history: Vec::new(),
            names_all: false,
            labels: Vec::new(),
            members: vec![
                member(10, 20, true),
                member(11, 5, true),
                member(12, 15, false),
            ],
            relations: Vec::new(),
            in_module: Vec::new(),
            modules: Vec::new(),
            in_modules: Vec::new(),
            has_modules: true,
            points: Vec::new(),
            is_archived: false,
            is_out: false,
            is_gone: false,
            role: 15,
            others: Vec::new(),
            states: vec![
                state(21, "Done", "completed", 9.0),
                state(20, "Todo", "unstarted", 1.5),
                state(22, "New", "invented", 10.0),
            ],
            turn: 0,
            now: 0,
            day: "2026-03-01".into(),
            next: 1000,
        }
    }

    /// The time in the time zone of the owner of the key, one second later each time.
    pub fn tick(&mut self) -> String {
        self.now += 1;
        self.time()
    }

    pub fn time(&self) -> String {
        let (minutes, seconds) = (self.now / 60, self.now % 60);
        let hours = 2 + minutes / 60;
        format!(
            "{}T{hours:02}:{:02}:{seconds:02}.000001+02:00",
            self.day,
            minutes % 60
        )
    }

    pub fn new_id(&mut self) -> Id {
        self.next += 1;
        id(self.next)
    }

    pub fn add(&mut self, title: &str) -> Id {
        let time = self.tick();
        self.add_at(title, &time)
    }

    pub fn add_at(&mut self, title: &str, time: &str) -> Id {
        let new = self.new_id();
        self.items.push(json!({
            "id": new, "project": id(PROJECT), "sequence_id": self.next, "name": title,
            "description_html": "<p></p>", "state": id(20), "priority": "none", "assignees": [],
            "labels": [], "parent": null, "start_date": null, "target_date": null,
            "estimate_point": null, "external_source": null, "external_id": null, "archived_at": null,
            "created_by": id(10), "created_at": time, "updated_at": time, "completed_at": null,
        }));
        new
    }

    pub fn item(&mut self, wanted: Id) -> &mut Value {
        let wanted = json!(wanted);
        self.items
            .iter_mut()
            .find(|item| item["id"] == wanted)
            .unwrap()
    }

    /// As a person would do it in the browser.
    pub fn edit(&mut self, item: Id, name: &str, value: Value) {
        let time = self.tick();
        let item = self.item(item);
        let by = item["updated_by"].clone();
        item[name] = value.clone();
        item["updated_at"] = json!(time);
        let item = item["id"].clone();
        self.remember(&item, by, (name, value), &time);
    }

    pub fn delete(&mut self, item: Id) {
        let item = json!(item);
        self.items.retain(|one| one["id"] != item);
    }

    pub fn comment(&mut self, item: Id, html: &str) -> Id {
        let (new, time) = (self.new_id(), self.tick());
        self.comments.push(json!({
            "id": new, "issue": item, "comment_html": html, "actor": id(10),
            "external_source": null, "external_id": null, "created_at": time, "updated_at": time,
        }));
        self.edit(item, "x", Value::Null);
        new
    }

    pub fn handle(&mut self, request: &Seen) -> Reply {
        self.turn += 1;
        let (path, query) = request.path.split_once('?').unwrap_or((&request.path, ""));
        if path == "/api/instances/" {
            let instance = json!({"edition": "PLANE_COMMUNITY", "current_version": "1.4.1"});
            return (200, json!({"instance": instance, "config": {}}));
        }
        let Some(path) = path.strip_prefix("/api/v1/") else {
            return (404, json!({"error": "Page not found."}));
        };
        match &request.key {
            None => {
                let text = "Authentication credentials were not provided.";
                return (401, json!({"detail": text}));
            }
            Some(key) if *key != self.key => {
                return (403, json!({"detail": "Given API token is not valid"}));
            }
            Some(_) => {}
        }
        if path == "users/me/" {
            return (
                200,
                json!({"id": id(10), "display_name": "ana", "email": "ana@b.example"}),
            );
        }
        let forbidden = json!({"detail": "You do not have permission to perform this action."});
        let Some(path) = path.strip_prefix("workspaces/team/") else {
            return (403, forbidden);
        };
        if let Some(name) = path.strip_prefix("work-items/") {
            let number = name
                .trim_end_matches('/')
                .strip_prefix("WEB-")
                .unwrap_or("0");
            let number = json!(number.parse::<u32>().unwrap());
            let found = self.items.iter().find(|item| item["sequence_id"] == number);
            return found.map_or_else(missing, |item| (200, item.clone()));
        }
        if path == "projects/" {
            let own = (!self.is_gone).then(|| self.project());
            let all: Vec<_> = own.into_iter().chain(self.others.clone()).collect();
            return (200, page(&all, query));
        }
        if path == "members-lite/" {
            return (200, page(&self.members, query));
        }
        // Whoever is in the workspace sees a public project, and nothing in it.
        let other = |one: &&Value| path == format!("projects/{}/", text(one, "id"));
        if let Some(other) = self.others.iter().find(other) {
            return (200, other.clone());
        }
        let project = format!("projects/{}/", id(PROJECT));
        let Some(path) = path.strip_prefix(project.as_str()) else {
            return (403, forbidden);
        };
        if self.is_gone && path.is_empty() {
            return missing();
        }
        if (self.is_gone || self.is_out) && !path.is_empty() {
            return (403, forbidden);
        }
        let parts: Vec<_> = path.split('/').filter(|part| !part.is_empty()).collect();
        self.in_project(&request.method, &parts, query, &request.body)
    }

    fn project(&self) -> Value {
        json!({"id": id(PROJECT), "name": "Web\u{202e}", "identifier": "WEB", "description": "",
            "is_member": !self.is_out, "member_role": self.role, "network": 0, "archived_at": self.is_archived.then_some("2026-01-01T00:00:00Z"),
            "module_view": self.has_modules, "cycle_view": false,
            "estimate": (!self.points.is_empty()).then(|| id(50))})
    }

    fn in_project(&mut self, method: &str, path: &[&str], query: &str, body: &Value) -> Reply {
        match (method, path) {
            ("GET", []) => (200, self.project()),
            ("GET", ["states"]) => (200, page(&self.states, query)),
            ("GET", ["modules-lite"]) => {
                let module = json!({"id": id(30), "name": "M", "description": "", "status": "planned",
                    "lead": null, "start_date": "2026-01-02", "target_date": null});
                let all: Vec<_> = [module].into_iter().chain(self.modules.clone()).collect();
                (200, page(&all, query))
            }
            ("GET", ["estimates", _, "estimate-points"]) => (200, json!(self.points)),
            ("POST", ["modules"]) => self.new_module(body),
            (_, ["modules", module]) => self.on_module(method, module, body),
            ("GET", ["cycles-lite"]) => {
                let cycle = json!({"id": id(40), "name": "C", "description": null,
                    "start_date": "2026-01-02T00:00:00Z", "end_date": null});
                (200, page(&[cycle], query))
            }
            ("GET", ["project-members-lite"]) => (200, page(&self.members, query)),
            ("POST", ["project-members"]) => {
                if self.members.iter().any(|one| one["id"] == body["member"]) {
                    return (400, json!({"error": "The payload is not valid"}));
                }
                self.members
                    .push(json!({"id": body["member"], "role": body["role"], "is_active": true}));
                (
                    201,
                    json!({"id": id(77), "member": body["member"], "role": body["role"]}),
                )
            }
            ("DELETE", ["project-members", _]) => (204, Value::Null),
            (_, ["labels", rest @ ..]) => self.labels(method, rest, query, body),
            (_, ["modules", module, "module-issues"]) if self.is_made(module) => {
                self.in_made(method, module, query, body)
            }
            (_, ["modules", _, "module-issues", rest @ ..]) => {
                self.module(method, rest, query, body)
            }
            (_, ["cycles", _, "cycle-issues"]) => (200, page(&[], query)),
            ("GET", ["work-items"]) => self.list(query),
            ("POST", ["work-items"]) => self.create(body),
            (_, ["work-items", item, rest @ ..]) => self.on_item(method, item, rest, query, body),
            _ => missing(),
        }
    }

    fn list(&self, query: &str) -> Reply {
        if let Some(wanted) = param(query, "external_id") {
            let found = self.items.iter().find(|item| item["external_id"] == wanted);
            return found.map_or_else(missing, |item| (200, item.clone()));
        }
        let shown = self
            .items
            .iter()
            .filter(|item| item["archived_at"].is_null());
        let mut items: Vec<_> = shown.filter(|_| !self.is_archived).cloned().collect();
        if self.turn.is_multiple_of(2) {
            items.reverse();
        }
        match param(query, "order_by") {
            Some("-updated_at") => {
                items.sort_by(|a, b| text(b, "updated_at").cmp(text(a, "updated_at")));
            }
            _ => items.sort_by_key(|item| item["sequence_id"].as_u64()),
        }
        (200, page(&items, query))
    }

    fn create(&mut self, body: &Value) -> Reply {
        let external = &body["external_id"];
        if !external.is_null()
            && let Some(old) = self
                .items
                .iter()
                .find(|item| item["external_id"] == *external)
        {
            return conflict(&old["id"]);
        }
        let new = self.add("");
        self.write(new, body);
        (201, self.item(new).clone())
    }

    pub fn write(&mut self, item: Id, body: &Value) {
        // Only members who are more than guests can be assigned; others are left out.
        let can = |wanted: &Value| {
            self.members.iter().any(|one| {
                one["id"] == *wanted && one["role"].as_u64() >= Some(15) && one["is_active"] == true
            })
        };
        let mut body = body.as_object().cloned().unwrap_or_else(Map::new);
        if let Some(Value::Array(all)) = body.get_mut("assignees") {
            all.retain(can);
        }
        if self.names_all {
            self.item(item)["updated_by"] = json!(id(10));
        }
        for (name, value) in body {
            self.edit(item, &name, value);
        }
    }
}

fn param<'a>(query: &'a str, name: &str) -> Option<&'a str> {
    let mut pairs = query.split('&').filter_map(|pair| pair.split_once('='));
    pairs.find(|(key, _)| *key == name).map(|(_, value)| value)
}

/// One page with the chosen fields, as Plane numbers and cuts them.
pub fn page(all: &[Value], query: &str) -> Value {
    let size: usize = param(query, "per_page").unwrap_or("1000").parse().unwrap();
    assert!((1..=1000).contains(&size), "{query}");
    let number = param(query, "cursor").and_then(|cursor| cursor.split(':').nth(1));
    let skip = number.unwrap_or("0").parse::<usize>().unwrap() * size;
    let fields = param(query, "fields").map(|fields| fields.split(',').collect::<Vec<_>>());
    let results = all.iter().skip(skip).take(size).map(|one| {
        let mut one = one.as_object().cloned().unwrap();
        if let Some(fields) = &fields {
            one.retain(|name, _| fields.contains(&name.as_str()));
        }
        Value::Object(one)
    });
    json!({"results": results.collect::<Vec<_>>(), "total_count": all.len(),
        "next_page_results": all.len() > skip + size, "next_cursor": "", "count": size})
}
