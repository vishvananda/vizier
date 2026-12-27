//! Events that reach the shared subject test (rules 603.2 and 603.10).

use super::tests::{audit, probe_source};
use super::{CompilePath, NodeCapability};
use crate::{
    AbilityZone, TriggerEventKind, TriggerObservationCondition, TriggerSpec, TriggerSubject,
};

/// The trigger of the first ability, after catalog checks.
fn trigger_of(type_line: &str, text: &str) -> TriggerSpec {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = grammar.compile_with_path(&probe_source(type_line, text), &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
    let card = result.unwrap_or_else(|error| panic!("{text}: {error:?}"));
    let trigger = card.abilities[0].spec.trigger.clone().unwrap();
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
fn a_permanent_that_leaves_for_another_zone_is_a_departure() {
    use AbilityZone::{Battlefield, Exile, Hand};
    for (text, to, subject) in [
        (
            "Whenever a permanent is returned to your hand, you gain 1 life.",
            Hand,
            TriggerSubject::Any,
        ),
        (
            "Whenever a creature you control is put into exile from the battlefield, you gain 1 life.",
            Exile,
            TriggerSubject::Any,
        ),
        (
            "Whenever one or more noncreature permanents are returned to hand, draw a card.",
            Hand,
            TriggerSubject::SimultaneousMatching,
        ),
    ] {
        let trigger = trigger_of("Enchantment", text);
        assert_eq!(trigger.event, TriggerEventKind::ZoneChange, "{text}");
        assert_eq!(
            (trigger.from_zone, trigger.to_zone, trigger.subject),
            (Some(Battlefield), Some(to), subject),
            "{text}"
        );
    }
}

#[test]
fn a_card_that_arrives_is_tested_as_a_card() {
    let text =
        "Whenever a creature card is put into your graveyard from anywhere, you gain 1 life.";
    let trigger = trigger_of("Enchantment", text);
    assert_eq!(
        (trigger.from_zone, trigger.to_zone, trigger.subject),
        (None, Some(AbilityZone::Graveyard), TriggerSubject::Any)
    );
    let filter = format!("{:?}", trigger.object_filter);
    assert!(filter.contains("Graveyard"), "{filter}");
    assert!(filter.contains("Not(Token)"), "{filter}");
}

#[test]
fn cards_that_move_from_a_graveyard_form_one_group() {
    let trigger = trigger_of(
        "Creature",
        "Whenever one or more cards are put into exile from your graveyard, you gain 1 life.",
    );
    assert_eq!(
        (trigger.from_zone, trigger.to_zone, trigger.subject),
        (
            Some(AbilityZone::Graveyard),
            Some(AbilityZone::Exile),
            TriggerSubject::SimultaneousMatching
        )
    );
}

/// A card is tested for its owner as it arrives, and a token is not a card
/// (rules 111.6 and 404.2).
#[test]
fn a_card_that_reaches_an_opponents_graveyard_is_tested_for_its_owner() {
    let trigger = trigger_of(
        "Enchantment",
        "Whenever a creature card is put into an opponent's graveyard from anywhere, you gain 1 life.",
    );
    assert_eq!(
        (
            trigger.event,
            trigger.from_zone,
            trigger.to_zone,
            trigger.subject
        ),
        (
            TriggerEventKind::ZoneChange,
            None,
            Some(AbilityZone::Graveyard),
            TriggerSubject::Any
        )
    );
    assert_eq!(
        trigger.object_filter,
        Some(crate::TargetSpecPredicate::ObjectMatching {
            domain: crate::TargetObjectDomain::Graveyard,
            predicate: vizier_rules::ObjectPredicate::All(vec![
                vizier_rules::ObjectPredicate::CardTypes(
                    crate::PermanentType::Creature.runtime_bit()
                ),
                vizier_rules::ObjectPredicate::OwnedByOpponentOf(0),
                vizier_rules::ObjectPredicate::Not(Box::new(vizier_rules::ObjectPredicate::Token)),
            ]),
            inputs: vec![crate::TargetSpecPredicateInput::Controller],
        })
    );
}

#[test]
fn a_card_observes_its_own_move() {
    // The snapshot of a departed permanent says whether it was modified
    // (rules 603.10a and 700.9).
    let departed = trigger_of(
        "Enchantment",
        "Whenever a modified creature you control leaves the battlefield, draw a card.",
    );
    assert_eq!(departed.event, TriggerEventKind::ZoneChange);
    // A card sees its own arrival in the graveyard (rule 603.6c), and no
    // other move from where it arrives.
    let arrival = trigger_of(
        "Creature",
        "When this creature is put into a graveyard from anywhere, you gain 1 life.",
    );
    assert_eq!(arrival.from_zone, None);
    assert_eq!(arrival.to_zone, Some(crate::AbilityZone::Graveyard));
    let exiled = trigger_of(
        "Creature",
        "When this creature is put into exile from the battlefield, you gain 1 life.",
    );
    assert_eq!(exiled.from_zone, Some(crate::AbilityZone::Battlefield));
    assert_eq!(exiled.to_zone, Some(crate::AbilityZone::Exile));
}

/// Rule 603.10a: each card that leaves a graveyard is one trigger.
#[test]
fn each_card_that_leaves_a_graveyard_is_observed() {
    let trigger = trigger_of(
        "Enchantment",
        "Whenever a card leaves your graveyard, you gain 1 life.",
    );
    assert_eq!(
        (trigger.from_zone, trigger.to_zone, trigger.subject),
        (
            Some(crate::AbilityZone::Graveyard),
            None,
            TriggerSubject::Any
        )
    );
}

#[test]
fn a_transformation_is_observed_for_the_source_and_a_described_permanent() {
    let source = trigger_of(
        "Creature",
        "Whenever this creature transforms, you gain 1 life.",
    );
    assert_eq!(
        (source.event, source.subject),
        (TriggerEventKind::Transforms, TriggerSubject::Source)
    );
    let other = trigger_of(
        "Enchantment",
        "Whenever a permanent you control transforms into a non-Human creature, you gain 1 life.",
    );
    assert_eq!(
        (other.event, other.subject),
        (TriggerEventKind::Transforms, TriggerSubject::Any)
    );
    assert!(other.object_filter.is_some());
}

#[test]
fn a_counted_player_act_is_read_from_the_turn_history() {
    for (text, event) in [
        (
            "Whenever you gain life for the first time each turn, draw a card.",
            TriggerEventKind::LifeGain,
        ),
        (
            "Whenever you lose life for the first time each turn, draw a card.",
            TriggerEventKind::LifeChange,
        ),
        (
            "Whenever you surveil for the first time each turn, draw a card.",
            TriggerEventKind::PlayerAction(crate::PlayerAction::Surveil),
        ),
    ] {
        let trigger = trigger_of("Enchantment", text);
        assert_eq!(trigger.event, event, "{text}");
        assert!(
            matches!(
                trigger.observation_condition,
                Some(TriggerObservationCondition::AtEvent {
                    observation: None,
                    ..
                })
            ),
            "{text}: {trigger:?}"
        );
    }
}

#[test]
fn an_act_that_the_history_does_not_count_is_refused() {
    for (text, gap) in [
        (
            "Whenever you investigate for the first time each turn, draw a card.",
            "investigation count of a turn",
        ),
        (
            "Whenever an opponent loses life for the first time each turn, draw a card.",
            "turn count of the player who acts at observation",
        ),
    ] {
        refuses("Enchantment", text, NodeCapability::Engine(gap));
    }
}

/// The observer fires as the mana spent this turn reaches the number
/// (rule 700.14). Only a permanent has that observer.
#[test]
fn an_expend_observer_counts_from_the_battlefield_only() {
    let trigger = trigger_of("Enchantment", "Whenever you expend 4, draw a card.");
    assert_eq!(
        (
            trigger.event,
            trigger.controller_scope,
            trigger.subject,
            trigger.observation_condition,
            trigger.object_filter,
            trigger.from_zone,
            trigger.to_zone,
        ),
        (
            TriggerEventKind::PlayerAction(crate::PlayerAction::Expend),
            crate::TriggerControllerScope::SourceController,
            TriggerSubject::Any,
            Some(TriggerObservationCondition::ManaSpentReaches(4)),
            None,
            None,
            None,
        )
    );
    refuses(
        "Creature — Raccoon",
        "Whenever you expend 4, return this card from your graveyard to your hand.",
        NodeCapability::Engine("player event observer zone"),
    );
}

#[test]
fn one_sacrifice_that_satisfies_both_parts_of_an_or_has_one_observer() {
    let trigger = trigger_of(
        "Artifact",
        "Whenever you sacrifice this artifact or another artifact, you gain 1 life.",
    );
    assert_eq!(trigger.subject, TriggerSubject::SourceOrMatching);
    assert_eq!(
        trigger.zone_change_reason,
        crate::ZoneChangeReasonFilter::Sacrifice
    );
    assert!(!trigger.exclude_source);
    // An entry and a sacrifice are two moves, so each has its observer.
    let entry = trigger_of(
        "Artifact",
        "When this artifact enters and when you sacrifice it, you gain 1 life.",
    );
    assert_eq!(entry.to_zone, Some(AbilityZone::Battlefield));
}

/// The monarch designation has its own record, which the player act
/// observer reads.
#[test]
fn becoming_the_monarch_is_a_player_act() {
    let trigger = trigger_of(
        "Enchantment",
        "Whenever you become the monarch, draw a card.",
    );
    assert_eq!(
        trigger.event,
        TriggerEventKind::PlayerAction(vizier_content_magic::PlayerAction::BecomeMonarch)
    );
    assert_eq!(
        trigger.controller_scope,
        crate::TriggerControllerScope::SourceController
    );
    assert_eq!(trigger.observation_condition, None);
}

#[test]
fn an_event_without_an_observer_names_what_is_missing() {
    for (text, gap) in [
        (
            "Whenever all creatures you control attack, draw a card.",
            "declaration in which every matching creature attacks",
        ),
        (
            "Whenever you forage, draw a card.",
            "observer of this player act",
        ),
    ] {
        refuses("Enchantment", text, NodeCapability::Engine(gap));
    }
}

#[test]
fn the_cause_of_a_target_is_tested_at_the_targeting_observer() {
    use crate::TriggerControllerScope as By;
    for (text, subject, spells_only, controller, described) in [
        (
            "Whenever this creature becomes the target of a spell or ability an opponent controls, you gain 1 life.",
            TriggerSubject::Source,
            false,
            By::OpponentOfSourceController,
            false,
        ),
        (
            "Whenever a creature you control becomes the target of a spell or ability an opponent controls, you gain 1 life.",
            TriggerSubject::Any,
            false,
            By::OpponentOfSourceController,
            false,
        ),
        (
            "Whenever this creature becomes the target of a spell, you gain 1 life.",
            TriggerSubject::Source,
            true,
            By::Any,
            false,
        ),
        (
            "Whenever this creature becomes the target of an Aura spell, you gain 1 life.",
            TriggerSubject::Source,
            true,
            By::Any,
            true,
        ),
    ] {
        let trigger = trigger_of("Creature", text);
        assert_eq!(trigger.event, TriggerEventKind::BecomesTarget, "{text}");
        assert_eq!(trigger.subject, subject, "{text}");
        let Some(TriggerObservationCondition::StackCause {
            kind,
            controller: by,
            spell,
        }) = trigger.observation_condition
        else {
            panic!("{text}: {trigger:?}")
        };
        assert_eq!(
            (
                kind == vizier_content_magic::StackCauseKind::Spells,
                by,
                spell.is_some()
            ),
            (spells_only, controller, described),
            "{text}"
        );
    }
}

#[test]
fn a_permanent_observes_only_its_own_phasing() {
    for (text, event) in [
        (
            "Whenever this creature phases in, draw a card.",
            TriggerEventKind::PhasesIn,
        ),
        (
            "Whenever this creature phases out, discard a card.",
            TriggerEventKind::PhasesOut,
        ),
    ] {
        let trigger = trigger_of("Creature", text);
        assert_eq!(
            (trigger.event, trigger.subject),
            (event, TriggerSubject::Source),
            "{text}"
        );
    }
    refuses(
        "Creature",
        "Whenever this creature or another Spirit you control phases in, create a tapped 1/1 white Spirit creature token with flying.",
        NodeCapability::Engine("phasing observer of another permanent"),
    );
}

#[test]
fn a_state_trigger_reads_a_count_without_its_source_and_few_counters() {
    for (type_line, text) in [
        (
            "Creature",
            "When you control no other creatures, sacrifice this creature.",
        ),
        (
            "Creature",
            "When you control no other artifacts, sacrifice this creature.",
        ),
        (
            "Enchantment",
            "When this enchantment has no +1/+1 counters on it, sacrifice it.",
        ),
    ] {
        let trigger = trigger_of(type_line, text);
        assert_eq!(trigger.event, TriggerEventKind::StateTrigger, "{text}");
        assert!(
            matches!(
                trigger.observation_condition,
                Some(crate::TriggerObservationCondition::PermanentSet(
                    crate::EffectCondition::Not(_)
                ))
            ),
            "{text}"
        );
    }
    // A test that the permanent set cannot state is a program that the
    // engine runs as the state is checked (rule 603.8).
    let text = "When you control a creature with toughness 2 or less, sacrifice this creature.";
    let trigger = trigger_of("Creature", text);
    assert_eq!(trigger.event, TriggerEventKind::StateTrigger, "{text}");
    assert!(
        matches!(
            &trigger.observation_condition,
            Some(crate::TriggerObservationCondition::AtEvent {
                condition,
                observation: None,
            }) if condition.kind == vizier_rules::ProgramKind::TriggerEventCondition
        ),
        "{text}: {:?}",
        trigger.observation_condition
    );
    // The card would have to function in the graveyard.
    refuses(
        "Creature",
        "When you control a creature with toughness 2 or less, return this card from your graveyard to your hand.",
        NodeCapability::Engine("state trigger outside the battlefield"),
    );
}

#[test]
fn the_catalog_admits_a_state_trigger_on_few_counters() {
    let rules = crate::default_ruleset().expect("ruleset");
    let card = crate::OracleGrammarCompiler::shared()
        .expect("grammar")
        .compile(
            &probe_source(
                "Enchantment",
                "When this enchantment has no +1/+1 counters on it, sacrifice it.",
            ),
            &rules,
        )
        .expect("a compiled enchantment");
    let bytes = crate::artifact::encode_structured_fixture_artifact(vec![card], &rules)
        .expect("an artifact with the state trigger");
    crate::load_cardpack(&bytes).expect("a loaded pack");
}

#[test]
fn a_departure_has_a_limit_and_an_unread_life_loss_captures_nothing() {
    let sacrificed = trigger_of(
        "Creature",
        "Whenever you sacrifice this creature or another creature, you gain 1 life. This ability triggers only once each turn.",
    );
    assert_eq!(sacrificed.subject, TriggerSubject::SourceOrMatching);
    let lost = trigger_of("Creature", "Whenever you lose life, draw a card.");
    assert_eq!(lost.event, TriggerEventKind::LifeChange);
}
