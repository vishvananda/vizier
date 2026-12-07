use super::*;

#[test]
fn departing_caster_cancels_uncommitted_targets_and_costs() {
    departing_caster(false);
}

#[test]
fn departing_child_caster_cancels_uncommitted_targets_and_costs() {
    departing_caster(true);
}

fn departing_caster(child: bool) {
    for activation in [false, true] {
        for payment in [false, true] {
            let (mut engine, mut command, caster, others) = setup(child);
            for _ in 0..3 {
                permanent(&mut engine, caster, caster, MOUNTAIN);
            }
            let source = if activation {
                permanent(&mut engine, caster, caster, POINTER)
            } else {
                object_in(&engine, Some(caster), ZoneKind::Hand, BOLT)
            };
            engine
                .state
                .instances
                .get_mut(engine.state.active_game_id())
                .unwrap()
                .players
                .get_mut(&caster)
                .unwrap()
                .unlimited_mana = !payment;
            reset(&mut engine);
            let cast_meta = meta(&engine, caster, command);
            command += 1;
            let cast = if activation {
                MagicCommand::ActivateAbility {
                    activation: crate::AbilityActivation {
                        source,
                        ability_ordinal: 0,
                    },
                }
            } else {
                MagicCommand::CastSpell { object: source }
            };
            let outcome = engine.submit(cast_meta, cast.clone());
            assert!(matches!(outcome, MagicOutcome::Suspended(_)), "{outcome:?}");
            let targets = engine.pending_target_decision().unwrap();
            let target_answer = targets.choose_single(Target::Player(others[0])).unwrap();
            let stale = if payment {
                let outcome = engine.submit(cast_meta, target_answer);
                assert!(
                    matches!(outcome, MagicOutcome::SuspendedPayment(_)),
                    "{outcome:?}"
                );
                let choice = engine.pending_payment().unwrap();
                MagicCommand::ChoosePayment {
                    decision_id: choice.id,
                    decision_revision: choice.expected_revision,
                    choice: crate::game::test_support::commit_staged(),
                }
            } else {
                target_answer
            };
            restored_concession(&mut engine, caster, command);
            assert!(engine.in_flight.is_none());
            assert!(engine.stack_objects().is_empty());
            assert!(engine.state.objects().get(source).is_none());
            assert_eq!(
                engine.submit(cast_meta, cast),
                MagicOutcome::DecisionAborted
            );
            let before = engine.state.clone();
            assert!(matches!(
                engine.submit(cast_meta, stale),
                MagicOutcome::Rejected(_)
            ));
            assert_eq!(engine.state, before);
            for player in others {
                assert_eq!(engine.player(player).unwrap().life, 20.into());
            }
            assert_eq!(
                engine.state.active_game_id() != engine.state.root_game,
                child
            );
            turn::restore(&mut engine);
        }
    }
}

fn setup(child: bool) -> (MagicEngine, u64, PlayerId, Vec<PlayerId>) {
    let players = [PlayerId(1), PlayerId(2), PlayerId(3)];
    let (engine, command) = engine_in_context(
        &[
            BOLT,
            POINTER,
            MOUNTAIN,
            MOUNTAIN,
            MOUNTAIN,
            "fc04f621-338b-4d4c-bf57-5e5a00d990f0",
        ],
        child,
    );
    let caster = engine.active_player().unwrap();
    let others = players
        .into_iter()
        .filter(|player| *player != caster)
        .collect();
    (engine, command, caster, others)
}
