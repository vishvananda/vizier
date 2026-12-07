use super::*;

#[test]
fn another_player_can_leave_during_a_survivors_resolution_payment() {
    surviving_payment(false, false);
}

#[test]
fn another_child_player_can_leave_during_a_survivors_resolution_payment() {
    surviving_payment(true, false);
}

#[test]
fn a_surviving_payer_can_finish_after_the_ability_controller_leaves() {
    surviving_payment(false, true);
}

#[test]
fn a_surviving_child_payer_can_finish_after_the_ability_controller_leaves() {
    surviving_payment(true, true);
}

#[test]
fn departure_revalidates_the_surviving_payers_selected_mana_sources() {
    selected_mana(false);
}

#[test]
fn child_departure_revalidates_the_surviving_payers_selected_mana_sources() {
    selected_mana(true);
}

fn surviving_payment(child: bool, retire_ability: bool) {
    for (oracle, lock_amount) in [
        (PARALYZE, false),
        (POWER_LEAK, false),
        (POWER_LEAK, true),
        (CYCLONE, false),
    ] {
        if retire_ability && oracle == CYCLONE {
            continue;
        }
        let (mut engine, mut command) = engine_in_context(
            &[
                BEARS,
                AURA,
                oracle,
                FOREST,
                "fc04f621-338b-4d4c-bf57-5e5a00d990f0",
            ],
            child,
        );
        let order = crate::game::mulligan::players(&engine.state);
        let payer = order[1];
        let owner = order[2];
        let leaver = if retire_ability { owner } else { order[0] };
        let source = if oracle == CYCLONE {
            permanent(&mut engine, payer, payer, oracle)
        } else {
            let creature = permanent(&mut engine, payer, payer, BEARS);
            let target = if oracle == POWER_LEAK {
                permanent_with_attachment(&mut engine, payer, payer, AURA, Some(creature))
            } else {
                creature
            };
            permanent_with_attachment(&mut engine, owner, owner, oracle, Some(target))
        };
        if lock_amount {
            permanent(&mut engine, payer, payer, FOREST);
            engine
                .state
                .instances
                .get_mut(engine.state.active_game_id())
                .unwrap()
                .players
                .get_mut(&payer)
                .unwrap()
                .unlimited_mana = false;
            reset(&mut engine);
        }
        return_unused_hands(&mut engine);
        turn::upkeep_fixture(&mut engine, &mut command);
        for _ in 0..2 {
            let holder = engine.priority_holder().unwrap();
            pass(&mut engine, holder, &mut command);
        }
        let origin = meta(&engine, engine.priority_holder().unwrap(), command);
        command += 1;
        let original = engine.submit(origin, MagicCommand::PassPriority);
        assert!(
            matches!(
                original,
                MagicOutcome::Committed(_)
                    | MagicOutcome::SuspendedPayment(_)
                    | MagicOutcome::SuspendedVariables(_)
            ),
            "{original:?}"
        );
        if lock_amount {
            lock_payment_amount(&mut engine, payer, origin.command_id.0, original.clone());
        }
        let cursor = engine.in_flight.as_ref().unwrap().clone();
        assert_eq!(cursor.decision_player, payer);
        let stale = cancel(&cursor);
        let source_before = engine.state.active_object(source).unwrap().clone();
        let checkpoint = engine.serialization_record();
        let batches = engine.batches.len();
        restored_concession(&mut engine, leaver, command);
        assert_eq!(engine.batches.len(), batches + 1);
        yielded_concession(&engine, checkpoint, leaver, command);
        assert_eq!(engine.priority_holder(), None);
        assert_eq!(
            engine.state.active_object(source),
            (!retire_ability).then_some(&source_before)
        );
        if retire_ability {
            assert!(matches!(
                engine.active_flow().stack.resolving,
                Some(ObjectReference::LastKnown(_))
            ));
        }
        let refreshed = engine.in_flight.as_ref().unwrap().clone();
        let history = if retire_ability {
            Some(assert_retired_resolution_scope(
                &engine,
                cursor.subject.object(),
                source,
            ))
        } else {
            None
        };
        assert_eq!(refreshed.decision_player, payer);
        assert_eq!(refreshed.subject, cursor.subject);
        assert_eq!(refreshed.stage, cursor.stage);
        assert_ne!(refreshed.decision, cursor.decision);
        assert_eq!(engine.validate_in_flight(), Ok(()));
        let before = engine.serialization_record();
        assert!(matches!(
            engine.submit(meta(&engine, payer, origin.command_id.0), stale),
            MagicOutcome::Rejected(_)
        ));
        assert_eq!(engine.serialization_record(), before);
        // The locked-payment branches first differ at the answer. Keep their
        // validated departure history, including restore and work-yield checks.
        let prepared = engine;
        let answers: &[bool] = if lock_amount {
            &[false, true]
        } else {
            &[false]
        };
        for &cancel_amount in answers {
            let mut engine = prepared.clone();
            let answer = if lock_amount && !cancel_amount {
                MagicCommand::ChoosePayment {
                    decision_id: refreshed.decision,
                    decision_revision: refreshed.decision_revision,
                    choice: crate::ManaPaymentChoice::auto_pay(),
                }
            } else {
                cancel(&refreshed)
            };
            let outcome = engine.submit(meta(&engine, payer, command), answer);
            committed(&outcome);
            assert!(engine.stack_objects().is_empty());
            assert!(engine.in_flight.is_none());
            assert!(
                engine
                    .rules_query()
                    .resolution_object(cursor.subject.object())
                    .is_none()
            );
            if let Some(snapshot) = &history {
                assert_eq!(engine.state.last_known.get(snapshot.id), Some(snapshot));
            }
            assert_eq!(
                engine.player(payer).unwrap().life,
                (if oracle == POWER_LEAK {
                    if lock_amount && !cancel_amount {
                        19
                    } else {
                        18
                    }
                } else {
                    20
                })
                .into()
            );
            assert_eq!(
                engine.submit(origin, MagicCommand::PassPriority),
                if matches!(original, MagicOutcome::Committed(_)) {
                    original.clone()
                } else {
                    MagicOutcome::DecisionAborted
                }
            );
            assert_eq!(
                engine.state.active_game_id() != engine.state.root_game,
                child
            );
            turn::restore(&mut engine);
        }
    }
}

fn assert_retired_resolution_scope(
    engine: &MagicEngine,
    object: ObjectId,
    source: ObjectId,
) -> crate::state::LastKnownState {
    let query = engine.rules_query();
    assert!(query.object(object).is_none());
    let Some(ObjectReference::LastKnown(id)) = query.resolution_reference(object) else {
        panic!("retained resolving incarnation");
    };
    assert!(query.resolution_reference(source).is_none());
    assert!(
        query
            .resolution_reference(ObjectId::from_parts(object.slot, object.generation + 1))
            .is_none()
    );
    let snapshot = query.last_known(id).unwrap().clone();
    let ability = query.resolution_ability(object).unwrap();
    assert!(matches!(ability.source, ObjectReference::LastKnown(_)));
    assert_eq!(query.reference_object(&ability.source).unwrap().id, source);
    if let Some(parent) = &query.active_game().parent {
        let parent_query = crate::game::query::RulesQuery::for_engine_flow(
            engine,
            crate::state::FlowAddress {
                game: parent.game,
                flow: parent.flow,
            },
        )
        .unwrap();
        assert!(parent_query.resolution_object(object).is_none());
        assert!(parent_query.resolution_ability(object).is_none());
        let foreign = parent_query
            .active_flow()
            .stack
            .resolving
            .as_ref()
            .unwrap()
            .clone();
        let mut corrupt = engine.clone();
        std::sync::Arc::make_mut(&mut corrupt.state.last_known).edit(id, |snapshot| {
            let ObjectRole::StackAbility(ability) = &mut snapshot.object.role else {
                panic!("ability")
            };
            ability.source = foreign;
        });
        assert!(corrupt.rules_query().resolution_ability(object).is_none());
    }
    snapshot
}

fn cancel(cursor: &crate::game::in_flight::InFlightAction) -> MagicCommand {
    if matches!(
        cursor.stage,
        crate::game::in_flight::InFlightStage::Payment(_)
    ) {
        MagicCommand::ChoosePayment {
            decision_id: cursor.decision,
            decision_revision: cursor.decision_revision,
            choice: crate::ManaPaymentChoice::Cancel,
        }
    } else {
        MagicCommand::ChooseVariables {
            decision_id: cursor.decision,
            decision_revision: cursor.decision_revision,
            variables: vec![crate::VariableSelection {
                variable: crate::state::VariableId(0),
                value: 0.into(),
            }],
        }
    }
}

fn selected_mana(child: bool) {
    for borrowed in [false, true] {
        let (mut engine, mut command) = engine_in_context(
            &[
                BEARS,
                PARALYZE,
                FOREST,
                "fc04f621-338b-4d4c-bf57-5e5a00d990f0",
            ],
            child,
        );
        let order = crate::game::mulligan::players(&engine.state);
        let leaver = order[0];
        let payer = order[1];
        let creature = permanent(&mut engine, payer, payer, BEARS);
        permanent_with_attachment(&mut engine, order[2], order[2], PARALYZE, Some(creature));
        let land = permanent(
            &mut engine,
            if borrowed { leaver } else { payer },
            payer,
            FOREST,
        );
        engine
            .state
            .instances
            .get_mut(engine.state.active_game_id())
            .unwrap()
            .players
            .get_mut(&payer)
            .unwrap()
            .unlimited_mana = false;
        reset(&mut engine);
        return_unused_hands(&mut engine);
        turn::upkeep_fixture(&mut engine, &mut command);
        for _ in 0..2 {
            let holder = engine.priority_holder().unwrap();
            pass(&mut engine, holder, &mut command);
        }
        let origin = meta(&engine, engine.priority_holder().unwrap(), command);
        command += 1;
        assert!(matches!(
            engine.submit(origin, MagicCommand::PassPriority),
            MagicOutcome::SuspendedPayment(_)
        ));
        let choice = engine.pending_payment().unwrap();
        let activation = choice
            .sources
            .iter()
            .find(|source| source.source == land)
            .copied()
            .unwrap();
        // A payment stages the source before it commits; a player leaving
        // then must leave the payment whole.
        crate::game::test_support::stage(
            &mut engine,
            &crate::game::PaymentPart::Source(activation),
        );
        assert_eq!(
            engine.in_flight.as_ref().unwrap().activated_mana_abilities,
            vec![activation]
        );
        let checkpoint = engine.serialization_record();
        restored_concession(&mut engine, leaver, command);
        yielded_concession(&engine, checkpoint, leaver, command);
        let cursor = engine.in_flight.as_ref().unwrap();
        assert_eq!(
            cursor.activated_mana_abilities,
            if borrowed {
                Vec::new()
            } else {
                vec![activation]
            }
        );
        assert_eq!(engine.validate_in_flight(), Ok(()));
        if borrowed {
            assert!(engine.state.active_object(land).is_none());
        } else {
            assert!(matches!(&engine.state.active_object(land).unwrap().role,
                ObjectRole::Permanent(permanent) if !permanent.tapped));
        }
        let answer = cancel(cursor);
        committed(&engine.submit(meta(&engine, payer, command), answer));
        assert!(engine.in_flight.is_none());
        assert!(engine.stack_objects().is_empty());
        turn::restore(&mut engine);
    }
}
