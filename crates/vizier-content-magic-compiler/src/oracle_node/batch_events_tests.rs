//! "Whenever one or more ..." events (rule 603.2c). The bodies that read
//! the members of the group are in `selections_tests`.

use super::tests::{audit, probe_source};
use super::{CompilePath, NodeCapability};
use crate::{AbilityZone, TriggerEventKind, TriggerObservationCondition, TriggerSpec};

/// The trigger of the first ability, after catalog checks. It keeps no member
/// of its event.
fn grouped_trigger(type_line: &str, text: &str) -> TriggerSpec {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = grammar.compile_with_path(&probe_source(type_line, text), &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
    let card = result.unwrap_or_else(|error| panic!("{text}: {error:?}"));
    assert_eq!(
        card.abilities[0].trigger_captures.as_deref(),
        Some(&[][..]),
        "{text}"
    );
    let trigger = card.abilities[0].spec.trigger.clone().unwrap();
    assert_eq!(
        trigger.subject,
        crate::TriggerSubject::SimultaneousMatching,
        "{text}"
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    trigger
}

fn refuses(type_line: &str, text: &str, capability: NodeCapability) {
    let audits = audit(type_line, text);
    assert!(
        audits
            .iter()
            .flat_map(|audit| &audit.refusals)
            .any(|refusal| refusal.capability == capability),
        "{text} {audits:?}"
    );
}

#[test]
fn a_zone_change_group_is_one_trigger_for_the_event() {
    use AbilityZone::{Battlefield, Graveyard, Library};
    for (type_line, text, from, to) in [
        (
            "Creature",
            "Whenever one or more creature cards leave your graveyard, each opponent loses 1 life and you gain 1 life.",
            Some(Graveyard),
            None,
        ),
        (
            "Creature",
            "Whenever one or more cards leave your graveyard, create a 3/2 red and white Spirit creature token.",
            Some(Graveyard),
            None,
        ),
        (
            "Enchantment",
            "Whenever one or more artifact and/or creature cards leave your graveyard, you gain 1 life.",
            Some(Graveyard),
            None,
        ),
        (
            "Creature",
            "Whenever one or more land cards are put into your graveyard from anywhere, you gain 2 life.",
            None,
            Some(Graveyard),
        ),
        (
            "Creature",
            "Whenever one or more creature cards are put into your graveyard from your library, create a 2/2 black Zombie creature token.",
            Some(Library),
            Some(Graveyard),
        ),
        (
            "Creature",
            "Whenever one or more other creatures die, scry 1.",
            Some(Battlefield),
            Some(Graveyard),
        ),
        (
            "Creature",
            "Whenever one or more permanents you control leave the battlefield, scry 1.",
            Some(Battlefield),
            None,
        ),
    ] {
        let trigger = grouped_trigger(type_line, text);
        assert_eq!(trigger.event, TriggerEventKind::ZoneChange, "{text}");
        assert_eq!((trigger.from_zone, trigger.to_zone), (from, to), "{text}");
    }
}

#[test]
fn the_cards_of_your_graveyard_are_your_cards_and_no_tokens() {
    let trigger = grouped_trigger(
        "Creature",
        "Whenever one or more cards leave your graveyard, create a 3/2 red and white Spirit creature token.",
    );
    let filter = format!("{:?}", trigger.object_filter);
    assert!(filter.contains("Graveyard"), "{filter}");
    assert!(filter.contains("OwnedBy"), "{filter}");
    assert!(filter.contains("Not(Token)"), "{filter}");
}

#[test]
fn a_block_group_tests_each_permanent_that_became_blocked() {
    let trigger = grouped_trigger(
        "Creature",
        "Whenever one or more creatures you control become blocked, create a Treasure token.",
    );
    assert_eq!(trigger.event, TriggerEventKind::BecomesBlocked);
    assert_eq!((trigger.from_zone, trigger.to_zone), (None, None));
}

#[test]
fn a_use_limit_keeps_its_existing_owner() {
    let trigger = grouped_trigger(
        "Creature",
        "Whenever one or more cards leave your graveyard, you draw a card and you lose 1 life. This ability triggers only once each turn.",
    );
    assert!(matches!(
        trigger.observation_condition,
        Some(TriggerObservationCondition::OnceEachTurn(None))
    ));
    // An event that the condition refuses spends no use (rule 603.2h).
    let during = grouped_trigger(
        "Enchantment",
        "Whenever one or more creature cards are put into your graveyard from anywhere during your turn, create a 1/1 green Insect creature token. This ability triggers only once each turn.",
    );
    let observed = during.observation_condition.expect("a condition");
    assert!(observed.once_each_turn(), "{observed:?}");
    assert!(observed.event_condition().is_some(), "{observed:?}");
}

#[test]
fn an_event_without_one_commit_point_is_refused() {
    // The permanents of one move enter in one event, so the group is one
    // trigger (rule 603.2c).
    let entries = grouped_trigger(
        "Creature",
        "Whenever one or more other Rabbits, Bats, Birds, and/or Mice you control enter, scry 1.",
    );
    assert_eq!(entries.to_zone, Some(AbilityZone::Battlefield));
    // The engine collects the taps of one change and merges them.
    let taps = grouped_trigger(
        "Enchantment",
        "Whenever one or more nontoken Merfolk you control become tapped, create a 1/1 blue Merfolk creature token with hexproof.",
    );
    assert_eq!(taps.event, TriggerEventKind::PermanentTapped);
    // A departure has one commit point, so the group is one trigger. Its
    // body does not read the members.
    let text = "Whenever one or more other creatures you control leave the battlefield without dying, draw a card.";
    let trigger = grouped_trigger("Creature", text);
    assert_eq!(trigger.event, TriggerEventKind::ZoneChange);
    assert_eq!(
        trigger.observation_condition,
        Some(TriggerObservationCondition::LeavesWithoutDying)
    );
    assert_eq!(trigger.from_zone, Some(AbilityZone::Battlefield));
    assert_eq!(trigger.to_zone, None);
    assert_eq!(
        trigger.controller_scope,
        crate::TriggerControllerScope::SourceController
    );
    assert!(trigger.exclude_source);
    refuses(
        "Creature",
        "Whenever one or more other creatures you control leave the battlefield without dying, return them to the battlefield at the beginning of the next end step.",
        NodeCapability::Engine("objects of a grouped event"),
    );
}
