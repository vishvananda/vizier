use super::{
    Lowering, TargetSpecPredicate, TriggerControllerScope, TriggerEventKind,
    TriggerObservationCondition, ir, lower_event,
};
use ir::{EventSpec, ObjectFilter, PlayerRef, PlayerSet, SpellEvent};

#[test]
fn ordinal_and_copy_share_the_enchanted_player_but_not_the_count() {
    let spell = |event| EventSpec::Spell {
        event,
        players: PlayerSet::One(PlayerRef::EnchantedBy(Box::new(ir::ObjectRef::Source))),
        spells: ObjectFilter::Any,
    };
    let later = EventSpec::NthEachTurn {
        event: Box::new(spell(SpellEvent::Cast)),
        count: ir::NthCount::PerPlayer,
        test: ir::NumberTest::Compare {
            comparison: ir::Comparison::NotEqual,
            value: ir::Expr::Constant(1),
        },
    };
    let copied = spell(SpellEvent::Copy);
    for events in [vec![later.clone(), copied.clone()], vec![copied, later]] {
        let trigger = lower_event(&mut Lowering::default(), &EventSpec::AnyOf(events)).unwrap();
        assert!(crate::oracle_node::event_player::supplied(&trigger));
        assert_eq!(trigger.alternatives.len(), 1);
        for spec in [&trigger.spec, &trigger.alternatives[0]] {
            assert_eq!(
                spec.controller_scope,
                TriggerControllerScope::AttachedController
            );
            assert!(spec.additional_events.is_empty());
            if spec.event == TriggerEventKind::SpellCopied {
                assert_eq!(spec.observation_condition, None);
                assert_eq!(spec.object_filter, Some(TargetSpecPredicate::Spell));
            } else {
                assert_eq!(spec.event, TriggerEventKind::SpellCast);
                assert_eq!(
                    spec.observation_condition,
                    Some(TriggerObservationCondition::SpellCastOrdinal(0))
                );
            }
        }
    }
}

#[test]
fn comparison_binds_the_prior_player_only_in_the_cast_description() {
    let comparison = |player, zone| {
        ObjectFilter::SharesNameWithAny(Box::new(ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Players {
                players: PlayerSet::One(player),
                zone,
            },
            kind: ir::ObjectKind::Card,
            filter: ObjectFilter::Any,
        }))
    };
    let prior = PlayerRef::Prior(ir::PriorPlayer::That);
    let here = comparison(prior.clone(), ir::EventZone::Graveyard);
    let spell = |event, spells| EventSpec::Spell {
        event,
        players: PlayerSet::OpponentsOf(PlayerRef::AbilityController),
        spells,
    };
    let cast = spell(SpellEvent::Cast, here.clone());
    let trigger = lower_event(&mut Lowering::default(), &cast).unwrap();
    assert_eq!(
        trigger.spec.observation_condition,
        Some(TriggerObservationCondition::SpellNameInCasterGraveyard)
    );
    assert!(lower_event(&mut Lowering::default(), &spell(SpellEvent::Copy, here)).is_err());
    for different in [
        comparison(prior, ir::EventZone::Hand),
        comparison(PlayerRef::AbilityController, ir::EventZone::Graveyard),
    ] {
        assert!(!crate::oracle_node::filter::shares_name_in_caster_graveyard(&different));
    }
}

#[test]
fn cast_name_observation_rejects_a_forged_copy_subscription() {
    use vizier_content_magic::{EventRole, event_parameter, validate_catalog};

    let source = crate::oracle_node::tests::probe_source(
        "Creature — Dragon",
        "Whenever an opponent casts a creature or planeswalker spell with the same name as a card in their graveyard, that player loses 10 life.",
    );
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, crate::oracle_node::CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = &card.abilities[0];
    let trigger = ability.spec.trigger.as_ref().unwrap();
    assert_eq!(
        trigger.controller_scope,
        TriggerControllerScope::OpponentOfSourceController
    );
    assert_eq!(
        trigger.object_filter,
        Some(TargetSpecPredicate::SpellCardTypes(vec![
            "Creature".into(),
            "Planeswalker".into(),
        ]))
    );
    assert!(event_parameter(&ability.program, EventRole::Player).is_some());
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let mut catalog = crate::build_catalog(vec![card], &linked).unwrap();
    validate_catalog(&catalog, &linked).unwrap();
    catalog.abilities[0]
        .trigger
        .as_mut()
        .unwrap()
        .additional_events
        .push(TriggerEventKind::SpellCopied);
    assert!(validate_catalog(&catalog, &linked).is_err());
}
