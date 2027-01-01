//! Decisions in the body of a delayed triggered ability (rule 603.7) and the
//! near misses that stay refused.
use super::CompilePath;
use super::tests::probe_source;

/// The refusals of the node compiler for a card with this text.
fn audit(type_line: &str, text: &str) -> Result<(), String> {
    let source = probe_source(type_line, text);
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{text}");
    card.map(drop)
        .map_err(|_| format!("{:?}", compiler.audit_nodes(&source)))
}

#[test]
fn a_delayed_body_asks_the_choices_of_a_triggered_ability() {
    for (type_line, text) in [
        (
            "Sorcery",
            "Draw three cards. Discard three cards at the beginning of the next end step.",
        ),
        (
            "Sorcery",
            "Mill seven cards. At the beginning of the next end step, exile seven cards from your graveyard.",
        ),
        (
            "Planeswalker",
            "+1: Draw a card. At the beginning of the next end step, untap up to two lands.",
        ),
    ] {
        audit(type_line, text).expect(text);
    }
}

#[test]
fn a_delayed_body_keeps_its_gap_where_no_rebuild_reaches() {
    for text in [
        "When this creature enters, exile up to one other target creature. At the beginning of the next end step, you may pay {3}{B}. If you don't, return that card to the battlefield under its owner's control.",
    ] {
        audit("Creature", text).expect(text);
    }
    for text in [
        "When this creature enters, exile up to one other target creature. At the beginning of the next end step, you may sacrifice a creature. If you don't, return that card to the battlefield under its owner's control.",
        "When this creature enters, exile up to one other target creature. At the beginning of the next end step, you may discard a card. If you don't, return that card to the battlefield under its owner's control.",
        "Whenever you attack, up to one target attacking creature can't be blocked this turn. At the beginning of the next end step, return that creature to its owner's hand. If you do, a creature of your choice an opponent controls perpetually gets -1/-0.",
    ] {
        let error = audit("Creature", text).expect_err(text);
        assert!(
            error.contains("delayed trigger body with a decision or payment"),
            "{text}: {error}"
        );
    }
}

/// "You may copy it" once each turn asks first, and the copy then asks for
/// its new targets (rules 603.2h and 707.10c). A copy that the resolution
/// aims itself is another action.
#[test]
fn an_optional_copy_once_each_turn_asks_before_it_copies() {
    for (type_line, text) in [
        (
            "Creature",
            "Whenever you cast a nonlegendary creature spell with flying, you may copy it, except the copy is a 1/1 Spirit in addition to its other types. Do this only once each turn.",
        ),
        (
            "Enchantment",
            "Whenever you cast a noncreature spell, you may copy it. You may choose new targets for the copy. Do this only once each turn.",
        ),
    ] {
        audit(type_line, text).expect(text);
    }
    let text = "Whenever a player casts a spell that targets only a single creature other than this creature, you may copy that spell. The copy targets this creature.";
    let error = audit("Creature", text).expect_err(text);
    assert!(error.contains("nested decision"), "{error}");
}
