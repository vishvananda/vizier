//! Triggers on damage, discard and player action events (rules 120.1, 603.2c,
//! 701.9 and 701.43).
use crate::{
    PermanentType, PlayerAction, TargetObjectDomain, TargetSpecPredicate, TriggerControllerScope,
    TriggerEventKind, TriggerObservationCondition, TriggerSubject, ZoneChangeReasonFilter,
};
use vizier_content_magic::{
    DamageDealer, DamageKindFilter, DamageWatch, DamageWatchGrouping, DamagedPlayers,
};

fn compile(type_line: &str, text: &str) -> Result<crate::CompiledCard, Box<crate::CardCoverage>> {
    let mut card = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000e701",
        "name": "Event Observer",
        "layout": "normal",
        "mana_cost": "{2}{U}",
        "type_line": type_line,
        "oracle_text": text,
    });
    if type_line.starts_with("Creature") {
        card["power"] = serde_json::json!("2");
        card["toughness"] = serde_json::json!("2");
    }
    let source: crate::CardSource = serde_json::from_value(card).unwrap();
    let rules = crate::default_ruleset().unwrap();
    crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile(&source, &rules)
}

/// Lower one card, admit its catalog and return each damage watch.
fn watches(type_line: &str, text: &str) -> Vec<(DamageWatch, bool, bool)> {
    let card = compile(type_line, text).unwrap_or_else(|coverage| panic!("{text}: {coverage:?}"));
    let watches = card
        .abilities
        .iter()
        .filter_map(|ability| ability.spec.trigger.as_ref())
        .filter_map(|trigger| {
            let TriggerSubject::MatchingDamage(watch) = trigger.subject else {
                return None;
            };
            let source = matches!(
                trigger.object_filter,
                Some(TargetSpecPredicate::ObjectMatching { .. })
            );
            let damaged = matches!(
                trigger.observation_condition,
                Some(TriggerObservationCondition::DamagedPermanent(_))
            );
            Some((watch, source, damaged))
        })
        .collect();
    let rules = crate::default_ruleset().unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    watches
}

fn watch(
    grouping: DamageWatchGrouping,
    players: DamagedPlayers,
    permanents: bool,
    kind: DamageKindFilter,
    dealer: DamageDealer,
) -> DamageWatch {
    DamageWatch {
        grouping,
        players,
        permanents,
        kind,
        dealer,
        recorded: vizier_content_magic::DamageRecorded::Nothing,
    }
}

#[test]
fn combat_damage_to_anything_is_one_observation_for_each_source() {
    assert_eq!(
        watches(
            "Creature — Horror",
            "Whenever this creature deals combat damage, you gain 3 life.",
        ),
        [(
            watch(
                DamageWatchGrouping::EachSource,
                DamagedPlayers::Any,
                true,
                DamageKindFilter::Combat,
                DamageDealer::Permanent,
            ),
            true,
            false,
        )]
    );
}

#[test]
fn a_damaged_creature_is_tested_apart_from_the_source() {
    assert_eq!(
        watches(
            "Creature — Elf Archer",
            "Whenever an Archer you control deals damage to a creature, you may draw a card.",
        ),
        [(
            watch(
                DamageWatchGrouping::EachPair,
                DamagedPlayers::Excluded,
                true,
                DamageKindFilter::Any,
                DamageDealer::Permanent,
            ),
            true,
            true,
        )]
    );
}

#[test]
fn noncombat_damage_to_opponents_is_one_observation_for_the_event() {
    assert_eq!(
        watches(
            "Creature — Lizard Bard",
            "Whenever one or more opponents are dealt noncombat damage, creatures you control get +1/+0 until end of turn.",
        ),
        [(
            watch(
                DamageWatchGrouping::Batch,
                DamagedPlayers::Opponents,
                false,
                DamageKindFilter::Noncombat,
                DamageDealer::Object,
            ),
            false,
            false,
        )]
    );
}

#[test]
fn a_spell_source_is_a_watched_dealer() {
    assert_eq!(
        watches(
            "Creature — Minotaur Soldier",
            "Whenever an instant or sorcery spell you control deals damage, draw a card.",
        ),
        [(
            watch(
                DamageWatchGrouping::EachSource,
                DamagedPlayers::Any,
                true,
                DamageKindFilter::Any,
                DamageDealer::Spell,
            ),
            true,
            false,
        )]
    );
}

#[test]
fn damage_watch_near_misses_stay_refused() {
    for text in [
        // The observation retains no damaged object.
        "Whenever a source you control deals damage to a creature, destroy that creature.",
        // The amount condition does not retain the damaged object either.
        "Whenever a source you control deals 5 or more damage to a creature, destroy that creature.",
    ] {
        assert!(compile("Enchantment", text).is_err(), "{text}");
    }
}

#[test]
fn a_damage_watch_tests_the_amount_as_the_event_happens() {
    let text = "Whenever a source you control deals 5 or more damage to a player, draw a card.";
    let card = compile("Enchantment", text).unwrap_or_else(|coverage| panic!("{coverage:?}"));
    let trigger = card.abilities[0].spec.trigger.as_ref().expect("trigger");
    assert_eq!(trigger.event, TriggerEventKind::Damage);
    assert!(matches!(trigger.subject, TriggerSubject::MatchingDamage(_)));
    assert!(matches!(
        trigger.observation_condition,
        Some(TriggerObservationCondition::AtEvent { .. })
    ));
    assert_eq!(watches("Enchantment", text).len(), 1);
}

/// Lower one card, admit its catalog and return each discard observer.
fn discards(type_line: &str, text: &str) -> Vec<(TriggerSubject, bool)> {
    let card = compile(type_line, text).unwrap_or_else(|coverage| panic!("{text}: {coverage:?}"));
    let observers = card
        .abilities
        .iter()
        .filter_map(|ability| ability.spec.trigger.as_ref())
        .filter(|trigger| trigger.zone_change_reason == ZoneChangeReasonFilter::Discard)
        .map(|trigger| {
            let filtered = matches!(
                trigger.object_filter,
                Some(TargetSpecPredicate::ObjectMatching {
                    domain: TargetObjectDomain::Graveyard,
                    ..
                })
            );
            (trigger.subject, filtered)
        })
        .collect();
    let rules = crate::default_ruleset().unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    observers
}

#[test]
fn a_discarded_card_is_tested_by_the_shared_predicate() {
    for text in [
        "Whenever you discard a creature card, you gain 2 life.",
        "Whenever an opponent discards a noncreature, nonland card, draw a card.",
        "Whenever you discard an Island, Pirate, or Vehicle card, draw a card.",
    ] {
        assert_eq!(
            discards("Enchantment", text),
            [(TriggerSubject::Any, true)],
            "{text}"
        );
    }
}

#[test]
fn one_or_more_discarded_cards_are_one_group() {
    assert_eq!(
        discards(
            "Enchantment",
            "Whenever you discard one or more land cards, each opponent loses 2 life.",
        ),
        [(TriggerSubject::SimultaneousMatching, true)]
    );
    assert_eq!(
        discards(
            "Enchantment",
            "Whenever a player discards one or more cards, draw a card.",
        ),
        [(TriggerSubject::SimultaneousMatching, false)]
    );
}

#[test]
fn a_card_observes_its_own_discard() {
    assert_eq!(
        discards(
            "Creature — Skeleton",
            "When you discard this card, you gain 3 life.",
        ),
        [(TriggerSubject::Source, false)]
    );
}

/// "That player" is the one who discards, and the observer stores it for a
/// body that names it (rules 603.2 and 701.9).
#[test]
fn a_tested_discard_gives_the_body_its_player() {
    use vizier_content_magic::{EventRole, event_parameter};
    use vizier_rules::{ObjectPredicate, Operation, ProposalKind};
    let text = "Whenever an opponent discards a land card, that player loses 2 life.";
    assert_eq!(discards("Enchantment", text), [(TriggerSubject::Any, true)]);
    let card = compile("Enchantment", text).unwrap_or_else(|coverage| panic!("{coverage:?}"));
    let ability = &card.abilities[0];
    let trigger = ability.spec.trigger.as_ref().expect("trigger");
    assert_eq!(
        trigger.controller_scope,
        TriggerControllerScope::OpponentOfSourceController
    );
    let Some(TargetSpecPredicate::ObjectMatching {
        predicate, inputs, ..
    }) = &trigger.object_filter
    else {
        panic!("{trigger:?}")
    };
    assert_eq!(
        (predicate, inputs.is_empty()),
        (
            &ObjectPredicate::CardTypes(PermanentType::Land.runtime_bit()),
            true
        )
    );
    let program = &ability.program;
    let player = event_parameter(program, EventRole::Player).expect("the discarding player");
    assert_eq!(program.parameters, [player], "{program:?}");
    let changes: Vec<&Vec<vizier_rules::Register>> = program
        .operations
        .iter()
        .filter_map(|operation| {
            if let Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs,
            } = operation
            {
                Some(inputs)
            } else {
                None
            }
        })
        .collect();
    let [life] = changes.as_slice() else {
        panic!("{program:?}")
    };
    let [loser, amount] = life.as_slice() else {
        panic!("{program:?}")
    };
    assert_eq!(*loser, player, "{program:?}");
    assert!(
        program.operations.iter().any(|operation| matches!(
            operation,
            Operation::ConstInt { out, value: -2 } if out == amount
        )),
        "{program:?}"
    );
}

#[test]
fn discard_near_misses_stay_refused() {
    for text in [
        // No card prints this cause.
        "Whenever a spell or ability you control causes an opponent to discard a card, you gain 2 life.",
        // A grouped observer stores no player for the body.
        "Whenever an opponent discards one or more cards, that player loses 2 life.",
    ] {
        assert!(compile("Enchantment", text).is_err(), "{text}");
    }
}

#[test]
fn a_discard_that_an_opponent_causes_reads_the_resolving_controller() {
    let text = "Whenever a spell or ability an opponent controls causes you to discard a card, you gain 2 life.";
    let card = compile("Enchantment", text).unwrap_or_else(|coverage| panic!("{coverage:?}"));
    let trigger = card.abilities[0].spec.trigger.as_ref().expect("trigger");
    assert_eq!(trigger.zone_change_reason, ZoneChangeReasonFilter::Discard);
    assert_eq!(
        trigger.controller_scope,
        TriggerControllerScope::SourceController
    );
    assert_eq!(
        trigger.observation_condition,
        Some(TriggerObservationCondition::CausedByOpponent)
    );
    discards("Enchantment", text);
}

#[test]
fn an_exert_is_a_player_action_on_a_creature() {
    let text = "Whenever you exert a creature, draw a card.";
    let card = compile("Enchantment", text).unwrap_or_else(|coverage| panic!("{coverage:?}"));
    let trigger = card.abilities[0].spec.trigger.as_ref().expect("trigger");
    assert_eq!(
        trigger.event,
        TriggerEventKind::PlayerAction(PlayerAction::Exert)
    );
    assert_eq!(
        trigger.controller_scope,
        TriggerControllerScope::SourceController
    );
    assert_eq!(
        trigger.object_filter,
        Some(TargetSpecPredicate::PermanentTypes(vec![
            PermanentType::Creature
        ]))
    );
    let rules = crate::default_ruleset().unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn actions_without_one_committed_record_stay_refused() {
    for text in [
        "Whenever you forage, draw a card.",
        "Whenever you investigate, draw a card.",
    ] {
        assert!(compile("Enchantment", text).is_err(), "{text}");
    }
    // A mill has a record of each card that it moved (rule 701.17).
    let mill = "Whenever a player mills a nonland card, you gain 1 life.";
    compile("Enchantment", mill).unwrap();
}
