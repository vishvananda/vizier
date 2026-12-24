//! "Cards exiled this way" and "put into a graveyard this way": the objects of
//! an earlier instruction that reached the named zone (rules 400.7, 608.2c and
//! 608.2h).

use super::tests::probe_source;
use crate::oracle_node::CompilePath;

fn assert_node(type_line: &str, text: &str) {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&probe_source(type_line, text), &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{text}: {:?}",
        super::tests::audit(type_line, text)
    );
    let card = card.unwrap_or_else(|error| panic!("{text}: {error:?}"));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    crate::build_catalog(vec![card], &linked)
        .unwrap_or_else(|error| panic!("catalog {text}: {error:?}"));
}

#[test]
fn a_later_instruction_reads_what_reached_the_named_zone() {
    for (type_line, text) in [
        (
            "Creature — Goblin Scout Ally",
            "Whenever this creature or another Ally you control enters, you may destroy target \
             artifact. If that artifact is put into a graveyard this way, this creature deals \
             damage to that artifact's controller equal to the number of Allies you control.",
        ),
        (
            "Sorcery",
            "Exile any number of creature cards from your graveyard. You gain 1 life for each \
             card exiled this way.",
        ),
        (
            "Sorcery",
            "Return up to three target land cards from your graveyard to the battlefield \
             tapped. Create that many 4/2 green Plant Warrior creature tokens with reach.",
        ),
    ] {
        assert_node(type_line, text);
    }
}

/// The rest of a look has no record of the cards that it put into a graveyard.
#[test]
fn a_move_with_no_record_stays_refused() {
    let text = "Look at the top four cards of your library. Put one of them into your hand and \
                the rest into your graveyard. You gain life equal to the greatest power among \
                creature cards put into your graveyard this way.";
    let audits = super::tests::audit("Sorcery", text);
    assert!(
        format!("{audits:?}").contains("action on move arrivals that no receipt holds"),
        "{audits:?}"
    );
}

/// A number about an exiled object is read as the object last existed.
#[test]
fn a_number_of_a_moved_object_is_read_before_the_move() {
    for (type_line, text) in [
        (
            "Creature",
            "When this creature enters, exile up to one other target creature. That creature's \
             controller gains life equal to its power.",
        ),
        (
            "Creature",
            "When this creature enters, exile target creature card from a graveyard. You gain \
             life equal to that card's toughness.",
        ),
    ] {
        assert_node(type_line, text);
    }
}

/// A card that returns to the battlefield is a new permanent, and "its" power
/// names that one.
#[test]
fn a_power_after_a_return_to_the_battlefield_stays_refused() {
    let text = "Return up to one target creature card from your graveyard to the battlefield. \
                You lose life equal to its power.";
    let audits = super::tests::audit("Sorcery", text);
    assert!(
        !audits.iter().all(super::AbilityAudit::admitted),
        "{audits:?}"
    );
}

/// An exile of the resolving spell that no later instruction can observe
/// happens as the resolution ends (rule 608.2n). A return to a hand can be
/// observed, so it stays refused before the end.
#[test]
fn a_spell_can_exile_itself_before_its_last_instruction() {
    for text in [
        "Return all cards from your graveyard to your hand. Exile Node Probe. You have no maximum hand size for the rest of the game.",
        "Exile Node Probe. Each player discards their hand, then returns up to three cards from their graveyard to their hand.",
    ] {
        assert_node("Sorcery", text);
    }
    let text = "Node Probe deals 2 damage to any target. Return Node Probe to its owner's hand, then discard a card at random.";
    let audits = super::tests::audit("Instant", text);
    assert!(
        format!("{audits:?}").contains("move of a resolving spell before the end"),
        "{audits:?}"
    );
}

/// A target that can be a permanent and the creatures of its controller take
/// damage at once, and the set leaves the target out. Two single recipients
/// that can be one player stay refused.
#[test]
fn a_target_and_the_creatures_of_its_controller_are_damaged_once() {
    assert_node(
        "Sorcery",
        "Node Probe deals 4 damage to target player or planeswalker and each creature that \
         player or that planeswalker's controller controls.",
    );
    let text = "Node Probe deals 4 damage to you and any target.";
    let audits = super::tests::audit("Sorcery", text);
    assert!(
        format!("{audits:?}").contains("one effect on a union of recipients"),
        "{audits:?}"
    );
}
