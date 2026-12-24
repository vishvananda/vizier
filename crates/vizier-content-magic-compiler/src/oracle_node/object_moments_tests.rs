//! When a test on an object is made (rules 603.4, 604.1, 608.2c and 608.2h).
use crate::gather::Gather as _;
use vizier_content_magic::PermanentSetQuantifier;

use super::tests::audit;
use super::{CompilePath, NodeAbility};

fn refusals(type_line: &str, text: &str) -> Vec<String> {
    audit(type_line, text)
        .iter()
        .flat_map(|row| row.refusals.iter().map(|refusal| format!("{refusal:?}")))
        .gather()
}

/// Whether the one spell ability of the text reads an object after an effect.
fn reads_after_effect(text: &str) -> bool {
    let audits = audit("Instant", text);
    let [row] = audits.as_slice() else {
        panic!("{text}: {audits:?}")
    };
    let Some(NodeAbility::Spell(spell)) = &row.lowered else {
        panic!("{text}: {row:?}")
    };
    vizier_rules::choice_prefix::tests_after_effect(&spell.program)
}

#[test]
fn a_fact_that_an_earlier_effect_changes_is_read_at_its_instruction() {
    for text in [
        "Target creature gets +2/+2 until end of turn. Then if that creature has power 4 or greater, it gains first strike until end of turn.",
        "Put a +1/+1 counter on target creature. Then if that creature has toughness 6 or greater, draw a card.",
        "Node Probe deals 3 damage to target creature. If that creature has infect, Node Probe deals 3 damage to that creature's controller.",
    ] {
        assert!(reads_after_effect(text), "{text}");
    }
}

#[test]
fn a_fact_that_no_effect_changes_is_read_as_the_body_starts() {
    for text in [
        "Destroy target artifact. If its mana value was 1 or less, draw a card.",
        "Destroy target creature. If it wasn't attacking, its controller draws a card.",
    ] {
        assert!(!reads_after_effect(text), "{text}");
    }
}

#[test]
fn an_object_that_an_earlier_instruction_moved_is_read_by_its_information() {
    for text in [
        "Draw a card. Return target creature to its owner's hand. If it was tapped, draw a card.",
        "Put a +1/+1 counter on target creature. Destroy that creature. If it had power 4 or greater, draw a card.",
    ] {
        assert!(reads_after_effect(text), "{text}");
    }
}

/// Rule 603.10a: the departed snapshot records an attack and no block.
#[test]
fn a_departed_object_answers_no_fact_that_its_snapshot_lacks() {
    let text = "Return target nonland permanent to its owner's hand. If it was attacking, create a \
                1/1 colorless Drone artifact creature token with flying and \"This token can block \
                only creatures with flying.\"";
    let refused = refusals("Instant", text);
    assert!(refused.is_empty(), "{text}: {refused:?}");
    let text = "Whenever a blocked creature you control dies, draw a card.";
    assert!(
        refusals("Enchantment", text)
            .iter()
            .any(|refusal| refusal.contains("last known block")),
        "{text}"
    );
}

#[test]
fn a_mana_ability_has_no_instruction_to_read_at() {
    // A depletion land has its own reading before the cost. Every other test
    // at a later instruction has no program that a mana ability can hold.
    let text =
        "{T}: Add {G}. Return this creature to its owner's hand unless you control a Forest.";
    let found = refusals("Creature", text);
    assert!(
        found
            .iter()
            .any(|refusal| refusal.contains("Engine(\"mana ability body\")")),
        "{found:?}"
    );
}

/// The guard programs of the compiled creature, after catalog validation.
fn guards(text: &str) -> Result<Vec<String>, String> {
    let source = super::tests::probe_source("Creature", text);
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    if path != CompilePath::Node {
        return Err(format!("{path:?}: {result:?}"));
    }
    let card = result.map_err(|error| format!("{error:?}"))?;
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    Ok(catalog
        .abilities
        .iter()
        .flat_map(|ability| &ability.static_contributions)
        .filter_map(|contribution| {
            let PermanentSetQuantifier::Program(id) = contribution.condition.as_ref()?.quantifier
            else {
                return None;
            };
            let program = catalog.program(id)?;
            assert!(vizier_content_magic::guards_static_ability(program));
            Some(format!("{:?}", program.operations))
        })
        .gather())
}

#[test]
fn a_static_condition_reads_the_combat_and_the_attachments_live() {
    for (text, read) in [
        (
            "This creature can't be blocked as long as defending player controls an artifact.",
            "RelatedObjectsOfObject",
        ),
        (
            "This creature gets -2/-0 as long as two or more creatures are blocking it.",
            "RelatedObjectsOfObject",
        ),
        (
            "This creature gets +2/+2 as long as two or more Equipment are attached to it.",
            "RelatedObjectsOfObject",
        ),
        (
            "This creature can't be blocked as long as it's attacking alone.",
            "AttackingAlone",
        ),
    ] {
        let found = guards(text).unwrap_or_else(|error| panic!("{text}: {error}"));
        assert!(
            found.iter().any(|program| program.contains(read)),
            "{text}: {found:?}"
        );
    }
}

#[test]
fn a_static_condition_on_a_later_layer_or_an_unrecorded_fact_refuses() {
    for text in [
        "This creature gets +1/+1 as long as its power is 2 or less.",
        "This creature gets +1/+1 as long as you control a creature with power 4 or greater.",
        "This creature gets +1/+1 as long as it's blocking alone.",
    ] {
        assert!(guards(text).is_err(), "{text}");
    }
}

/// The condition program of the first ability of the text that has one.
fn intervening(type_line: &str, text: &str) -> Result<vizier_rules::Program, String> {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let source = super::tests::probe_source(type_line, text);
    let (path, result) = grammar.compile_with_path(&source, &rules);
    if path != CompilePath::Node {
        return Err(format!("{path:?}: {result:?}"));
    }
    let card = result.map_err(|error| format!("{error:?}"))?;
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card.clone()], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    card.abilities
        .into_iter()
        .find_map(|ability| ability.condition_program)
        .ok_or_else(|| "no condition program".to_owned())
}

#[test]
fn an_intervening_if_takes_the_object_of_a_zone_change_or_a_cast_by_role() {
    for text in [
        "Whenever another creature you control enters, if that creature has greater power or toughness than this creature, put a +1/+1 counter on this creature.",
        "Whenever this creature or another creature you control dies, if it had a +1/+1 counter on it, you gain 1 life.",
        "Whenever another creature enters, if it has a +1/+1 counter on it, you gain 1 life.",
    ] {
        let program =
            intervening("Creature — Beast", text).unwrap_or_else(|error| panic!("{text}: {error}"));
        let object = vizier_content_magic::event_parameter(
            &program,
            vizier_content_magic::EventRole::Object,
        );
        assert!(object.is_some(), "{text}: {program:?}");
        assert_eq!(program.captures.len(), 1, "{text}");
    }
}

#[test]
fn an_intervening_if_on_the_source_has_more_observers() {
    for text in [
        "Whenever this creature becomes tapped, if it has a +1/+1 counter on it, you gain 1 life.",
        "Whenever a creature attacks you or a planeswalker you control, if this creature has defender, it loses defender and gains trample.",
        "Whenever this creature deals combat damage to a player, if it has fewer than four +1/+1 counters on it, put a +1/+1 counter on it.",
    ] {
        let program =
            intervening("Creature — Beast", text).unwrap_or_else(|error| panic!("{text}: {error}"));
        assert!(program.captures.is_empty(), "{text}");
    }
}

/// The observers of combat damage and of an attack store the creature.
#[test]
fn an_intervening_if_reads_the_creature_of_a_combat_event() {
    for text in [
        "Whenever a creature you control deals combat damage to a player, if it has a +1/+1 counter on it, you gain 1 life.",
        "Whenever a creature attacks you, if it has a +1/+1 counter on it, you gain 1 life.",
    ] {
        let read = intervening("Creature — Beast", text);
        assert!(read.is_ok(), "{text}: {:?}", read.err());
    }
}

#[test]
fn a_paid_object_is_tested_as_the_body_starts() {
    for text in [
        "{T}, Sacrifice another creature: Target player loses 1 life. If the sacrificed creature was legendary, amass Orcs 2.",
        "{T}, Discard a card: Draw a card. If the discarded card was a creature card, amass Orcs 1.",
    ] {
        assert!(refusals("Creature — Human", text).is_empty(), "{text}");
    }
}

#[test]
fn the_source_is_read_beside_the_object_of_its_event() {
    for text in [
        "Whenever another green creature you control enters, put a +1/+1 counter on Node Probe. Then if that creature's power is greater than Node Probe's power, put another +1/+1 counter on Node Probe.",
        "Whenever an opponent casts a noncreature spell, this creature deals damage equal to its power to that player.",
    ] {
        assert!(refusals("Creature — Human", text).is_empty(), "{text}");
    }
}
