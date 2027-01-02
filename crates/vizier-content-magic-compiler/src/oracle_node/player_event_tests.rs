//! Player events with one engine commit point, and the near misses that stay
//! refused.

use super::frame::NodeAbility;
use super::tests::audit;
use crate::gather::Gather as _;
use crate::{
    PermanentType, PlayerAction, TargetSpecPredicate, TriggerActivationCostFilter,
    TriggerActivationKindFilter, TriggerControllerScope, TriggerEventKind, TriggerSpec,
    TriggerSubject,
};

fn specs(text: &str) -> Vec<TriggerSpec> {
    let rows = audit("Enchantment", text);
    let Some(NodeAbility::Triggered(triggered)) = &rows[0].lowered else {
        panic!("{text}: {:?}", rows[0].refusals)
    };
    std::iter::once(triggered.trigger.spec.clone())
        .chain(triggered.trigger.alternatives.iter().cloned())
        .gather()
}

#[test]
fn each_action_is_one_typed_observer_of_the_acting_player() {
    use PlayerAction as Action;
    use TriggerControllerScope::{OpponentOfSourceController as Opponent, SourceController as You};
    for (text, action, scope) in [
        ("Whenever you scry, you gain 1 life.", Action::Scry, You),
        (
            "Whenever you surveil, you gain 1 life.",
            Action::Surveil,
            You,
        ),
        (
            "Whenever you proliferate, you gain 1 life.",
            Action::Proliferate,
            You,
        ),
        (
            "Whenever you commit a crime, you gain 1 life.",
            Action::CommitCrime,
            You,
        ),
        (
            "Whenever an opponent commits a crime, you gain 1 life.",
            Action::CommitCrime,
            Opponent,
        ),
        (
            "Whenever you complete a dungeon, you gain 1 life.",
            Action::CompleteDungeon,
            You,
        ),
        (
            "Whenever you get one or more {E}, you gain 1 life.",
            Action::GetEnergy,
            You,
        ),
        (
            "Whenever you create a token, you gain 1 life.",
            Action::CreateToken,
            You,
        ),
    ] {
        let [spec]: [TriggerSpec; 1] = specs(text).try_into().expect(text);
        assert_eq!(spec.event, TriggerEventKind::PlayerAction(action), "{text}");
        assert_eq!(spec.subject, TriggerSubject::Any, "{text}");
        assert_eq!(spec.controller_scope, scope, "{text}");
        assert!(spec.object_filter.is_none(), "{text}");
    }
}

#[test]
fn scry_or_surveil_observes_both_actions() {
    let events = specs("Whenever you scry or surveil, you gain 1 life.")
        .iter()
        .map(|spec| spec.event)
        .collect::<Vec<_>>();
    assert_eq!(
        events,
        [
            TriggerEventKind::PlayerAction(PlayerAction::Scry),
            TriggerEventKind::PlayerAction(PlayerAction::Surveil),
        ]
    );
}

#[test]
fn a_tap_for_mana_observes_your_tap_symbol_mana_ability() {
    for (text, subject, filtered) in [
        (
            "Whenever you tap a Swamp for mana, add an additional {B}.",
            TriggerSubject::Any,
            true,
        ),
        (
            "Whenever you tap a creature for mana, add an additional {G}.",
            TriggerSubject::Any,
            true,
        ),
        (
            "Whenever you tap a land for mana, you gain 1 life.",
            TriggerSubject::Any,
            true,
        ),
    ] {
        let [spec]: [TriggerSpec; 1] = specs(text).try_into().expect(text);
        assert_eq!(spec.event, TriggerEventKind::AbilityActivated, "{text}");
        assert_eq!(spec.subject, subject, "{text}");
        assert_eq!(spec.object_filter.is_some(), filtered, "{text}");
        assert_eq!(
            spec.controller_scope,
            TriggerControllerScope::SourceController
        );
        assert_eq!(
            spec.activation_kind_filter,
            TriggerActivationKindFilter::Mana
        );
        assert_eq!(
            spec.activation_cost_filter,
            TriggerActivationCostFilter::TapsSource
        );
    }
}

/// The observer stores the player who acted when the body names that player.
#[test]
fn an_act_supplies_that_player() {
    let text = "Whenever an opponent commits a crime, that player loses 1 life.";
    assert_eq!(
        specs(text)[0].controller_scope,
        TriggerControllerScope::OpponentOfSourceController
    );
}

/// A trigger on a tap for mana that adds no mana uses the stack, so its
/// controller can answer as it resolves (rules 605.1b and 603.3).
#[test]
fn a_tap_for_mana_can_ask_when_the_trigger_adds_no_mana() {
    let text = "Whenever an opponent taps a Mountain for mana, you may gain 1 life.";
    assert!(audit("Enchantment", text)[0].admitted(), "{text}");
}

#[test]
fn near_misses_stay_refused() {
    for text in [
        // The observer reads the permanent after its tap, so it cannot test
        // that the permanent was untapped.
        "Whenever you tap an untapped land creature for mana, add an additional {G}.",
        // The collector of land plays reads battlefield observers only.
        "Whenever you play a land, return this card from your graveyard to your hand.",
    ] {
        let rows = audit("Enchantment", text);
        assert!(!rows[0].admitted(), "{text}");
    }
}

#[test]
fn a_reminder_before_a_comma_leaves_a_printed_line() {
    let text = "Whenever you get one or more {E} (energy counters), put a +1/+1 counter on target creature you control.\n{4}, {T}: You get {E}.";
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&super::tests::probe_source("Artifact", text), &rules);
    assert_eq!(path, super::CompilePath::Node, "{result:?}");
    assert!(result.is_ok());
}

/// Two card types are a conjunction that the observer tests on the tapped
/// permanent (rule 106.12a).
#[test]
fn a_mana_tap_observer_reads_two_card_types_together() {
    use vizier_rules::ObjectPredicate;
    let [spec] = &specs("Whenever you tap a land creature for mana, add an additional {G}.")[..]
    else {
        panic!("one trigger");
    };
    assert_eq!(spec.event, TriggerEventKind::AbilityActivated);
    assert_eq!(spec.subject, TriggerSubject::Any);
    assert_eq!(
        spec.activation_kind_filter,
        TriggerActivationKindFilter::Mana
    );
    assert_eq!(
        spec.activation_cost_filter,
        TriggerActivationCostFilter::TapsSource
    );
    assert_eq!(
        spec.controller_scope,
        TriggerControllerScope::SourceController
    );
    let Some(TargetSpecPredicate::ObjectMatching {
        predicate: ObjectPredicate::All(atoms),
        inputs,
        ..
    }) = &spec.object_filter
    else {
        panic!("{:?}", spec.object_filter);
    };
    assert!(inputs.is_empty(), "{inputs:?}");
    assert_eq!(atoms.len(), 2, "{atoms:?}");
    for card_type in [PermanentType::Land, PermanentType::Creature] {
        assert!(
            atoms.contains(&ObjectPredicate::CardTypes(card_type.runtime_bit())),
            "{atoms:?}"
        );
    }
}
