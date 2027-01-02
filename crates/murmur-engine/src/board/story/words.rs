//! What a step is called in Plane, in the languages that a room can have.

use murmur_proto::{AgentRef, Language, Priority, TaskAct, TaskState};

/// What a step did. What has a comment of its own, or is a check by a program, is none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::board) enum Kind {
    Nothing,
    Made,
    Given(AgentRef),
    Begun,
    Finished,
    Reviewer(AgentRef),
    Proven,
    Accepted,
    GivenBack,
    Stopped,
    Moved(TaskState),
    Cancelled,
    Edited,
    Planned,
    Goal,
    Waits,
    GoesOn,
    Written,
    Time,
    Priority(Priority),
    Allowed,
    Unclear,
}

impl Kind {
    pub(in crate::board) fn of(act: &TaskAct) -> Self {
        match act {
            TaskAct::New { .. } => Self::Made,
            TaskAct::Give { to, .. } => Self::Given(to.clone()),
            TaskAct::Begin { .. } => Self::Begun,
            TaskAct::Finish { .. } => Self::Finished,
            TaskAct::Review { by, .. } => Self::Reviewer(by.clone()),
            TaskAct::Proof { .. } => Self::Proven,
            TaskAct::Accept { .. } => Self::Accepted,
            TaskAct::GiveBack { .. } => Self::GivenBack,
            TaskAct::Stop { .. } => Self::Stopped,
            TaskAct::Move { to, .. } | TaskAct::Follow { to, .. } => Self::Moved(*to),
            TaskAct::Cancel { .. } => Self::Cancelled,
            TaskAct::Edit { .. } => Self::Edited,
            TaskAct::Plan { goal: true, .. } => Self::Goal,
            TaskAct::Plan { .. } => Self::Planned,
            TaskAct::Wait { what, .. } if what.trim().is_empty() => Self::GoesOn,
            TaskAct::Wait { .. } => Self::Waits,
            TaskAct::Written { .. } => Self::Written,
            TaskAct::Time { .. } => Self::Time,
            TaskAct::Priority { priority, .. } => Self::Priority(*priority),
            TaskAct::Allow { .. } => Self::Allowed,
            TaskAct::Unclear { .. } => Self::Unclear,
            _ => Self::Nothing,
        }
    }

    /// What murmur decides by itself, unlike what it only writes down for an agent.
    pub(super) fn is_by_murmur(&self) -> bool {
        matches!(
            self,
            Self::Reviewer(_) | Self::Stopped | Self::Moved(_) | Self::Given(_)
        )
    }

    /// In English, Romanian, German, French, Spanish and Italian. `{}` is an agent.
    pub(super) fn words(&self) -> [&'static str; 6] {
        match self {
            Self::Nothing => [""; 6],
            Self::Made => ["made", "creată", "erstellt", "créée", "creada", "creata"],
            Self::Given(_) => [
                "given to {}",
                "dată lui {}",
                "an {} gegeben",
                "donnée à {}",
                "dada a {}",
                "data a {}",
            ],
            Self::Begun => [
                "begun",
                "începută",
                "begonnen",
                "commencée",
                "empezada",
                "iniziata",
            ],
            Self::Finished => [
                "finished, now in review",
                "terminată, acum la verificare",
                "fertig, jetzt in Prüfung",
                "terminée, maintenant en vérification",
                "terminada, ahora en revisión",
                "finita, ora in revisione",
            ],
            Self::Reviewer(_) => [
                "{} reviews it",
                "{} o verifică",
                "{} prüft sie",
                "{} la vérifie",
                "{} la revisa",
                "{} la controlla",
            ],
            Self::Proven => [
                "reviewed",
                "verificată",
                "geprüft",
                "vérifiée",
                "revisada",
                "controllata",
            ],
            Self::Accepted => [
                "accepted",
                "acceptată",
                "angenommen",
                "acceptée",
                "aceptada",
                "accettata",
            ],
            Self::GivenBack => [
                "given back",
                "dată înapoi",
                "zurückgegeben",
                "rendue",
                "devuelta",
                "restituita",
            ],
            Self::Stopped => [
                "stopped",
                "oprită",
                "gestoppt",
                "arrêtée",
                "parada",
                "fermata",
            ],
            Self::Moved(TaskState::Later) => [
                "moved to Later",
                "mutată la Mai târziu",
                "auf Später verschoben",
                "remise à plus tard",
                "pasada a Más tarde",
                "spostata a Più tardi",
            ],
            Self::Moved(TaskState::ToDo) => [
                "moved to To do",
                "mutată la De făcut",
                "auf Zu tun verschoben",
                "remise dans À faire",
                "pasada a Por hacer",
                "spostata a Da fare",
            ],
            Self::Moved(_) => [
                "moved",
                "mutată",
                "verschoben",
                "déplacée",
                "movida",
                "spostata",
            ],
            Self::Cancelled => [
                "cancelled",
                "anulată",
                "abgebrochen",
                "annulée",
                "cancelada",
                "annullata",
            ],
            Self::Edited => [
                "written again",
                "rescrisă",
                "neu geschrieben",
                "réécrite",
                "escrita de nuevo",
                "riscritta",
            ],
            Self::Planned => [
                "planned",
                "planificată",
                "geplant",
                "planifiée",
                "planificada",
                "pianificata",
            ],
            Self::Goal => [
                "made a goal",
                "devenită obiectiv",
                "zum Ziel gemacht",
                "devenue un objectif",
                "convertida en objetivo",
                "diventata un obiettivo",
            ],
            Self::Waits => [
                "waits",
                "așteaptă",
                "wartet",
                "en attente",
                "en espera",
                "in attesa",
            ],
            Self::GoesOn => [
                "goes on",
                "continuă",
                "geht weiter",
                "reprise",
                "continúa",
                "riprende",
            ],
            Self::Written => [
                "written, not tested",
                "scrisă, netestată",
                "geschrieben, nicht getestet",
                "écrite, non testée",
                "escrita, sin probar",
                "scritta, non provata",
            ],
            Self::Time => [
                "time set",
                "timp stabilit",
                "Zeit gesetzt",
                "temps fixé",
                "tiempo fijado",
                "tempo fissato",
            ],
            Self::Priority(Priority::Urgent) => [
                "priority: urgent",
                "prioritate: urgentă",
                "Priorität: dringend",
                "priorité : urgente",
                "prioridad: urgente",
                "priorità: urgente",
            ],
            Self::Priority(Priority::High) => [
                "priority: high",
                "prioritate: mare",
                "Priorität: hoch",
                "priorité : haute",
                "prioridad: alta",
                "priorità: alta",
            ],
            Self::Priority(Priority::Medium) => [
                "priority: medium",
                "prioritate: medie",
                "Priorität: mittel",
                "priorité : moyenne",
                "prioridad: media",
                "priorità: media",
            ],
            Self::Priority(Priority::Low) => [
                "priority: low",
                "prioritate: mică",
                "Priorität: niedrig",
                "priorité : basse",
                "prioridad: baja",
                "priorità: bassa",
            ],
            Self::Priority(Priority::None) => [
                "priority: none",
                "prioritate: fără",
                "Priorität: keine",
                "priorité : aucune",
                "prioridad: ninguna",
                "priorità: nessuna",
            ],
            Self::Allowed => [
                "allowed",
                "permisă",
                "erlaubt",
                "autorisée",
                "permitida",
                "consentita",
            ],
            Self::Unclear => [
                "not clear",
                "neclară",
                "nicht klar",
                "pas claire",
                "no está clara",
                "non chiara",
            ],
        }
    }
}

pub(super) fn of(language: Language, words: [&'static str; 6]) -> &'static str {
    let [english, romanian, german, french, spanish, italian] = words;
    match language {
        Language::English => english,
        Language::Romanian => romanian,
        Language::German => german,
        Language::French => french,
        Language::Spanish => spanish,
        Language::Italian => italian,
    }
}

pub(super) const HEAD: [&str; 6] = [
    "Who did what (times in UTC)",
    "Cine ce a făcut (ore în UTC)",
    "Wer was getan hat (Zeiten in UTC)",
    "Qui a fait quoi (heures en UTC)",
    "Quién hizo qué (horas en UTC)",
    "Chi ha fatto cosa (orari in UTC)",
];

pub(super) const LEFT_OUT: [&str; 6] = [
    "Earlier steps that are not shown: {}",
    "Pași anteriori care nu sunt arătați: {}",
    "Frühere Schritte, die hier fehlen: {}",
    "Étapes précédentes non affichées : {}",
    "Pasos anteriores que no se muestran: {}",
    "Passi precedenti non mostrati: {}",
];

pub(super) const SOMEBODY: [&str; 6] = [
    "an agent that left",
    "un agent plecat",
    "einem Agenten, der nicht mehr da ist",
    "un agent qui est parti",
    "un agente que se fue",
    "un agente che non c'è più",
];
