use super::*;
use crate::{ObjectGroupChoiceKind, PendingObjectGroupDecision};

const ORACLE: &str = "00000000-0000-4000-8000-000000000954";
const SOURCE: &str = include_str!("../../../../fixtures/cards/object-payment-quantity.jsonl");

pub(in crate::game) fn pending() -> (MagicEngine, ObjectId, u64, PendingObjectGroupDecision) {
    pending_with_setup(SOURCE, |_, _, _| {})
}

fn pending_with_setup(
    source_text: &str,
    setup: impl FnOnce(&mut MagicEngine, ObjectId, &mut u64),
) -> (MagicEngine, ObjectId, u64, PendingObjectGroupDecision) {
    pending_in_context(source_text, false, setup)
}

fn pending_in_context(
    source_text: &str,
    child: bool,
    setup: impl FnOnce(&mut MagicEngine, ObjectId, &mut u64),
) -> (MagicEngine, ObjectId, u64, PendingObjectGroupDecision) {
    let pack = CardPack::from_json_lines(source_text).expect("object cost pack");
    pending_with_pack(pack, child, setup)
}

fn pending_with_pack(
    pack: CardPack,
    child: bool,
    setup: impl FnOnce(&mut MagicEngine, ObjectId, &mut u64),
) -> (MagicEngine, ObjectId, u64, PendingObjectGroupDecision) {
    let card = pack.id_for_oracle(ORACLE).expect("source");
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"object-payment--"),
        [94; 32],
        pack,
        [(PlayerId(1), vec![card; 24]), (PlayerId(2), vec![card; 24])],
        1,
    )
    .expect("engine");
    if child {
        enter_child(&mut engine);
    }
    let mut command = 1;
    let spell = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, ORACLE);
    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::CastSpell { object: spell },
    );
    pass(&mut engine, PlayerId(1), &mut command);
    pass(&mut engine, PlayerId(2), &mut command);
    let source = object_in(&engine, None, ZoneKind::Battlefield, ORACLE);
    for _ in 0..2 {
        submit(
            &mut engine,
            PlayerId(1),
            &mut command,
            MagicCommand::ActivateAbility {
                activation: crate::AbilityActivation {
                    source,
                    ability_ordinal: 0,
                },
            },
        );
        pass(&mut engine, PlayerId(1), &mut command);
        pass(&mut engine, PlayerId(2), &mut command);
    }
    super::resolution_number::advance_to_upkeep(&mut engine, &mut command);
    setup(&mut engine, source, &mut command);
    pass(&mut engine, PlayerId(1), &mut command);
    let outcome = engine.submit(
        meta(&engine, PlayerId(2), command),
        MagicCommand::PassPriority,
    );
    let MagicOutcome::SuspendedObjectGroup(choice) = outcome else {
        panic!("object cost: {outcome:?}");
    };
    (engine, source, command, choice)
}

fn enter_child(engine: &mut MagicEngine) {
    let mut cards = Vec::new();
    for player in [PlayerId(1), PlayerId(2)] {
        for zone in [ZoneKind::Hand, ZoneKind::Library] {
            cards.extend(
                engine
                    .objects_in(engine.location(zone, Some(player)))
                    .iter()
                    .map(|object| (*object, zone)),
            );
        }
    }
    super::instance_isolation::select_child(engine);
    for (object, zone) in cards {
        super::instance_isolation::move_card(engine, object, zone);
    }
}

#[test]
fn child_object_payments_query_and_resume_only_the_selected_game() {
    let (mut engine, source, command, choice) = pending_in_context(SOURCE, true, |_, _, _| {});
    let parent = engine.state.root_instance().clone();
    let initial = engine.state.clone();
    let child = engine.state.active_flow_address();
    let parent_query = super::super::query::RulesQuery::for_engine_flow(
        &engine,
        crate::state::FlowAddress {
            game: parent.id,
            flow: parent.flows.iter().next().unwrap().0,
        },
    )
    .unwrap();
    let stack = choice.source.expect("child cost ability");
    assert!(
        super::super::resolution_object_payment::current_choice(parent_query, stack).is_none(),
        "a child ability cannot solicit a payment in its parent"
    );
    let (_, own_choice) =
        super::super::resolution_object_payment::current_choice(engine.rules_query(), stack)
            .unwrap();
    assert_eq!(own_choice.candidates, choice.candidates);
    assert_eq!(engine.state.active_flow_address(), child);
    assert_eq!(engine.state, initial);
    let mut restored =
        MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
            .expect("restore child cost");
    let answer = MagicCommand::ChooseObjectGroup {
        decision_id: choice.id,
        decision_revision: choice.expected_revision,
        objects: choice.candidates.clone(),
    };
    let meta = meta(&engine, PlayerId(1), command);
    let outcome = engine.submit(meta, answer.clone());
    committed(&outcome);
    assert_eq!(restored.submit(meta, answer.clone()), outcome);
    assert!(engine.submit_tracked(meta, answer).replayed);
    assert_eq!(
        engine.serialization_record(),
        restored.serialization_record()
    );
    assert_eq!(engine.state.root_instance(), &parent);
    assert_eq!(engine.state.active_flow_address(), child);
    assert!(
        choice
            .candidates
            .iter()
            .all(|object| !engine.state.objects().contains(*object))
    );
    assert_eq!(
        engine
            .state
            .active_object(source)
            .unwrap()
            .counters
            .get(&super::super::PLUS_ONE_PLUS_ONE_COUNTER),
        Some(&2_i64.into())
    );
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
            .expect("child cost replay"),
        engine.state
    );
}

#[test]
fn object_payment_zero_is_paid_and_can_run_a_fixed_reward() {
    use vizier_rules::{Operation, ProposalKind, ValueType};
    crate::game::additional_cost::evidence::activation_tests::activation_validates_and_exiles_evidence_before_resolution_and_replays_payment();
    crate::game::additional_cost::evidence::activation_tests::characteristic_reward_modifies_the_activator_instead_of_its_exiled_evidence();
    crate::game::additional_cost::evidence::activation_tests::granted_static_ability_updates_other_objects_after_their_memo_was_warmed();
    crate::game::additional_cost::evidence::tests::threshold_counts_distinct_targets_and_rejects_invalid_evidence_without_mutation();
    crate::game::collect_evidence::tests::alternative_cost_survives_a_later_modal_announcement();
    crate::game::collect_evidence::tests::threshold_selection_checks_total_zone_duplicates_and_x_zero();
    crate::game::collect_evidence::tests::ward_payment_resume_rejects_underpayment_and_replays_a_valid_subset();
    crate::game::collect_evidence::tests::collecting_two_cards_triggers_once_for_the_collecting_player_and_replays();
    // A fixed reward distinguishes paying zero from declining. Keep the
    // actual token payment and replace only the quantity in its program.
    let original = crate::game::test_support::node_fixture_pack(SOURCE);
    let definition = original.id_for_oracle(ORACLE).unwrap();
    let ability = original
        .abilities(definition)
        .into_iter()
        .find(|ability| ability.trigger.is_some())
        .unwrap();
    let id = ability.primary_program().unwrap();
    let mut catalog = original.catalog().clone();
    let program = &mut catalog.programs[usize::try_from(id.index()).unwrap()];
    let amount = program.parameters.pop().unwrap();
    assert_eq!(amount.value_type, ValueType::Int);
    assert!(
        program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::ProposeEvent {
        kind: ProposalKind::CounterChange, inputs
    } if inputs.last() == Some(&amount)))
    );
    program.operations.insert(
        0,
        Operation::ConstInt {
            out: amount,
            value: 1,
        },
    );
    original.ruleset().verify(program).unwrap();
    let hash = catalog.canonical_hash();
    let pack = CardPack::from_compiled_catalog(catalog, original.ruleset().clone(), hash).unwrap();
    for decline in [false, true] {
        let (mut engine, source, mut command, choice) =
            pending_with_pack(pack.clone(), false, |_, _, _| {});
        let answer = if decline {
            MagicCommand::DecisionCancellation {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
            }
        } else {
            MagicCommand::ChooseObjectGroup {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
                objects: Vec::new(),
            }
        };
        submit(&mut engine, PlayerId(1), &mut command, answer);
        let count = engine
            .state
            .objects()
            .get(source)
            .expect("source")
            .counters
            .get(&super::super::PLUS_ONE_PLUS_ONE_COUNTER)
            .copied()
            .unwrap_or(crate::state::GameInt::ZERO)
            .get();
        assert_eq!(count, i64::from(!decline));
        for token in choice.candidates {
            assert!(engine.state.objects().contains(token));
        }
    }
}

#[test]
fn object_payment_can_reclaim_tokens_after_the_creator_leaves_or_phases_out() {
    let source_text = SOURCE.replace(
        "\\nAt the beginning",
        "\\n{0}, Sacrifice this artifact: Add {C}.\\nAt the beginning",
    );
    for phase_out in [false, true] {
        let (mut engine, source, mut command, choice) =
            pending_with_setup(&source_text, |engine, source, command| {
                if phase_out {
                    let mutations =
                        super::super::phasing::phase_out_mutations(engine, &[source]).unwrap();
                    let outcome = engine.commit(
                        meta(engine, PlayerId(1), *command),
                        crate::state::RulesSource::Rule(crate::state::RuleTag(702_026)),
                        mutations,
                    );
                    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
                    *command += 1;
                } else {
                    let activation = engine
                        .available_mana_abilities(PlayerId(1))
                        .into_iter()
                        .find(|activation| {
                            activation.source == source && activation.ability_ordinal == 1
                        })
                        .expect("sacrifice mana ability");
                    submit(
                        engine,
                        PlayerId(1),
                        command,
                        MagicCommand::ActivateManaAbility { activation },
                    );
                }
            });
        assert_eq!(choice.candidates.len(), 2);
        let mut restored = MagicEngine::from_serialization_record(
            engine.pack.clone(),
            engine.serialization_record(),
        )
        .expect("restore absent creator");
        let mut restored_command = command;
        let answer = MagicCommand::ChooseObjectGroup {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            objects: choice.candidates,
        };
        submit(&mut engine, PlayerId(1), &mut command, answer.clone());
        submit(&mut restored, PlayerId(1), &mut restored_command, answer);
        assert_eq!(engine.state, restored.state);
        assert_eq!(engine.batches(), restored.batches());
        assert!(
            engine
                .state
                .objects()
                .get(source)
                .is_none_or(|source| source.counters.is_empty())
        );
        assert_eq!(
            MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
                .expect("replay"),
            engine.state
        );
    }
}

#[test]
fn object_payment_choice_moves_tokens_before_reward_and_restores_exactly() {
    let (mut engine, source, mut command, choice) = pending();
    assert_eq!(
        (choice.kind, choice.minimum, choice.maximum, choice.ordered),
        (ObjectGroupChoiceKind::CostPayment, 0, 2, false)
    );
    let before = engine.state.clone();
    for (player, objects) in [
        (PlayerId(2), choice.candidates.clone()),
        (PlayerId(1), vec![source]),
        (PlayerId(1), vec![choice.candidates[0]; 2]),
    ] {
        let outcome = engine.submit(
            meta(&engine, player, command),
            MagicCommand::ChooseObjectGroup {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
                objects,
            },
        );
        assert!(
            matches!(outcome, MagicOutcome::Rejected(_)),
            "illegal answer: {outcome:?}"
        );
        assert_eq!(engine.state, before);
    }
    assert!(
        engine
            .project(PlayerId(1))
            .object_group
            .as_ref()
            .expect("payer sees choice")
            .cancelable
    );
    assert!(engine.project(PlayerId(2)).object_group.is_none());
    let mut restored =
        MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
            .expect("restore object cost");
    let answer = MagicCommand::ChooseObjectGroup {
        decision_id: choice.id,
        decision_revision: choice.expected_revision,
        objects: choice.candidates.clone(),
    };
    let answer_meta = meta(&engine, PlayerId(1), command);
    let mut restored_command = command;
    submit(&mut engine, PlayerId(1), &mut command, answer.clone());
    submit(
        &mut restored,
        PlayerId(1),
        &mut restored_command,
        answer.clone(),
    );
    assert_eq!(engine.state, restored.state);
    assert_eq!(engine.batches(), restored.batches());
    assert!(engine.submit_tracked(answer_meta, answer).replayed);
    for token in &choice.candidates {
        assert!(!engine.state.objects().contains(*token));
    }
    assert_eq!(
        engine
            .state
            .objects()
            .get(source)
            .expect("source")
            .counters
            .get(&super::super::PLUS_ONE_PLUS_ONE_COUNTER)
            .copied(),
        Some(2_i64.into())
    );
    let events = &engine.batches().last().expect("payment batch").events;
    let moved = events.iter().position(|event| matches!(&event.kind, MagicEventKind::ZoneChanged(batch) if batch.transitions.iter().any(|transition| choice.candidates.contains(&transition.old_object)))).expect("token moves");
    let reward = events.iter().position(|event| matches!(event.kind, MagicEventKind::ObjectCounterChanged { object, .. } if object == source)).expect("reward");
    assert!(moved < reward);
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
            .expect("replay"),
        engine.state
    );
}

#[test]
fn object_payment_quantity_counts_the_requested_destination_after_replacement() {
    let (engine, _, command, choice) = pending();
    let ability = choice.source.expect("resolving ability");
    let query = engine.rules_query();
    let state = query.resolution_ability(ability).expect("ability state");
    let definition = engine
        .pack
        .catalog()
        .ability(state.definition)
        .expect("ability definition");
    let owner = PlayerId(1);
    let exile = engine.location(ZoneKind::Exile, None);
    let hand = engine.location(ZoneKind::Hand, Some(owner));
    let [exiled, diverted] = choice.candidates.as_slice() else {
        panic!("two tokens to pay with");
    };
    let plan = |object, destination| {
        super::super::zone_move::plan(
            &engine,
            &crate::state::TargetRef::Object(object),
            destination,
            owner,
        )
        .expect("plan move")
        .expect("legal move")
    };
    let requests = [plan(*exiled, exile), plan(*diverted, exile)];
    let (_, events) = engine
        .preview_boundary_prefix_events(
            meta(&engine, owner, command),
            crate::state::RulesSource::Object(ObjectReference::Live(ability)),
            super::super::command::BoundaryPlan {
                middle_zone_change_batches: vec![vec![requests[0].clone(), plan(*diverted, hand)]],
                ..Default::default()
            },
        )
        .expect("stage performed moves");
    let mut choices = crate::state::StackChoices::default();
    super::super::resolution_object_payment::record_performed_count(
        definition,
        &requests,
        &events,
        &mut choices,
    )
    .expect("read performed cost");
    assert_eq!(choices.variables[&crate::state::VariableId(1)].get(), 1);
}

#[test]
fn object_payment_zero_and_decline_preserve_tokens_and_do_not_add_counters() {
    for decline in [false, true] {
        let (mut engine, source, mut command, choice) = pending();
        let answer = if decline {
            MagicCommand::DecisionCancellation {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
            }
        } else {
            MagicCommand::ChooseObjectGroup {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
                objects: Vec::new(),
            }
        };
        submit(&mut engine, PlayerId(1), &mut command, answer);
        for token in choice.candidates {
            assert!(engine.state.objects().contains(token));
        }
        assert!(
            engine
                .state
                .objects()
                .get(source)
                .expect("source")
                .counters
                .is_empty()
        );
        assert_eq!(
            MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
                .expect("replay"),
            engine.state
        );
    }
}
