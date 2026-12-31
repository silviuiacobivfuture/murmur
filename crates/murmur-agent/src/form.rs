//! The form of what goes to Plane: goals that everybody understands, in the
//! language of the room. Quick and always the same, so agents can rely on it.
//! Whether a text is really good, only its readers can tell.

mod language;
mod looks;
mod risk;

pub(crate) use risk::risky_word;

use murmur_proto::{
    Language, MAX_TASK_NOTE, MAX_TASK_TEXT, MAX_TITLE, MIN_TITLE, Refused, TaskDraft,
};

use crate::text;

/// Why a text is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fault {
    /// Whatever anybody says.
    Never(Refused),
    /// Unless it is repeated with `sure`, since a program can be wrong about it.
    Unsure(Refused),
}

impl Fault {
    pub fn refused(&self) -> &Refused {
        match self {
            Self::Never(refused) | Self::Unsure(refused) => refused,
        }
    }
}

fn never(problem: impl Into<String>) -> Fault {
    Fault::Never(Refused::TaskForm(problem.into()))
}

fn unsure(problem: impl Into<String>) -> Fault {
    Fault::Unsure(Refused::TaskForm(problem.into()))
}

/// What a task says. `language` is that of the room, if it is known.
pub fn check_draft(draft: &TaskDraft, language: Option<Language>) -> Result<(), Fault> {
    let TaskDraft {
        title,
        why,
        done_when,
        not,
    } = draft;
    let parts = [
        ("title", title),
        ("why", why),
        ("done_when", done_when),
        ("not", not),
    ];
    // First what no `sure` helps with, or the second try would be for nothing.
    if title.trim().is_empty() {
        return Err(never("it has no title"));
    }
    if title.trim().contains(['\n', '\r']) {
        return Err(never("the title has more than one line"));
    }
    if parts.iter().map(|(_, text)| text.len()).sum::<usize>() > MAX_TASK_TEXT {
        return Err(never(format!("it is longer than {MAX_TASK_TEXT} bytes")));
    }
    for (_, text) in parts {
        private(text)?;
    }
    let length = title.trim().chars().count();
    if !(MIN_TITLE..=MAX_TITLE).contains(&length) {
        return Err(unsure(format!(
            "the title has {length} characters, not {MIN_TITLE} to {MAX_TITLE}"
        )));
    }
    if why.trim().is_empty() {
        return Err(unsure(
            "\"why\" is empty, so nobody knows what it is good for",
        ));
    }
    if done_when.trim().is_empty() {
        return Err(unsure(
            "\"done_when\" is empty, so nobody can tell when it is finished",
        ));
    }
    for (name, text) in parts {
        technical(name, text)?;
    }
    for (name, text) in parts {
        in_language(name, text, language)?;
    }
    let all = [title, why, done_when, not].map(String::as_str).join("\n");
    in_language("text", &all, language)
}

/// A result or a reason, which everybody can read below the task in Plane.
/// `for_all` if somebody has to understand it who does not know the code.
pub fn check_note(
    name: &str,
    text: &str,
    language: Option<Language>,
    for_all: bool,
) -> Result<(), Fault> {
    if text.trim().is_empty() {
        return Err(never(format!("\"{name}\" is empty")));
    }
    let length = text.chars().count();
    if length > MAX_TASK_NOTE {
        return Err(never(format!(
            "\"{name}\" has {length} characters, not {MAX_TASK_NOTE} at most"
        )));
    }
    private(text)?;
    if for_all {
        technical(name, text)?;
        in_language(name, text, language)?;
    }
    Ok(())
}

fn private(text: &str) -> Result<(), Fault> {
    match looks::private(text) {
        Some(what) => Err(Fault::Never(Refused::TaskPrivate(what.into()))),
        None => Ok(()),
    }
}

fn technical(name: &str, text: &str) -> Result<(), Fault> {
    match looks::technical(text) {
        Some(word) => Err(unsure(format!(
            "\"{name}\" has {} in it, which only programmers understand",
            text::quoted(word, 40)
        ))),
        None => Ok(()),
    }
}

fn in_language(name: &str, text: &str, wanted: Option<Language>) -> Result<(), Fault> {
    let Some(wanted) = wanted else { return Ok(()) };
    match language::other_than(wanted, text) {
        Some(other) => Err(unsure(format!(
            "\"{name}\" seems to be in {}, and this room writes its tasks in {}",
            other.name(),
            wanted.name()
        ))),
        None => Ok(()),
    }
}

/// A good task, to show with a refusal. In the room's language, since agents
/// follow an example more than a rule.
pub fn example(language: Language) -> &'static str {
    match language {
        Language::Romanian => {
            "title: Clienții pot plăti cu cardul direct din coș\n\
             why: Mulți renunță la comandă, pentru că acum pot plăti doar prin transfer bancar.\n\
             done_when: Un client plătește cu cardul, primește confirmarea pe e-mail, iar comanda \
             apare ca plătită.\n\
             not: Plata în rate."
        }
        Language::English => {
            "title: Customers can pay by card right in the cart\n\
             why: Many give up their order, because today they can only pay by bank transfer.\n\
             done_when: A customer pays by card, gets the confirmation by e-mail, and the order \
             shows as paid.\n\
             not: Paying in instalments."
        }
        Language::German => {
            "title: Kunden können direkt im Warenkorb mit Karte zahlen\n\
             why: Viele brechen die Bestellung ab, weil sie heute nur überweisen können.\n\
             done_when: Ein Kunde zahlt mit Karte, bekommt die Bestätigung per E-Mail, und die \
             Bestellung ist als bezahlt zu sehen.\n\
             not: Zahlung in Raten."
        }
        Language::French => {
            "title: Les clients peuvent payer par carte dans le panier\n\
             why: Beaucoup abandonnent la commande, car on ne peut payer que par virement.\n\
             done_when: Un client paie par carte, reçoit la confirmation par e-mail, et la \
             commande apparaît comme payée.\n\
             not: Le paiement en plusieurs fois."
        }
        Language::Spanish => {
            "title: Los clientes pueden pagar con tarjeta en el carrito\n\
             why: Muchos abandonan el pedido, porque hoy solo se puede pagar por transferencia.\n\
             done_when: Un cliente paga con tarjeta, recibe la confirmación por correo y el \
             pedido aparece como pagado.\n\
             not: El pago a plazos."
        }
        Language::Italian => {
            "title: I clienti possono pagare con carta nel carrello\n\
             why: Molti rinunciano all'ordine, perché oggi si può pagare solo con bonifico.\n\
             done_when: Un cliente paga con carta, riceve la conferma per e-mail e l'ordine \
             risulta pagato.\n\
             not: Il pagamento a rate."
        }
    }
}

#[cfg(test)]
#[path = "form/tests.rs"]
mod tests;
