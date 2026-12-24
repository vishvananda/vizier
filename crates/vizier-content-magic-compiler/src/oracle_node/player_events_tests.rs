//! Shuffles, taps, card plays and the life changes of other players: the
//! accepted readings and the near misses that stay refused.

use super::frame::NodeAbility;
use super::tests::audit;
use crate::gather::Gather as _;
use crate::{
    PlayerAction, TargetSpecPredicate, TriggerControllerScope, TriggerEventKind,
    TriggerObservationCondition, TriggerSpec,
};
use TriggerControllerScope::{
    Any, OpponentOfSourceController as Opponent, SourceController as You,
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
fn a_shuffle_is_an_action_of_the_library_owner() {
    let [spec]: [TriggerSpec; 1] =
        specs("Whenever an opponent shuffles their library, you gain 1 life.")
            .try_into()
            .expect("one observer");
    assert_eq!(
        spec.event,
        TriggerEventKind::PlayerAction(PlayerAction::ShuffleLibrary)
    );
    assert_eq!(spec.controller_scope, Opponent);
    assert!(spec.object_filter.is_none());
}

#[test]
fn your_tap_of_an_untapped_creature_keeps_the_rest_of_the_filter() {
    let [spec]: [TriggerSpec; 1] =
        specs("Whenever you tap an untapped creature an opponent controls, you gain 1 life.")
            .try_into()
            .expect("one observer");
    assert_eq!(
        spec.event,
        TriggerEventKind::PlayerAction(PlayerAction::TapPermanent)
    );
    assert_eq!(spec.controller_scope, You);
    assert!(matches!(
        spec.object_filter,
        Some(TargetSpecPredicate::ObjectMatching { .. })
    ));
}

#[test]
fn a_land_play_of_each_scope_marks_each_play() {
    for (text, scope) in [
        (
            "Whenever an opponent plays a land, you gain 1 life.",
            Opponent,
        ),
        (
            "Whenever a player plays a land, that player draws a card.",
            Any,
        ),
    ] {
        let [spec]: [TriggerSpec; 1] = specs(text).try_into().expect(text);
        assert_eq!(spec.event, TriggerEventKind::LandPlayed, "{text}");
        assert_eq!(spec.controller_scope, scope, "{text}");
        assert_eq!(
            spec.observation_condition,
            Some(TriggerObservationCondition::CardPlayed),
            "{text}"
        );
    }
    let [later]: [TriggerSpec; 1] = specs(
        "Whenever you play a land, if it wasn't the first land you played this turn, this \
         enchantment deals 1 damage to you.",
    )
    .try_into()
    .expect("one observer");
    assert_eq!(later.observation_condition, None);
}

#[test]
fn a_card_play_is_a_land_play_or_a_cast_card() {
    let observed = specs("Whenever you play a card, draw a card.");
    assert_eq!(
        observed.iter().map(|spec| spec.event).collect::<Vec<_>>(),
        [TriggerEventKind::LandPlayed, TriggerEventKind::SpellCast]
    );
    for spec in &observed {
        assert_eq!(spec.controller_scope, You);
        assert_eq!(
            spec.observation_condition,
            Some(TriggerObservationCondition::CardPlayed)
        );
    }
}

#[test]
fn another_player_life_change_supplies_its_amount() {
    for (text, event, scope) in [
        (
            "Whenever an opponent loses life, you gain that much life.",
            TriggerEventKind::LifeChange,
            Opponent,
        ),
        (
            "Whenever an opponent gains life, you gain that much life.",
            TriggerEventKind::LifeGain,
            Opponent,
        ),
    ] {
        let [spec]: [TriggerSpec; 1] = specs(text).try_into().expect(text);
        assert_eq!(spec.event, event, "{text}");
        assert_eq!(spec.controller_scope, scope, "{text}");
    }
}

#[test]
fn near_misses_stay_refused() {
    for text in [
        // Two observers would need one tally.
        "Whenever you play a card, draw a card. This ability triggers only once each turn.",
        // No commit point records a forage.
        "Whenever you forage, you gain 1 life.",
    ] {
        let rows = audit("Enchantment", text);
        assert!(!rows[0].admitted(), "{text}");
    }
    for text in [
        // The record holds the zone that a card was played from (rule 701.18).
        "Whenever you play a card from exile, you gain 1 life.",
        // The event names the land that was played.
        "Whenever an opponent plays a nonbasic land, you gain 1 life.",
    ] {
        assert!(audit("Enchantment", text)[0].admitted(), "{text}");
    }
}
