//! Why murmur itself takes a task from an agent. This is a comment in Plane, so it is in
//! the language of the room's tasks.

use murmur_core::Label;
use murmur_proto::Language;

pub(super) fn after(keys: &str, language: Language) -> String {
    match language {
        Language::English => format!("This comes after {keys}."),
        Language::Romanian => format!("Aceasta vine după {keys}."),
        Language::German => format!("Das kommt nach {keys}."),
        Language::French => format!("Ceci vient après {keys}."),
        Language::Spanish => format!("Esto viene después de {keys}."),
        Language::Italian => format!("Questo viene dopo {keys}."),
    }
}

pub(super) fn left(agent: &Label, language: Language) -> String {
    match language {
        Language::English => format!("{agent} is not a worker for this project any more"),
        Language::Romanian => format!("{agent} nu mai lucrează la acest proiect"),
        Language::German => format!("{agent} arbeitet nicht mehr an diesem Projekt"),
        Language::French => format!("{agent} ne travaille plus sur ce projet"),
        Language::Spanish => format!("{agent} ya no trabaja en este proyecto"),
        Language::Italian => format!("{agent} non lavora più a questo progetto"),
    }
}

pub(super) fn was_away(agent: &Label, language: Language) -> String {
    match language {
        Language::English => format!("{agent} was away for too long"),
        Language::Romanian => format!("{agent} a lipsit prea mult timp"),
        Language::German => format!("{agent} war zu lange nicht da"),
        Language::French => format!("{agent} n'a pas été là pendant trop longtemps"),
        Language::Spanish => format!("{agent} no ha estado durante demasiado tiempo"),
        Language::Italian => format!("{agent} non c'è stato per troppo tempo"),
    }
}

pub(super) fn refused(agent: &Label, language: Language) -> String {
    match language {
        Language::English => format!("the message with it to {agent} was refused"),
        Language::Romanian => format!("mesajul cu sarcina pentru {agent} a fost refuzat"),
        Language::German => format!("die Nachricht damit an {agent} wurde abgelehnt"),
        Language::French => format!("le message pour {agent} avec cette tâche a été refusé"),
        Language::Spanish => format!("el mensaje para {agent} con esta tarea fue rechazado"),
        Language::Italian => {
            format!("il messaggio per {agent} con questa attività è stato rifiutato")
        }
    }
}
