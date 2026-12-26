use super::*;
use crate::game::prevention::{self, DamageResolution};
use crate::game::{destruction_replacement, regeneration, schedule};
use crate::state::{
    DamageEvent, DamageRecipient, DamageSourceAssignment, Duration, EffectId, TurnId, TypedValue,
};

fn damage(source: ObjectReference, recipient: DamageRecipient) -> DamageEvent {
    DamageEvent {
        results: Vec::new(),
        assignments: vec![DamageSourceAssignment {
            source,
            combat: false,
            deathtouch: false,
            infect: None,
            recipients: vec![recipient],
            exceptions: crate::state::DamageExceptions::default(),
        }],
        prevention: Vec::new(),
    }
}

fn player_damage(source: ObjectId, address: FlowAddress) -> DamageEvent {
    damage(
        ObjectReference::Live(source),
        DamageRecipient::Player {
            game: address.game,
            player: PlayerId(1),
            amount: 3.into(),
        },
    )
}

#[test]
fn prevention_resolution_preserves_independent_game_shields_and_replay() {
    let (mut base, parent, a, b) = effects::board();
    let ids = base.state.effects().next_ids(2).unwrap();
    let shields = [
        (
            RulesQuery::for_engine_flow(&base, parent).unwrap(),
            a,
            ids[0],
            2,
        ),
        (base.rules_query(), b, ids[1], 5),
    ]
    .into_iter()
    .map(|(query, source, id, amount)| {
        prevention::shield_event(
            query,
            id,
            source,
            PlayerId(1),
            crate::game::query::CORE_SPELL_PROGRAM,
            &TargetRef::Player(PlayerId(1)),
            amount,
        )
        .unwrap()
    })
    .collect();
    committed(&base.commit(
        meta(&base, PlayerId(1), 10),
        RulesSource::Rule(RuleTag(998)),
        shields,
    ));
    reset_history(&mut base);
    let initial = base.state.clone();
    let mut results = Vec::new();
    for mode in [ExecutionMode::Checked, ExecutionMode::Production] {
        let mut engine = base.clone();
        engine.set_execution_mode(mode);
        let mut events = Vec::new();
        for (query, source, shield) in [
            (
                RulesQuery::for_engine_flow(&engine, parent).unwrap(),
                a,
                ids[0],
            ),
            (engine.rules_query(), b, ids[1]),
        ] {
            let DamageResolution::Complete { damage, mutations } = query
                .damage_after_prevention(player_damage(source, query.address()), &[])
                .unwrap()
            else {
                panic!("one local shield requires no ordering choice");
            };
            let damage = damage.unwrap();
            let mut consumed_shields = damage
                .prevention
                .iter()
                .filter_map(crate::state::DamagePrevention::shield);
            let consumption = consumed_shields.next().expect("shield consumption");
            assert_eq!(consumption.effect, shield);
            let consumed_amount = consumption.prevented;
            assert!(consumed_shields.next().is_none());
            let [_, crate::state::DamagePrevention::Receipt(receipt)] =
                damage.prevention.as_slice()
            else {
                panic!("shield consumption and one observed reduction");
            };
            assert_eq!(receipt.amount(), consumed_amount);
            events.extend(mutations);
            events.push(MagicEventKind::DamageDealt(damage));
        }
        committed(&engine.commit(
            meta(&engine, PlayerId(1), 11),
            RulesSource::Rule(RuleTag(998)),
            events,
        ));
        let parent_query = RulesQuery::for_engine_flow(&engine, parent).unwrap();
        assert_eq!(parent_query.player(PlayerId(1)).unwrap().life.get(), 19);
        assert!(parent_query.effect(ids[0]).is_none());
        assert_eq!(
            engine.rules_query().player(PlayerId(1)).unwrap().life.get(),
            20
        );
        let EffectKind::Prevention(remaining) = &engine.rules_query().effect(ids[1]).unwrap().kind
        else {
            panic!("shield");
        };
        assert_eq!(remaining.shield.get(), 2);
        let replayed = MagicEngine::production_replay(initial.clone(), engine.batches()).unwrap();
        assert_eq!(replayed, engine.state);
        assert_eq!(replayed.canonical_hash(), engine.state.canonical_hash());
        results.push((engine.state, engine.batches));
    }
    assert_eq!(results[0], results[1]);
}

#[test]
fn prevention_rejects_foreign_sources_and_recipients_before_matching() {
    let (mut engine, parent, a, b) = effects::board();
    let parent_known = engine
        .state
        .last_known
        .iter()
        .find_map(|(id, known)| (known.game == parent.game).then_some(id))
        .unwrap();
    let child = engine.state.active_flow_address();
    let recipient = DamageRecipient::Player {
        game: child.game,
        player: PlayerId(1),
        amount: 3.into(),
    };
    for source in [
        ObjectReference::Live(a),
        ObjectReference::LastKnown(parent_known),
        ObjectReference::Live(ObjectId::from_parts(b.slot, b.generation + 1)),
    ] {
        assert_eq!(
            engine.damage_after_prevention(damage(source, recipient)),
            Err(crate::EngineFault::Characteristics)
        );
    }
    for recipient in [
        DamageRecipient::Player {
            game: parent.game,
            player: PlayerId(1),
            amount: 3.into(),
        },
        DamageRecipient::Object {
            object: a,
            amount: 3.into(),
        },
        DamageRecipient::Object {
            object: ObjectId::from_parts(b.slot, b.generation + 1),
            amount: 3.into(),
        },
    ] {
        assert_eq!(
            engine.damage_after_prevention(damage(ObjectReference::Live(b), recipient)),
            Err(crate::EngineFault::ProgramEvaluation)
        );
    }
    let graveyard_source = move_card(&mut engine, b, ZoneKind::Graveyard);
    let child_known = known_id(&engine, b);
    for source in [
        ObjectReference::Live(graveyard_source),
        ObjectReference::LastKnown(child_known),
    ] {
        let proposal = damage(source, recipient);
        assert_eq!(
            engine.damage_after_prevention(proposal.clone()),
            Ok(DamageResolution::Complete {
                damage: Some(proposal),
                mutations: Vec::new()
            })
        );
    }
    crate::game::prevention::assert_source_combat_prevention_matches_source_not_recipient();
    assert_eq!(engine.state.active_flow_address(), child);
}

fn transition(step: crate::state::StepKind) -> crate::game::boundary::BoundaryTransition {
    crate::game::boundary::BoundaryTransition {
        occurrences: smallvec::smallvec![crate::game::boundary::BoundaryOccurrence {
            edge: crate::game::boundary::BoundaryEdge::Start,
            part: crate::state::ScheduledPart::Step(step),
            turn: TurnId(1),
            active_player: Some(PlayerId(1)),
        }],
    }
}

fn delayed(
    query: RulesQuery<'_>,
    id: EffectId,
    source: ObjectId,
    recurring: bool,
) -> MagicEventKind {
    let definition = query.pack.id_for_oracle(BOLT).unwrap();
    schedule::effect_event(
        query,
        id,
        schedule::DelayedTriggerSpec {
            source: ObjectReference::Live(source),
            controller: PlayerId(1),
            program: crate::game::query::CORE_SPELL_PROGRAM,
            ability: query.pack.abilities(definition)[0].id,
            event_kind: if recurring {
                crate::game::marked_land::COUNTER_CLEANUP_UPKEEP
            } else {
                RuleTag(603_007)
            },
            captured: if recurring {
                vec![
                    TypedValue::Integer(
                        vizier_content_magic::CounterKind::Mire.runtime_tag().into(),
                    ),
                    TypedValue::Object(ObjectReference::Live(source)),
                ]
            } else {
                vec![TypedValue::Object(ObjectReference::Live(source))]
            },
            cancellation_cost: None,
            duration: Duration::Permanent,
        },
    )
}

#[test]
fn scheduled_observation_and_allocation_preserve_the_requested_game() {
    let (mut engine, parent, a, b) = effects::board();
    let child = engine.state.active_flow_address();
    let ids = engine.state.effects().next_ids(4).unwrap();
    let events = [
        (RulesQuery::for_engine_flow(&engine, parent).unwrap(), a, 0),
        (engine.rules_query(), b, 2),
    ]
    .into_iter()
    .flat_map(|(query, source, offset)| {
        [
            delayed(query, ids[offset], source, false),
            delayed(query, ids[offset + 1], source, true),
        ]
    })
    .collect();
    committed(&engine.commit(
        meta(&engine, PlayerId(1), 10),
        RulesSource::Rule(RuleTag(998)),
        events,
    ));
    let mut observations = Vec::new();
    let mut removals = Vec::new();
    for (query, source, once) in [
        (
            RulesQuery::for_engine_flow(&engine, parent).unwrap(),
            a,
            ids[0],
        ),
        (engine.rules_query(), b, ids[2]),
    ] {
        let plan = schedule::plan_boundary(
            query,
            &transition(crate::state::StepKind::End),
            engine.state.next_event,
        )
        .unwrap();
        assert_eq!(plan.observed.len(), 1);
        assert_eq!(plan.observed[0].address, query.address());
        assert_eq!(plan.observed[0].source, ObjectReference::Live(source));
        assert!(
            matches!(plan.removals.as_slice(), [MagicEventKind::EffectRemoved { effect, .. }] if *effect == once)
        );
        observations.extend(plan.observed);
        removals.extend(plan.removals);
        let mut recurring = Vec::new();
        schedule::collect_boundary_triggers(
            query,
            &transition(crate::state::StepKind::Upkeep),
            engine.state.next_event,
            &mut recurring,
        )
        .unwrap();
        assert_eq!(recurring.len(), 1);
        assert_eq!(recurring[0].address, query.address());
        assert_eq!(
            recurring[0].captured,
            vec![
                TypedValue::Integer(vizier_content_magic::CounterKind::Mire.runtime_tag().into()),
                TypedValue::Object(ObjectReference::Live(source)),
            ]
        );
    }
    let mut events = crate::game::triggers::enqueue_triggers(&engine.state, observations).unwrap();
    let allocated = events
        .iter()
        .map(|event| {
            let MagicEventKind::PendingTriggersChanged { game, after, .. } = event else {
                panic!("trigger queue event");
            };
            assert_eq!(after.len(), 1);
            (*game, after[0].id)
        })
        .collect::<Vec<_>>();
    assert_eq!(allocated.len(), 2);
    assert_ne!(allocated[0].1, allocated[1].1);
    let child_trigger = allocated
        .iter()
        .find(|(game, _)| *game == child.game)
        .unwrap()
        .1;
    events.extend(removals);
    committed(&engine.commit(
        meta(&engine, PlayerId(1), 11),
        RulesSource::Rule(RuleTag(998)),
        events,
    ));
    let parent_query = RulesQuery::for_engine_flow(&engine, parent).unwrap();
    let child_query = engine.rules_query();
    assert_eq!(parent_query.active_flow().pending_triggers.len(), 1);
    assert!(child_query.active_flow().pending_triggers.is_empty());
    let child_stack = child_query.objects_in(child_query.location(ZoneKind::Stack, None));
    assert_eq!(child_stack.len(), 1);
    let ObjectRole::StackAbility(ability) = &child_query.object(child_stack[0]).unwrap().role
    else {
        panic!("placed child trigger");
    };
    assert_eq!(
        ability.kind,
        crate::state::StackAbilityKind::Triggered {
            trigger: child_trigger
        }
    );
    assert_ne!(
        parent_query.active_flow().pending_triggers[0].id,
        child_trigger
    );
    assert!(parent_query.effect(ids[1]).is_some());
    assert!(child_query.effect(ids[3]).is_some());
    let ObjectRole::Permanent(permanent) = &mut engine.state.objects_mut().get_mut(b).unwrap().role
    else {
        panic!("permanent");
    };
    permanent.phased_out = true;
    let mut observed = Vec::new();
    schedule::collect_boundary_triggers(
        engine.rules_query(),
        &transition(crate::state::StepKind::Upkeep),
        engine.state.next_event,
        &mut observed,
    )
    .unwrap();
    // The recurring upkeep still triggers, but its explicit empty list
    // must contain neither the phased-out child nor the live parent.
    assert_eq!(observed.len(), 1);
    assert_eq!(observed[0].address, child);
    assert_eq!(
        observed[0].captured,
        vec![
            TypedValue::Integer(vizier_content_magic::CounterKind::Mire.runtime_tag().into()),
            TypedValue::Integer(0.into()),
        ]
    );
    assert_eq!(engine.state.active_flow_address(), child);
}

#[test]
fn destruction_and_regeneration_exclude_parent_targets_and_phased_out_objects() {
    crate::game::umbra_armor_tests::assertions();
    let (mut engine, parent, a, b) = effects::board();
    let ids = engine.state.effects().next_ids(2).unwrap();
    let events = [
        (
            RulesQuery::for_engine_flow(&engine, parent).unwrap(),
            a,
            ids[0],
        ),
        (engine.rules_query(), b, ids[1]),
    ]
    .into_iter()
    .map(|(query, source, id)| {
        regeneration::shield_event(
            query,
            id,
            &ObjectReference::Live(source),
            PlayerId(1),
            crate::game::query::CORE_SPELL_PROGRAM,
            source,
        )
    })
    .collect();
    committed(&engine.commit(
        meta(&engine, PlayerId(1), 10),
        RulesSource::Rule(RuleTag(998)),
        events,
    ));
    for (query, own, foreign, shield, foreign_shield) in [
        (
            RulesQuery::for_engine_flow(&engine, parent).unwrap(),
            a,
            b,
            ids[0],
            ids[1],
        ),
        (engine.rules_query(), b, a, ids[1], ids[0]),
    ] {
        assert!(
            regeneration::replacement_mutations(
                query,
                foreign,
                shield,
                &mut regeneration::CombatProgress::new(),
            )
            .is_none()
        );
        assert!(
            regeneration::replacement_mutations(
                query,
                own,
                foreign_shield,
                &mut regeneration::CombatProgress::new(),
            )
            .is_none()
        );
        assert!(destruction_replacement::remove_damage_mutations(query, foreign).is_none());
        let mutations = regeneration::replacement_mutations(
            query,
            own,
            shield,
            &mut regeneration::CombatProgress::new(),
        )
        .unwrap();
        assert!(
            matches!(&mutations[0], MagicEventKind::EffectRemoved { effect, .. } if *effect == shield)
        );
    }
    let foreign = engine
        .destruction_plan(
            crate::game::evaluator::DestroySelection::Target(TargetRef::Object(a)),
            true,
        )
        .unwrap();
    assert!(foreign.mutations.is_empty() && foreign.requests.is_empty());
    assert_eq!(engine.counter_request(&TargetRef::Object(a)), Ok(None));
    let ObjectRole::Permanent(permanent) = &mut engine.state.objects_mut().get_mut(b).unwrap().role
    else {
        panic!("permanent");
    };
    permanent.phased_out = true;
    assert!(
        regeneration::replacement_mutations(
            engine.rules_query(),
            b,
            ids[1],
            &mut regeneration::CombatProgress::new(),
        )
        .is_none()
    );
    let own = engine
        .destruction_plan(
            crate::game::evaluator::DestroySelection::Target(TargetRef::Object(b)),
            true,
        )
        .unwrap();
    assert!(own.mutations.is_empty() && own.requests.is_empty());
}
