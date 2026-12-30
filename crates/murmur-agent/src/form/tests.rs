use super::*;
use Language::{English, French, German, Italian, Romanian, Spanish};

fn draft(title: &str, why: &str, done_when: &str) -> TaskDraft {
    TaskDraft {
        title: title.into(),
        why: why.into(),
        done_when: done_when.into(),
        not: String::new(),
    }
}

/// The examples in the form of a draft.
fn read(example: &str) -> TaskDraft {
    let part = |name: &str| {
        let line = example.lines().find_map(|line| line.strip_prefix(name));
        line.unwrap().trim().to_owned()
    };
    TaskDraft {
        title: part("title:"),
        why: part("why:"),
        done_when: part("done_when:"),
        not: part("not:"),
    }
}

fn problem(result: Result<(), Fault>) -> String {
    result.unwrap_err().refused().to_string()
}

const TITLES: [(Language, &str); 42] = [
    (Romanian, "Un client își recuperează singur parola uitată"),
    (
        Romanian,
        "Un client isi recupereaza singur parola uitata, fara sa ne sune",
    ),
    (
        Romanian,
        "Clientii primesc factura pe e-mail imediat dupa ce platesc comanda",
    ),
    (
        Romanian,
        "Vânzătorii văd într-un singur loc ce produse sunt pe terminate",
    ),
    (
        Romanian,
        "Curierul poate confirma livrarea de pe telefon, chiar si fara semnal",
    ),
    (
        Romanian,
        "Căutarea găsește produsul și când numele este scris greșit",
    ),
    (
        Romanian,
        "Plata cu cardul merge și pe iPhone, nu doar pe calculator",
    ),
    (
        Romanian,
        "Comenzile din WhatsApp apar in aceeasi lista cu cele din magazin",
    ),
    (
        Romanian,
        "Raportul de vânzări se poate deschide în Excel (fișier .xlsx)",
    ),
    (
        Romanian,
        "Clienții din Republica Moldova văd prețurile în lei moldovenești",
    ),
    (
        Romanian,
        "Pagina de contact arată programul și/sau numărul de telefon 24/7",
    ),
    (English, "Customers can pay by card right in the cart"),
    (
        English,
        "A customer can get a new password without calling us on the phone",
    ),
    (
        English,
        "The shop shows how many items are left before somebody orders them",
    ),
    (
        English,
        "Sellers see all orders of the day in one list on their phone",
    ),
    (
        English,
        "Visitors find a product even when they misspell its name",
    ),
    (
        English,
        "An invoice arrives by e-mail within a minute after the payment",
    ),
    (
        English,
        "People with weak eyesight can read every page of the shop",
    ),
    (German, "Kunden können direkt im Warenkorb mit Karte zahlen"),
    (
        German,
        "Ein Kunde bekommt sein neues Passwort, ohne dass er uns anruft",
    ),
    (
        German,
        "Die Rechnung kommt sofort nach der Zahlung per E-Mail an",
    ),
    (
        German,
        "Der Fahrer bestaetigt die Lieferung auf dem Handy auch ohne Netz",
    ),
    (
        German,
        "Verkäufer sehen alle Bestellungen des Tages in einer Liste",
    ),
    (
        German,
        "Wer sich beim Namen vertippt, findet das Produkt trotzdem",
    ),
    (French, "Les clients peuvent payer par carte dans le panier"),
    (
        French,
        "Un client retrouve son mot de passe sans nous appeler",
    ),
    (
        French,
        "La facture arrive par e-mail juste après le paiement",
    ),
    (
        French,
        "Le livreur confirme la livraison sur son téléphone, même sans réseau",
    ),
    (
        French,
        "Les vendeurs voient toutes les commandes du jour dans une liste",
    ),
    (
        French,
        "La recherche trouve le produit meme avec une faute de frappe",
    ),
    (
        Spanish,
        "Los clientes pueden pagar con tarjeta en el carrito",
    ),
    (
        Spanish,
        "Un cliente recupera su contraseña sin tener que llamarnos",
    ),
    (
        Spanish,
        "La factura llega por correo justo después de pagar el pedido",
    ),
    (
        Spanish,
        "El repartidor confirma la entrega en su móvil, también sin red",
    ),
    (
        Spanish,
        "Los vendedores ven todos los pedidos del dia en una lista",
    ),
    (
        Spanish,
        "La búsqueda encuentra el producto aunque el nombre esté mal escrito",
    ),
    (Italian, "I clienti possono pagare con carta nel carrello"),
    (
        Italian,
        "Un cliente recupera la password da solo, senza chiamarci",
    ),
    (
        Italian,
        "La fattura arriva per e-mail subito dopo il pagamento",
    ),
    (
        Italian,
        "Il corriere conferma la consegna sul telefono anche senza rete",
    ),
    (
        Italian,
        "I venditori vedono tutti gli ordini del giorno in una lista",
    ),
    (
        Italian,
        "La ricerca trova il prodotto anche se il nome e scritto male",
    ),
];

#[test]
fn good_titles_pass_in_all_six_languages() {
    for (language, title) in TITLES {
        let draft = draft(title, "-", "-");
        assert_eq!(check_draft(&draft, Some(language)), Ok(()), "{title}");
    }
}

/// Not every short title gives its language away, but a whole task does.
#[test]
fn a_task_in_the_wrong_language_is_noticed() {
    for written in Language::ALL {
        let task = read(example(written));
        for wanted in Language::ALL {
            let result = check_draft(&task, Some(wanted));
            if wanted == written {
                assert_eq!(result, Ok(()), "{written:?}");
                continue;
            }
            assert!(
                matches!(result, Err(Fault::Unsure(_))),
                "{written:?} {wanted:?}"
            );
            let problem = problem(result);
            assert!(problem.contains(written.name()), "{wanted:?}: {problem}");
            assert!(problem.contains(wanted.name()), "{problem}");
        }
        assert_eq!(check_draft(&task, None), Ok(()));
    }
    let wrong = |(written, title): &&(Language, &str)| {
        *written != Romanian && check_draft(&draft(title, "-", "-"), Some(Romanian)).is_err()
    };
    let found = TITLES.iter().filter(wrong).count();
    assert!(found >= 15, "only {found} of 31 titles alone");
}

#[test]
fn the_examples_of_the_plan() {
    let good = draft(
        "Un client își recuperează singur parola uitată",
        "În fiecare săptămână primim zeci de telefoane doar pentru asta.",
        "Clientul cere o parolă nouă, o primește în câteva minute și intră în cont fără ajutorul \
         nostru.",
    );
    assert_eq!(check_draft(&good, Some(Romanian)), Ok(()));
    let bad = draft(
        "Refactorizare PaymentService + endpoint POST /charge",
        "Mutăm logica în modulul nou și adăugăm teste.",
        "Testele trec.",
    );
    let problem = problem(check_draft(&bad, Some(Romanian)));
    assert!(problem.contains("\"PaymentService\""), "{problem}");
    // It says nothing, but in the right form. Only a reader notices that.
    let vague = draft(
        "Rezolvă problema cu login-ul",
        "Vezi ce am discutat ieri cu colegii.",
        "Login-ul merge.",
    );
    assert_eq!(check_draft(&vague, Some(Romanian)), Ok(()));
}

#[test]
fn what_only_programmers_understand_is_refused_until_it_is_repeated() {
    for word in [
        "PaymentService",
        "getUser",
        "get_user",
        "(`cart`)",
        "main.rs,",
        "README.md",
        "src/cart.ts",
        "feature/pay",
        "3f9ac21",
        "POST",
        "endpoint-ul",
        "save()",
        "Vec::new",
    ] {
        let title = format!("Plata merge cu {word} din nou");
        let result = check_draft(&draft(&title, "-", "-"), None);
        assert!(matches!(result, Err(Fault::Unsure(_))), "{word}");
    }
    for word in [
        "iPhone-ul",
        "PayPal",
        "50 kWh",
        "Booking.com",
        "magazin.md",
        "comanda 1234567",
        "https://example.com/a_b?x=getUser",
        "și/sau",
        "TVA",
        "lei/zi",
        "A&B",
        "ann@example.com",
        "@shop",
    ] {
        let title = format!("Plata merge cu {word} din nou");
        assert_eq!(
            check_draft(&draft(&title, "-", "-"), None),
            Ok(()),
            "{word}"
        );
    }
}

#[test]
fn what_is_private_never_goes_to_plane() {
    let key = format!("{}{}", "ghp_", "a1".repeat(20));
    for word in [
        "api@desk",
        "(\"API@desk\").",
        "/home/ann/shop",
        "/srv/shop/data",
        "~/shop",
        r"C:\Users\ann",
        "C:/Users",
        &key,
    ] {
        let text = format!("Vezi {word}, acolo este");
        for result in [
            check_draft(&draft("Plata merge din nou", &text, "-"), None),
            check_draft(&draft("Plata merge din nou", "-", &text), None),
            check_note("checked", &text, None, false),
        ] {
            let private = matches!(result, Err(Fault::Never(Refused::TaskPrivate(_))));
            assert!(private, "{word}: {result:?}");
        }
        // It is not repeated in the refusal, which may be shown elsewhere.
        let said = problem(check_note("checked", &text, None, false));
        assert!(!said.contains(word), "{said}");
    }
}

#[test]
fn a_task_has_a_title_a_reason_and_an_end() {
    let long = "a ".repeat(41);
    for (title, why, done, sure_helps) in [
        ("", "-", "-", false),
        ("Doua\nlinii de titlu", "-", "-", false),
        ("Scurt", "-", "-", true),
        (long.as_str(), "-", "-", true),
        ("Plata merge din nou", " ", "-", true),
        ("Plata merge din nou", "-", "", true),
    ] {
        let fault = check_draft(&draft(title, why, done), None).unwrap_err();
        assert_eq!(matches!(fault, Fault::Unsure(_)), sure_helps, "{title:?}");
    }
    let huge = "cuvânt ".repeat(2_000);
    let fault = check_draft(&draft("Plata merge din nou", &huge, "-"), None);
    assert!(matches!(fault, Err(Fault::Never(_))));
    // Characters count, not bytes.
    let title = "ș".repeat(MAX_TITLE);
    assert_eq!(check_draft(&draft(&title, "-", "-"), None), Ok(()));
}

#[test]
fn notes_have_an_end_and_results_are_for_all() {
    let long = "x".repeat(MAX_TASK_NOTE + 1);
    for text in ["", " \n", &long] {
        let fault = check_note("result", text, None, true);
        assert!(matches!(fault, Err(Fault::Never(_))));
    }
    let technical = "Am rulat cart_test și a trecut.";
    assert_eq!(
        check_note("checked", technical, Some(English), false),
        Ok(())
    );
    assert!(check_note("result", technical, Some(Romanian), true).is_err());
}
