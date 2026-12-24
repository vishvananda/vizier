use super::*;
use crate::game::{
    effect_creation, life_paid_mana, prevention, source_counter, stored_integer, zone_move,
};
use crate::state::{
    EffectId, EffectKind, EffectState, RuleQueryEffect, RuleQueryKind, TurnIdRef, TypedValue,
};

pub(super) fn board() -> (MagicEngine, FlowAddress, ObjectId, ObjectId) {
    let mut engine = engine();
    let parent = engine.state.active_flow_address();
    let a = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SOLDIER);
    let b = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, APE);
    let a = move_card(&mut engine, a, ZoneKind::Battlefield);
    select_child(&mut engine);
    let b = move_card(&mut engine, b, ZoneKind::Battlefield);
    (engine, parent, a, b)
}

#[test]
fn retired_counter_sources_are_zero_only_in_their_own_game() {
    let unknown_tag = vizier_rules::CounterKind::ALL
        .iter()
        .map(|kind| kind.runtime_tag())
        .max()
        .expect("registered counter kinds")
        + 1;
    let (mut engine, parent, a, b) = board();
    let mut events = Vec::new();
    source_counter::change_target(
        engine.rules_query(),
        &TargetRef::Object(b),
        8,
        3,
        &mut events,
    )
    .unwrap();
    committed(&engine.commit(
        meta(&engine, PlayerId(1), 11),
        RulesSource::Rule(RuleTag(998)),
        events,
    ));
    move_card(&mut engine, a, ZoneKind::Graveyard);
    move_card(&mut engine, b, ZoneKind::Graveyard);
    let a_known = ObjectReference::LastKnown(known_id(&engine, a));
    let b_known = ObjectReference::LastKnown(known_id(&engine, b));
    assert_eq!(
        source_counter::ability_query_count(
            engine.rules_query(),
            &b_known,
            &TargetRef::Object(b),
            8,
        ),
        Some(3)
    );
    for (query, own, own_known, foreign, foreign_known) in [
        (
            RulesQuery::for_engine_flow(&engine, parent).unwrap(),
            a,
            &a_known,
            b,
            &b_known,
        ),
        (engine.rules_query(), b, &b_known, a, &a_known),
    ] {
        assert_eq!(
            source_counter::target_count(query, &TargetRef::Object(own), 1),
            None
        );
        assert_eq!(
            source_counter::ability_target_count(query, own_known, &TargetRef::Object(own), 1),
            Some(0)
        );
        assert_eq!(
            source_counter::ability_target_count(
                query,
                foreign_known,
                &TargetRef::Object(foreign),
                1
            ),
            None
        );
        assert_eq!(
            source_counter::ability_target_count(query, own_known, &TargetRef::Object(foreign), 1),
            None
        );
        assert_eq!(
            source_counter::ability_target_count(
                query,
                own_known,
                &TargetRef::Object(own),
                unknown_tag
            ),
            None
        );
    }
}

#[test]
fn ordinary_mutation_planners_ignore_foreign_and_stale_objects() {
    let (mut engine, parent, a, b) = board();
    let unused_effect = engine.state.effects().next_ids(1).unwrap()[0];
    for (query, own, foreign) in [
        (RulesQuery::for_engine_flow(&engine, parent).unwrap(), a, b),
        (engine.rules_query(), b, a),
    ] {
        for object in [foreign, ObjectId::from_parts(own.slot, own.generation + 1)] {
            let target = TargetRef::Object(object);
            let mut mutations = Vec::new();
            source_counter::change_target(query, &target, 1, 3, &mut mutations).unwrap();
            assert!(mutations.is_empty());
            assert_eq!(
                source_counter::pay_cost(
                    query,
                    object,
                    vizier_content_magic::SourceCounterCostDefinition {
                        counter: vizier_content_magic::CounterKind::PlusOnePlusOne,
                        count: 1
                    },
                    &mut mutations
                ),
                Err(crate::EngineFault::AbilityDefinition)
            );
            assert_eq!(
                stored_integer::mutation(query, &target, 0, 7, RulesSource::Rule(RuleTag(998))),
                Err(crate::EngineFault::InvalidResolutionEffect)
            );
            assert_eq!(
                stored_integer::effect_mutation(
                    query,
                    &target,
                    0,
                    7,
                    RulesSource::Rule(RuleTag(998))
                ),
                Ok(None)
            );
            assert_eq!(
                stored_integer::spell_mutation(query, &target, 0, 7, own),
                Ok(None)
            );
            assert_eq!(query.damage_recipient(&target, 3), Ok(None));
            assert_eq!(crate::game::sacrifice::request(query, &target), Ok(None));
            let graveyard = query.location(ZoneKind::Graveyard, Some(PlayerId(1)));
            assert_eq!(
                zone_move::plan(query, &target, graveyard, PlayerId(1)),
                Ok(None)
            );
            assert_eq!(
                zone_move::to_graveyard(query, object, PlayerId(1)),
                Err(crate::EngineFault::SpellOwner)
            );
            assert_eq!(
                zone_move::spell_after_stack(query, object, PlayerId(1)),
                Err(crate::EngineFault::StackObject)
            );
            assert_eq!(
                prevention::shield_event(
                    query,
                    unused_effect,
                    own,
                    PlayerId(1),
                    crate::game::query::CORE_SPELL_PROGRAM,
                    &target,
                    3
                ),
                Err(crate::EngineFault::Characteristics)
            );
        }
        let own = TargetRef::Object(own);
        assert!(
            stored_integer::effect_mutation(query, &own, 0, 7, RulesSource::Rule(RuleTag(998)))
                .unwrap()
                .is_some()
        );
        assert!(query.damage_recipient(&own, 3).unwrap().is_some());
        let sacrifice = crate::game::sacrifice::request(query, &own)
            .unwrap()
            .unwrap();
        let planned = zone_move::plan(
            query,
            &own,
            query.location(ZoneKind::Graveyard, Some(PlayerId(1))),
            PlayerId(1),
        )
        .unwrap()
        .unwrap();
        assert_eq!(sacrifice.reason, crate::state::ZoneMoveReason::Sacrifice);
        assert_ne!(sacrifice, planned);
    }
    let ObjectRole::Permanent(permanent) = &mut engine.state.objects_mut().get_mut(b).unwrap().role
    else {
        panic!("permanent")
    };
    permanent.phased_out = true;
    let query = engine.rules_query();
    let target = TargetRef::Object(b);
    assert_eq!(query.damage_recipient(&target, 3), Ok(None));
    assert_eq!(crate::game::sacrifice::request(query, &target), Ok(None));
    let mut mutations = Vec::new();
    source_counter::change_target(query, &target, 1, 3, &mut mutations).unwrap();
    assert!(mutations.is_empty());
    assert_eq!(
        stored_integer::effect_mutation(query, &target, 0, 7, RulesSource::Rule(RuleTag(998))),
        Ok(None)
    );
}

#[test]
fn scoped_planners_preserve_parent_and_child_events_in_both_execution_modes() {
    crate::game::core_action_life_drain::tests::drain_uses_opponents_and_prior_totals_without_clamping_negative_life();
    crate::game::trigger_life::tests::assert_ordered_life_changes();
    let (base, parent, a, b) = board();
    let initial = base.state.clone();
    let mut results = Vec::new();
    for mode in [ExecutionMode::Checked, ExecutionMode::Production] {
        let mut engine = base.clone();
        engine.set_execution_mode(mode);
        let mut events = Vec::new();
        for (query, object, amount) in [
            (RulesQuery::for_engine_flow(&engine, parent).unwrap(), a, 3),
            (engine.rules_query(), b, 7),
        ] {
            source_counter::change_target(
                query,
                &TargetRef::Object(object),
                1,
                amount,
                &mut events,
            )
            .unwrap();
            events.push(
                stored_integer::mutation(
                    query,
                    &TargetRef::Object(object),
                    0,
                    amount,
                    RulesSource::Object(ObjectReference::Live(object)),
                )
                .unwrap(),
            );
            // Preserve separate loss/gain events and chain repeated changes
            // independently for the same player identity in each game.
            for delta in [-2, 2, amount] {
                crate::game::trigger_effect::push_life_change(
                    query,
                    &mut events,
                    PlayerId(1),
                    delta,
                )
                .unwrap();
            }
        }
        committed(&engine.commit(
            meta(&engine, PlayerId(1), 10),
            RulesSource::Rule(RuleTag(998)),
            events,
        ));
        for (query, object, amount) in [
            (RulesQuery::for_engine_flow(&engine, parent).unwrap(), a, 3),
            (engine.rules_query(), b, 7),
        ] {
            assert_eq!(
                source_counter::target_count(query, &TargetRef::Object(object), 1),
                Some(amount)
            );
            assert_eq!(
                stored_integer::current(query, &ObjectReference::Live(object), 0, 0),
                Some(amount)
            );
            assert_eq!(query.player(PlayerId(1)).unwrap().life.get(), 20 + amount);
        }
        let replayed = MagicEngine::production_replay(initial.clone(), engine.batches()).unwrap();
        assert_eq!(replayed, engine.state);
        assert_eq!(replayed.canonical_hash(), engine.state.canonical_hash());
        results.push((engine.state, engine.batches));
    }
    assert_eq!(results[0], results[1]);
}

fn permission_event(
    query: RulesQuery<'_>,
    id: EffectId,
    source: ObjectId,
    kind: u8,
) -> MagicEventKind {
    let (rule, captured) = match kind {
        0 => (
            prevention::PREVENTION_PAYMENT_ACTION_RULE,
            vec![
                TypedValue::Player(PlayerId(1)),
                TypedValue::Integer(1.into()),
                TypedValue::Integer(3.into()),
            ],
        ),
        1 => (
            life_paid_mana::LIFE_PAID_MANA_ACTION_RULE,
            vec![
                TypedValue::Integer(1.into()),
                TypedValue::Integer(3.into()),
                TypedValue::Integer(1.into()),
            ],
        ),
        _ => panic!("permission fixture"),
    };
    MagicEventKind::EffectCreated(Box::new(EffectState {
        id,
        game: query.address().game,
        flow: Some(query.address().flow),
        source: RulesSource::Object(ObjectReference::Live(source)),
        controller: Some(PlayerId(1)),
        created_at: query.next_timestamp(),
        duration: effect_creation::effect_duration(
            query,
            vizier_rules::DurationKind::UntilEndOfTurn,
            &ObjectReference::Live(source),
            PlayerId(1),
        ),
        program: crate::game::query::CORE_SPELL_PROGRAM,
        kind: EffectKind::Query(RuleQueryEffect {
            kind: RuleQueryKind::Permission,
            query: rule,
            predicate: None,
            priority: 0,
        }),
        captured,
    }))
}

#[test]
fn child_special_actions_reject_parent_permissions_and_delayed_effects() {
    let (mut engine, parent, a, b) = board();
    let ids = engine.state.effects().next_ids(6).unwrap();
    let mut events = Vec::new();
    for (query, source, offset) in [
        (RulesQuery::for_engine_flow(&engine, parent).unwrap(), a, 0),
        (engine.rules_query(), b, 3),
    ] {
        for kind in 0..2 {
            events.push(permission_event(
                query,
                ids[offset + usize::from(kind)],
                source,
                kind,
            ));
        }
        let definition = query.pack.id_for_oracle(BLESSING).unwrap();
        events.push(crate::game::schedule::effect_event(
            query,
            ids[offset + 2],
            crate::game::schedule::DelayedTriggerSpec {
                source: ObjectReference::Live(source),
                controller: PlayerId(1),
                program: crate::game::query::CORE_SPELL_PROGRAM,
                ability: query.pack.abilities(definition)[0].id,
                event_kind: RuleTag(603_007),
                captured: vec![TypedValue::Player(PlayerId(1))],
                cancellation_cost: Some(1.into()),
                duration: Duration::Permanent,
            },
        ));
    }
    committed(&engine.commit(
        meta(&engine, PlayerId(1), 10),
        RulesSource::Rule(RuleTag(998)),
        events,
    ));
    let initial = engine.state.clone();
    let batches = engine.batches.clone();
    for (own, foreign) in ids[3..].iter().zip(&ids[..3]) {
        let query = engine.rules_query();
        assert!(query.effect(*own).is_some());
        assert!(query.effect(*foreign).is_none());
        assert!(prevention::payment_permission(query, *foreign).is_none());
        assert!(life_paid_mana::permission(query, *foreign).is_none());
        assert!(crate::game::effect_action::payment_permission(query, *foreign).is_none());
        assert!(
            life_paid_mana::permission(query, *own).is_some()
                || crate::game::effect_action::payment_permission(query, *own).is_some()
        );
        let parent_query = RulesQuery::for_engine_flow(&engine, parent).unwrap();
        assert!(
            life_paid_mana::permission(parent_query, *foreign).is_some()
                || crate::game::effect_action::payment_permission(parent_query, *foreign).is_some()
        );
        assert_eq!(
            engine.submit(
                meta(&engine, PlayerId(1), u64::from(foreign.slot) + 20),
                MagicCommand::TakeSpecialAction { effect: *foreign }
            ),
            MagicOutcome::Rejected(CommandRejection::UnknownAbility)
        );
        assert_eq!(engine.state, initial);
        assert_eq!(engine.batches, batches);
    }
    assert_eq!(
        life_paid_mana::payment_sources(engine.rules_query(), PlayerId(1), &[ids[1]]),
        Vec::new()
    );
    assert_eq!(
        life_paid_mana::payment_sources(engine.rules_query(), PlayerId(1), &[]),
        vec![ids[4]]
    );
}

#[test]
fn effect_durations_and_restrictions_use_the_explicit_game() {
    let (mut engine, parent, a, b) = board();
    let query = engine.rules_query();
    let child = query.address();
    let turn = query.active_flow().turn.turn;
    let duration = |address: FlowAddress| {
        Duration::UntilEndOfTurn(TurnIdRef {
            game: address.game,
            flow: address.flow,
            turn,
        })
    };
    let parent_query = RulesQuery::for_engine_flow(&engine, parent).unwrap();
    assert!(parent_query.duration_active(&duration(parent)));
    assert!(!query.duration_active(&duration(parent)));
    assert!(!parent_query.duration_active(&duration(child)));
    assert!(query.duration_active(&duration(child)));
    assert!(!query.duration_active(&Duration::WhileSource(ObjectReference::Live(a))));
    assert!(query.duration_active(&Duration::WhileSource(ObjectReference::Live(b))));
    let ids = engine.state.effects().next_ids(2).unwrap();
    let events = [
        crate::game::unblockable::effect(
            parent_query,
            ids[0],
            &ObjectReference::Live(a),
            PlayerId(1),
            crate::game::query::CORE_SPELL_PROGRAM,
            a,
        ),
        crate::game::unblockable::effect(
            query,
            ids[1],
            &ObjectReference::Live(b),
            PlayerId(1),
            crate::game::query::CORE_SPELL_PROGRAM,
            b,
        ),
    ];
    committed(&engine.commit(
        meta(&engine, PlayerId(1), 10),
        RulesSource::Rule(RuleTag(998)),
        events.into(),
    ));
    let query = engine.rules_query();
    let parent_query = RulesQuery::for_engine_flow(&engine, parent).unwrap();
    assert_eq!(
        query.effects().map(|(id, _)| id).collect::<Vec<_>>(),
        vec![ids[1]]
    );
    assert_eq!(
        parent_query.effects().map(|(id, _)| id).collect::<Vec<_>>(),
        vec![ids[0]]
    );
    assert!(crate::game::unblockable::cant_be_blocked(query, b));
    assert!(!crate::game::unblockable::cant_be_blocked(query, a));
    assert!(crate::game::unblockable::cant_be_blocked(parent_query, a));
    assert!(!crate::game::unblockable::cant_be_blocked(parent_query, b));
}
