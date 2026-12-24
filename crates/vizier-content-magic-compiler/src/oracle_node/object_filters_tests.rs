//! Atoms of the shared predicate that the object filter work added, through
//! the printed words that reach them.

use super::CompilePath;
use super::tests::{audit, probe_source};

/// The program text of a card that lowers, links and validates.
fn lowered(type_line: &str, text: &str) -> String {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = grammar.compile_with_path(&probe_source(type_line, text), &rules);
    let card = result.unwrap_or_else(|error| panic!("{text}: {error:?}"));
    assert_eq!(path, CompilePath::Node, "{text}");
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card.clone()], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    format!("{card:?}")
}

fn refused(type_line: &str, text: &str) {
    let audits = audit(type_line, text);
    assert!(
        audits.iter().any(|ability| !ability.admitted()),
        "{text}: {audits:?}"
    );
}

#[test]
fn a_counter_reads_what_the_spell_targets() {
    for (text, atom) in [
        (
            "Counter target spell that targets a creature.",
            "TargetsPermanent(CardTypes(",
        ),
        (
            "Counter target spell that targets a permanent you control.",
            "TargetsPermanent(ControlledBy(",
        ),
        (
            "Counter target spell that targets a player.",
            "TargetsPlayer(Any)",
        ),
        (
            "Counter target spell that targets you or a permanent you control.",
            "TargetsPlayer(Player(",
        ),
    ] {
        let program = lowered("Instant", text);
        assert!(program.contains(atom), "{text}: {program}");
    }
}

#[test]
fn a_cast_trigger_reads_where_the_spell_was_cast_from() {
    for (text, zone) in [
        (
            "Whenever you cast a spell from your graveyard, you gain 1 life.",
            "zone: Graveyard",
        ),
        (
            "Whenever you cast a spell from exile, you gain 1 life.",
            "zone: Exile",
        ),
    ] {
        let program = lowered("Enchantment", text);
        assert!(
            program.contains("CastFrom") && program.contains(zone),
            "{text}: {program}"
        );
    }
}

#[test]
fn a_spell_keeps_its_kicker_payment() {
    let observer = lowered(
        "Enchantment",
        "Whenever you cast a spell, if that spell was kicked, you gain 1 life.",
    );
    assert!(observer.contains("State(Kicked)"), "{observer}");
    let counter = lowered("Instant", "Counter target spell if it was kicked.");
    assert!(counter.contains("State(Kicked)"), "{counter}");
}

#[test]
fn a_cast_spell_shows_its_adventure() {
    let observer = lowered(
        "Enchantment",
        "Whenever you cast a creature spell that has an Adventure, you gain 1 life.",
    );
    assert!(observer.contains("State(HasAdventure)"), "{observer}");
}

#[test]
fn cycling_is_a_keyword_of_the_card() {
    let program = lowered(
        "Creature — Horror",
        "This creature gets +1/+0 for each card with cycling in your graveyard.",
    );
    assert!(program.contains("KeywordFamily(Cycling)"), "{program}");
}

#[test]
fn a_cost_adjustment_reads_the_announced_targets() {
    let program = lowered(
        "Creature — Wizard",
        "Spells your opponents cast that target this creature cost {1} more to cast.",
    );
    assert!(
        program.contains("TargetsPermanent(SameObject("),
        "{program}"
    );
}

#[test]
fn another_reads_the_identity_of_the_source() {
    for text in [
        "{2}, Sacrifice an artifact or another creature: Put a +1/+1 counter on this creature.",
        "{T}, Sacrifice an Equipment attached to this creature: You gain 1 life.",
        "When this creature enters, put a +1/+1 counter on target creature. If that creature is \
         another Hero, put two +1/+1 counters on it instead.",
    ] {
        let program = lowered("Creature — Hero", text);
        assert!(program.contains("SameObject("), "{text}: {program}");
    }
}

#[test]
fn a_chosen_value_that_the_face_does_not_hold_is_refused_by_name() {
    refused(
        "Enchantment",
        "As this enchantment enters, choose a color.\nSpells with the chosen name can't be cast.",
    );
}

#[test]
fn a_damage_record_names_its_source_or_recipient() {
    let program = lowered(
        "Sorcery",
        "Destroy all creatures that dealt damage to you this turn.",
    );
    assert!(program.contains("DamagedPlayerThisTurn("), "{program}");
    let program = lowered(
        "Creature — Shaman",
        "If a creature dealt damage by this creature this turn would die, exile it instead.",
    );
    assert!(program.contains("DamagedThisTurnBy("), "{program}");
    // The history does not say that damage was combat damage.
    refused(
        "Sorcery",
        "Destroy all creatures that dealt combat damage to you this turn.",
    );
}

#[test]
fn a_graveyard_selection_reads_how_each_card_arrived() {
    let program = lowered(
        "Creature — Human Artificer",
        "When this creature enters, choose target player. You create a tapped Powerstone token \
         for each nonland card in that player's graveyard that was put there from the \
         battlefield this turn.",
    );
    assert!(
        program.contains("PutIntoGraveyardFromBattlefieldThisTurn"),
        "{program}"
    );
}

#[test]
fn a_graveyard_selection_reads_the_facts_of_a_card() {
    let program = lowered(
        "Sorcery",
        "You gain 1 life for each black creature card in your graveyard.",
    );
    assert!(program.contains("Colors("), "{program}");
    // A card in a graveyard is neither tapped nor attacking.
    refused(
        "Sorcery",
        "You gain 1 life for each tapped creature card in your graveyard.",
    );
}

#[test]
fn a_graveyard_count_reads_the_adventure_of_a_card() {
    let program = lowered(
        "Instant",
        "Node Probe deals X damage to target creature, where X is 2 plus the number of cards \
         in your graveyard that are instant cards, sorcery cards, and/or have an Adventure.",
    );
    assert!(program.contains("State(HasAdventure)"), "{program}");
}
