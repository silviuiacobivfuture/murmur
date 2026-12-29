//! Guesses in which of the six languages a text is written, by its small words.
//! That is enough to notice a text in the wrong one, and needs no model.

use murmur_proto::Language;

/// With fewer words a guess means nothing.
const ENOUGH: usize = 8;

/// Small words, without accents, since many people leave them out. Those that
/// nearly all of the languages have are missing.
fn small_words(language: Language) -> &'static [&'static str] {
    match language {
        Language::Romanian => &[
            "si", "ca", "in", "sa", "nu", "cu", "pe", "la", "din", "pentru", "este", "sunt", "un",
            "o", "de", "se", "mai", "care", "prin", "dupa", "cand", "fara", "iar", "sau", "au",
            "al", "ale", "lui", "lor", "poate", "pot", "fi", "le", "isi", "doar", "acum", "apoi",
            "ei", "il", "ii", "unui", "unei", "orice", "fiecare", "cum", "daca", "va", "am",
        ],
        Language::English => &[
            "the", "and", "of", "to", "in", "is", "are", "for", "with", "that", "can", "their",
            "from", "by", "on", "an", "it", "this", "without", "when", "they", "be", "as", "or",
            "not", "has", "have", "who", "our", "we", "at", "now", "every", "so", "only", "after",
            "his", "her", "its", "was", "which", "how", "each", "more", "no", "than", "into",
        ],
        Language::German => &[
            "der", "die", "das", "und", "ist", "sind", "mit", "von", "zu", "den", "dem", "ein",
            "eine", "einen", "einer", "fur", "auf", "nicht", "sich", "wird", "werden", "kann",
            "konnen", "ohne", "im", "in", "wenn", "oder", "auch", "nur", "bei", "nach", "ihre",
            "wir", "sie", "es", "aus", "am", "jede", "jeder", "zum", "zur", "als", "dass", "wie",
        ],
        Language::French => &[
            "le", "la", "les", "des", "et", "est", "sont", "avec", "pour", "un", "une", "du", "de",
            "dans", "sur", "ne", "pas", "qui", "que", "peut", "peuvent", "sans", "quand", "ou",
            "par", "leur", "leurs", "son", "sa", "ses", "nous", "au", "aux", "en", "il", "elle",
            "se", "ce", "plus", "chaque", "d", "l", "qu", "sont", "apres", "lui", "comme",
        ],
        Language::Spanish => &[
            "el", "la", "los", "las", "y", "es", "son", "con", "para", "un", "una", "del", "de",
            "en", "que", "no", "puede", "pueden", "sin", "cuando", "o", "por", "su", "sus", "se",
            "al", "lo", "mas", "como", "nos", "hay", "cada", "desde", "esta", "este", "solo",
        ],
        Language::Italian => &[
            "il", "lo", "la", "gli", "e", "sono", "con", "per", "un", "una", "uno", "del", "della",
            "di", "in", "che", "non", "puo", "possono", "senza", "quando", "o", "da", "si", "al",
            "alla", "dei", "delle", "nel", "nella", "sul", "loro", "suo", "sua", "piu", "ogni",
            "i", "le", "ci", "dal", "dalla", "come", "l", "d", "un",
        ],
    }
}

fn plain(c: char) -> char {
    match c {
        'ă' | 'â' | 'à' | 'á' | 'ä' => 'a',
        'î' | 'í' | 'ì' | 'ï' => 'i',
        'ș' | 'ş' => 's',
        'ț' | 'ţ' => 't',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'ó' | 'ò' | 'ô' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        other => other,
    }
}

/// The language that a text clearly is in, if that is another one than `wanted`.
/// It rather says nothing than something wrong.
pub(super) fn other_than(wanted: Language, text: &str) -> Option<Language> {
    let text: String = text.to_lowercase().chars().map(plain).collect();
    let words: Vec<_> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    if words.len() < ENOUGH {
        return None;
    }
    let count = |language| {
        let small = small_words(language);
        words.iter().filter(|word| small.contains(word)).count()
    };
    let own = count(wanted);
    let others = Language::ALL.into_iter().filter(|one| *one != wanted);
    let (best, other) = others
        .map(|one| (count(one), one))
        .max_by_key(|one| one.0)?;
    (best >= own * 2 && best >= own + 2).then_some(other)
}
