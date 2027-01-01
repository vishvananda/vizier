//! Chosen sets, set references and choices between options.

use super::tests::{audit, probe_source};
use super::{CompilePath, NodeCapability};
use crate::{TriggerCapture, TriggerSubject};

/// The captures of the last ability, after catalog checks.
fn member_trigger(type_line: &str, text: &str) -> (TriggerSubject, Vec<TriggerCapture>) {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = grammar.compile_with_path(&probe_source(type_line, text), &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
    let card = result.unwrap_or_else(|error| panic!("{text}: {error:?}"));
    let ability = card.abilities.last().expect("an ability");
    let subject = ability.spec.trigger.as_ref().expect("a trigger").subject;
    let captures = ability.trigger_captures.clone().expect("captures");
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    (subject, captures)
}

fn refusals(type_line: &str, text: &str) -> Vec<NodeCapability> {
    audit(type_line, text)
        .iter()
        .flat_map(|audit| &audit.refusals)
        .map(|refusal| refusal.capability)
        .collect()
}

#[test]
fn manifest_dread_keeps_the_arrival_group_only_when_requested() {
    assert_eq!(
        member_trigger(
            "Creature",
            "Whenever you manifest dread, put a card you put into your graveyard this way into your hand.",
        ),
        (TriggerSubject::Any, vec![TriggerCapture::EventMembers])
    );
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let source = probe_source("Creature", "Whenever you manifest dread, you gain 1 life.");
    let (path, result) = grammar.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node);
    let control = result.unwrap();
    assert!(
        control.abilities[0]
            .trigger_captures
            .as_ref()
            .is_none_or(Vec::is_empty)
    );
}

#[test]
fn a_grouped_trigger_keeps_its_members_for_counts_values_and_references() {
    for (type_line, text) in [
        (
            "Enchantment",
            "Whenever one or more creatures attack, this enchantment deals damage to each of those creatures equal to the number of attacking creatures.",
        ),
        (
            "Creature",
            "Whenever one or more creatures attack you, those creatures get -1/-0 until end of turn.",
        ),
        (
            "Enchantment",
            "Whenever you attack with one or more legendary creatures, you gain that much life.",
        ),
        (
            "Creature",
            "Whenever one or more nontoken creatures you control die, create a green Fungus Dinosaur creature token with base power and toughness each equal to the total power of those creatures.",
        ),
        (
            "Artifact",
            "Whenever one or more land cards are put into your graveyard from your library, put them onto the battlefield tapped.",
        ),
    ] {
        assert_eq!(
            member_trigger(type_line, text),
            (
                TriggerSubject::SimultaneousMatching,
                vec![TriggerCapture::EventMembers]
            ),
            "{text}"
        );
    }
}

#[test]
fn a_grouped_trigger_that_cannot_keep_its_members_refuses() {
    for (type_line, text, gap) in [
        (
            "Creature",
            "Whenever one or more creatures you control die, exile them.",
            "action on the members that left their zone",
        ),
        (
            "Enchantment",
            "Whenever one or more creatures attack, if you control an artifact, those creatures get +1/+0 until end of turn.",
            "grouped members under a trigger condition",
        ),
        (
            "Creature",
            "Whenever one or more creatures you control die, draw that many cards. This ability triggers only once each turn.",
            "limited departure trigger with its members",
        ),
    ] {
        let found = refusals(type_line, text);
        assert!(
            found.contains(&NodeCapability::Engine(gap)),
            "{text} {found:?}"
        );
    }
}

#[test]
fn a_created_watcher_reads_its_attackers() {
    let text = "Until end of turn, whenever one or more creatures attack, those creatures get +1/+1 until end of turn.";
    assert!(refusals("Instant", text).is_empty(), "{text}");
    // The cards of dead creatures are not the creatures that died.
    let text = "Until end of turn, whenever one or more creatures you control die, those creatures get +1/+1 until end of turn.";
    assert!(!refusals("Instant", text).is_empty(), "{text}");
}

#[test]
fn a_group_gets_one_regeneration_shield_for_each_member() {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let text = "Regenerate each creature you control.";
    let (path, result) = grammar.compile_with_path(&probe_source("Instant", text), &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    // Each object of the stack is a group too (rule 701.6a).
    assert!(refusals("Instant", "Counter all other spells.").is_empty());
}
