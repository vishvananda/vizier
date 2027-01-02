//! Filtered sources of combat damage to a player (rules 510.2 and 603.2c).
use crate::{TargetSpecPredicate, TriggerSubject};
use vizier_content_magic::{
    DamageDealer, DamageKindFilter, DamageWatch, DamageWatchGrouping, DamagedPlayers,
};

fn compile(text: &str) -> Result<crate::CompiledCard, Box<crate::CardCoverage>> {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000da01",
        "name": "Damage Observer",
        "layout": "normal",
        "mana_cost": "{2}{U}",
        "type_line": "Enchantment",
        "oracle_text": text,
    }))
    .unwrap();
    let rules = crate::default_ruleset().unwrap();
    crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile(&source, &rules)
}

/// Lower one observer and admit its catalog.
fn observed(text: &str, grouping: DamageWatchGrouping, players: DamagedPlayers) {
    let card = compile(text).unwrap_or_else(|coverage| panic!("{text}: {coverage:?}"));
    let trigger = card
        .abilities
        .iter()
        .find_map(|ability| ability.spec.trigger.as_ref())
        .unwrap();
    assert_eq!(
        trigger.subject,
        TriggerSubject::MatchingDamage(DamageWatch {
            grouping,
            players,
            permanents: false,
            kind: DamageKindFilter::Combat,
            dealer: DamageDealer::Permanent,
            recorded: vizier_content_magic::DamageRecorded::Nothing,
        }),
        "{text}"
    );
    assert!(
        matches!(
            trigger.object_filter,
            Some(TargetSpecPredicate::ObjectMatching { .. })
        ),
        "{text}"
    );
    let rules = crate::default_ruleset().unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn each_matching_source_is_its_own_observation() {
    observed(
        "Whenever a creature you control with a +1/+1 counter on it deals combat damage to a player, you may draw a card.",
        DamageWatchGrouping::EachPair,
        DamagedPlayers::Any,
    );
    observed(
        "Whenever a creature you control deals combat damage to an opponent, you may draw a card.",
        DamageWatchGrouping::EachPair,
        DamagedPlayers::Opponents,
    );
}

#[test]
fn several_matching_sources_are_one_observation_per_player() {
    observed(
        "Whenever one or more artifact creatures you control deal combat damage to a player, draw a card.",
        DamageWatchGrouping::EachRecipient,
        DamagedPlayers::Any,
    );
}

#[test]
fn a_condition_can_ask_about_the_one_damaged_player() {
    observed(
        "Whenever a creature you control with a +1/+1 counter on it deals combat damage to a player, if that player controls an artifact, draw a card.",
        DamageWatchGrouping::EachPair,
        DamagedPlayers::Any,
    );
    // One observation of several dealers keeps no one dealer for the condition.
    let text = "Whenever one or more creatures you control deal combat damage to a player, if that creature has flying, draw a card.";
    assert!(compile(text).is_err(), "{text}");
}

/// Rule 603.4. A condition that names nothing of the event needs no value of
/// it.
#[test]
fn a_condition_apart_from_the_event_is_tested() {
    observed(
        "Whenever a creature you control with a +1/+1 counter on it deals combat damage to a player, if you control an artifact, draw a card.",
        DamageWatchGrouping::EachPair,
        DamagedPlayers::Any,
    );
}

/// Rule 603.2h. The damage event admits a limit after the collector has read
/// all of its damage.
#[test]
fn a_grouped_damage_observer_takes_a_use_limit() {
    let text = "Whenever one or more artifact creatures you control deal combat damage to a player, draw a card. This ability triggers only once each turn.";
    observed(
        text,
        DamageWatchGrouping::EachRecipient,
        DamagedPlayers::Any,
    );
    let card = compile(text).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    // The two forms that the engine reads as a limit.
    let limited = catalog.abilities.iter().any(|ability| {
        ability
            .traits
            .contains(&vizier_content_magic::AbilityTrait::TriggerOnceEachTurn)
            || ability.trigger.as_ref().is_some_and(|trigger| {
                trigger.observation_condition
                    == Some(vizier_content_magic::TriggerObservationCondition::OnlyOnceEachTurn)
            })
    });
    assert!(limited, "{text}");
}
