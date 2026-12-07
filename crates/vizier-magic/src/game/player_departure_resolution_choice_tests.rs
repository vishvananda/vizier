use super::*;

#[test]
fn departed_resolution_chooser_is_replaced_without_repeating_payment() {
    replace_chooser(false);
}

#[test]
fn departed_child_resolution_chooser_is_replaced_without_repeating_payment() {
    replace_chooser(true);
}

fn replace_chooser(child: bool) {
    for count in [3, 4] {
        for opponent_already_chosen in [false, true] {
            let players = (1..=count).map(PlayerId).collect::<Vec<_>>();
            let (mut engine, mut command) = published_engine_in_context(
                &[
                    DEMONIC_HORDES,
                    FOREST,
                    BEARS,
                    "fc04f621-338b-4d4c-bf57-5e5a00d990f0",
                ],
                child,
                &players,
            );
            let order = crate::game::mulligan::players(&engine.state);
            let controller = order[1];
            let leaver = order[0];
            let source = permanent(&mut engine, controller, controller, DEMONIC_HORDES);
            let land = permanent(&mut engine, controller, controller, FOREST);
            return_unused_hands(&mut engine);
            turn::upkeep_fixture(&mut engine, &mut command);
            for _ in 1..count {
                let holder = engine.priority_holder().unwrap();
                pass(&mut engine, holder, &mut command);
            }
            let origin = meta(&engine, engine.priority_holder().unwrap(), command);
            command += 1;
            let MagicOutcome::SuspendedPayment(payment) =
                engine.submit(origin, MagicCommand::PassPriority)
            else {
                panic!("upkeep payment");
            };
            let unpaid_prefix = engine.submit(
                meta(&engine, controller, origin.command_id.0),
                MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.expected_revision,
                    choice: crate::ManaPaymentChoice::Cancel,
                },
            );
            committed(&unpaid_prefix);
            let opponents = engine
                .pending_target_decision()
                .expect("choose an opponent");
            if opponent_already_chosen {
                let outcome = engine.submit(
                    meta(&engine, controller, origin.command_id.0),
                    opponents.choose_single(Target::Player(leaver)).unwrap(),
                );
                assert!(
                    matches!(outcome, MagicOutcome::SuspendedObjectChoice(_)),
                    "{outcome:?}"
                );
            }
            let cursor = engine.in_flight.as_ref().unwrap();
            let stale = MagicCommand::DecisionCancellation {
                decision_id: cursor.decision,
                decision_revision: cursor.decision_revision,
            };
            let stale_meta = meta(&engine, cursor.decision_player, origin.command_id.0);
            let checkpoint = engine.serialization_record();
            let concession = meta(&engine, leaver, command);
            let prior_batches = engine.batches.len();
            restored_concession(&mut engine, leaver, command);
            let result = engine.submit(concession, MagicCommand::Concede);
            committed(&result);
            assert_eq!(engine.batches.len(), prior_batches + 1);
            assert_eq!(
                engine.priority_holder(),
                None,
                "no priority inside resolution"
            );
            assert!(
                engine.pending_payment().is_none(),
                "the earlier decline stands"
            );
            assert!(
                matches!(&engine.state.active_object(source).unwrap().role,
                ObjectRole::Permanent(permanent) if permanent.tapped),
                "the committed tap survives replacement of the chooser"
            );
            payments::yielded_concession(&engine, checkpoint, leaver, command);
            if count == 4 {
                let choice = engine
                    .pending_target_decision()
                    .expect("controller chooses the replacement");
                assert_eq!(choice.player, controller);
                let outcome = engine.submit(
                    meta(&engine, controller, command),
                    choice.choose_single(Target::Player(order[2])).unwrap(),
                );
                assert!(
                    matches!(outcome, MagicOutcome::SuspendedObjectChoice(_)),
                    "{outcome:?}"
                );
                turn::restore(&mut engine);
            }
            let choice = engine
                .pending_object_choice_decision()
                .expect("survivor's sacrifice choice");
            assert_eq!(choice.player, order[2]);
            assert_eq!(choice.candidates, vec![land]);
            let before = engine.state.clone();
            assert!(matches!(
                engine.submit(stale_meta, stale),
                MagicOutcome::Rejected(_)
            ));
            assert_eq!(engine.state, before);
            let answer_meta = meta(&engine, choice.player, command);
            let answer = choice.choose(land).unwrap();
            let outcome = engine.submit(answer_meta, answer.clone());
            committed(&outcome);
            assert!(engine.in_flight.is_none());
            assert!(engine.stack_objects().is_empty());
            assert!(engine.state.active_object(land).is_none());
            assert!(matches!(&engine.state.active_object(source).unwrap().role,
                ObjectRole::Permanent(permanent) if permanent.tapped));
            // A command with successive answers retains its latest outcome.
            // Retrying either input must not execute another transaction.
            let before = engine.serialization_record();
            assert_eq!(engine.submit(concession, MagicCommand::Concede), outcome);
            assert_eq!(engine.submit(answer_meta, answer), outcome);
            assert_eq!(engine.serialization_record(), before);
            let expected_origin = if opponent_already_chosen {
                MagicOutcome::DecisionAborted
            } else {
                unpaid_prefix
            };
            assert_eq!(
                engine.submit(origin, MagicCommand::PassPriority),
                expected_origin,
                "chooser selected before concession: {opponent_already_chosen}"
            );
            assert_eq!(engine.serialization_record(), before);
            turn::restore(&mut engine);
        }
    }
}
