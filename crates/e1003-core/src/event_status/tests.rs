use alloc::string::String;
use alloc::vec;

use super::*;

fn other(token: &str) -> Status {
    Status::Other(String::from(token))
}

#[test]
fn token_at_the_end_is_removed_and_gives_cancelled() {
    let t = parse("Basen [ODWOŁANA]");
    assert_eq!(t.text, "Basen");
    assert_eq!(t.statuses, vec![Status::Cancelled]);
    assert!(t.is_cancelled());
}

#[test]
fn token_in_the_middle_leaves_one_space() {
    let t = parse("Zajęcia [ODWOŁANE] z plastyki");
    assert_eq!(t.text, "Zajęcia z plastyki");
    assert!(t.is_cancelled());
}

#[test]
fn two_tokens_give_two_statuses_in_order() {
    let t = parse("[usunięte?] Lekcja testowa  [ODWOŁANY] ");
    assert_eq!(t.text, "Lekcja testowa");
    assert_eq!(t.statuses, vec![other("usunięte?"), Status::Cancelled]);
    assert_eq!(t.tags().collect::<alloc::vec::Vec<_>>(), vec!["usunięte?"]);
}

#[test]
fn cancelled_words_are_case_insensitive_with_polish_letters() {
    for title in [
        "Basen [odwołana]",
        "Basen [Odwołane]",
        "Basen [ODWOŁANY]",
        "Basen [odwołano]",
        "Basen [ odwołana ]",
    ] {
        let t = parse(title);
        assert_eq!(t.text, "Basen", "{title}");
        assert_eq!(t.statuses, vec![Status::Cancelled], "{title}");
    }
    assert_eq!(parse("Basen [ODWOLANA]").statuses, vec![other("ODWOLANA")]);
}

#[test]
fn title_without_a_token_stays_the_same() {
    let t = parse("Spacer testowy");
    assert_eq!(t.text, "Spacer testowy");
    assert_eq!(t.statuses, vec![]);
    assert!(!t.is_cancelled());
    assert_eq!(t.tags().count(), 0);
}

#[test]
fn colon_tag_is_not_a_status_token() {
    let t = parse("[Sala: 12] Próba chóru");
    assert_eq!(t.text, "[Sala: 12] Próba chóru");
    assert_eq!(t.statuses, vec![]);
    let t = parse("[Sala: 12] Próba chóru [ODWOŁANA]");
    assert_eq!(t.text, "[Sala: 12] Próba chóru");
    assert_eq!(t.statuses, vec![Status::Cancelled]);
}

#[test]
fn brackets_that_are_not_tokens_stay_in_the_title() {
    for title in ["Test []", "Test [ ]", "Test [otwarty", "Test ]x["] {
        let t = parse(title);
        assert_eq!(t.text, title);
        assert_eq!(t.statuses, vec![], "{title}");
    }
    let t = parse("[a [b] c");
    assert_eq!(t.text, "[a c");
    assert_eq!(t.statuses, vec![other("b")]);
}

#[test]
fn only_a_token_gives_an_empty_title() {
    let t = parse("[ODWOŁANA]");
    assert_eq!(t.text, "");
    assert!(t.is_cancelled());
    assert!(is_cancelled("x [odwołano]"));
    assert!(!is_cancelled("x [inne]"));
}
