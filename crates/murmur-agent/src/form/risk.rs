//! Words that make it hard to believe that nothing can go wrong. An agent is asked once
//! more then, and no word decides anything.

use murmur_proto::Language;

/// How such words begin, by language. A sign `=` at the end means the whole word.
const WORDS: [(Language, &[&str]); 6] = [
    (
        Language::English,
        &[
            "pay=",
            "pays=",
            "paid=",
            "payment",
            "invoice",
            "refund",
            "delete",
            "erase",
            "password",
            "login",
            "log in=",
            "money=",
            "personal data",
            "permission",
        ],
    ),
    (
        Language::Romanian,
        &[
            "plată=",
            "plata=",
            "plăț",
            "plăt",
            "platesc",
            "factur",
            "ramburs",
            "bani=",
            "banii=",
            "șterg",
            "sterg",
            "parol",
            "autentific",
            "date personale",
            "datele personale",
            "permisiun",
        ],
    ),
    (
        Language::German,
        &[
            "zahlung",
            "bezahl",
            "rechnung",
            "erstatt",
            "geld=",
            "lösch",
            "passwort",
            "passwört",
            "kennwort",
            "anmeld",
            "personenbezogen",
            "berechtigung",
        ],
    ),
    (
        Language::French,
        &[
            "paie",
            "payer=",
            "payé",
            "facture",
            "rembours",
            "supprim",
            "efface",
            "argent=",
            "mot de passe",
            "mots de passe",
            "connexion=",
            "données personnelles",
            "autorisation",
        ],
    ),
    (
        Language::Spanish,
        &[
            "pago=",
            "pagos=",
            "pagar",
            "factura",
            "reembols",
            "dinero=",
            "borr",
            "elimin",
            "contraseñ",
            "datos personales",
            "permiso",
        ],
    ),
    (
        Language::Italian,
        &[
            "pagament",
            "pagar",
            "fattur",
            "rimbors",
            "soldi=",
            "denaro=",
            "elimin",
            "cancellare=",
            "parola d'ordine",
            "password",
            "dati personali",
            "autorizzazion",
        ],
    ),
];

/// The first one in a text, whatever its language is.
pub fn risky_word(text: &str) -> Option<String> {
    let text = text.to_lowercase();
    let words = text.split(|c: char| !(c.is_alphanumeric() || c == '\''));
    let words: Vec<_> = words.filter(|word| !word.is_empty()).collect();
    let all = WORDS.iter().flat_map(|(_, words)| words.iter());
    let mut found = all.filter(|wanted| {
        let (wanted, is_whole) = match wanted.strip_suffix('=') {
            Some(word) => (word, true),
            None => (**wanted, false),
        };
        let parts: Vec<_> = wanted.split(' ').collect();
        words.windows(parts.len()).any(|here| {
            let last = parts.len() - 1;
            here.iter()
                .zip(&parts)
                .enumerate()
                .all(|(place, (word, part))| {
                    word == part || (!is_whole && place == last && word.starts_with(part))
                })
        })
    });
    found
        .next()
        .map(|word| word.trim_end_matches('=').to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_can_do_harm_is_doubted_and_the_rest_is_not() {
        for text in [
            "Customers can pay by card",
            "Clienții pot plăti cu cardul",
            "Clientul își poate șterge contul",
            "Mitarbeiter ändern ihr Passwort",
            "Le client change son mot de passe",
            "Vedere i dati personali di un cliente",
        ] {
            assert!(risky_word(text).is_some(), "{text}");
        }
        for text in [
            "Visitors see the opening hours",
            "Platforma arată programul magazinului",
            "The payload of the truck is on the page",
            "Zahlen sind gut lesbar",
        ] {
            assert_eq!(risky_word(text), None, "{text}");
        }
    }
}
