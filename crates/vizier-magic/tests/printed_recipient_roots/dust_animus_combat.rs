use super::*;

pub(super) fn run() {
    use crate::common::submit;
    use vizier_magic_wire::BlockAssignment;
    use vizier_magic_wire::state::{PriorityState, StepKind};

    let initial = fixture(BEAR);
    for viewer in [A, B] {
        for threshold in [false, true] {
            let mut game = root(&initial, viewer).expect("initial recipient root");
            let mut id = 6000;
            cast(&mut game, &mut id);
            if !threshold {
                tap(&mut game, &mut id, FOREST);
            }
            committed(pass(&mut game, &mut id));
            committed(pass(&mut game, &mut id));
            let entry_turn = game.state().active_flow_context().unwrap().flow().turn.turn;
            let mut ready = false;
            for _ in 0..100 {
                let flow = game.state().active_flow_context().unwrap();
                let turn = &flow.flow().turn;
                let attacker = turn.player.active().unwrap();
                let declaring = turn.step == Some(StepKind::DeclareAttackers)
                    && flow.flow().priority == PriorityState::Unavailable;
                if declaring && attacker == A && turn.turn > entry_turn {
                    ready = true;
                    break;
                }
                let outcome = if declaring {
                    submit(
                        &mut game,
                        &mut id,
                        attacker,
                        MagicCommand::DeclareAttackers {
                            attackers: Vec::new(),
                            defender: if attacker == A { B } else { A },
                            bands: Vec::new(),
                            attacker_defenders: Vec::new(),
                        },
                    )
                } else {
                    pass(&mut game, &mut id)
                };
                committed(outcome);
            }
            assert!(ready, "later attack declaration");
            for recipient in [A, B] {
                let mut combat = root(&game, recipient).expect("combat recipient root");
                let mut combat_id = 7000;
                let animus = object_in(&combat, None, ZoneKind::Battlefield, ANIMUS);
                let blocker = object_in(&combat, None, ZoneKind::Battlefield, BEAR);
                committed(submit(
                    &mut combat,
                    &mut combat_id,
                    A,
                    MagicCommand::DeclareAttackers {
                        attackers: vec![animus],
                        defender: B,
                        bands: Vec::new(),
                        attacker_defenders: Vec::new(),
                    },
                ));
                let mut blocking = false;
                for _ in 0..10 {
                    let flow = combat.state().active_flow_context().unwrap();
                    if flow.flow().turn.step == Some(StepKind::DeclareBlockers)
                        && flow.flow().priority == PriorityState::Unavailable
                    {
                        blocking = true;
                        break;
                    }
                    committed(pass(&mut combat, &mut combat_id));
                }
                assert!(blocking, "block declaration");
                let before = combat.state().clone();
                let illegal = submit(
                    &mut combat,
                    &mut combat_id,
                    B,
                    MagicCommand::DeclareBlockers {
                        blocks: vec![BlockAssignment {
                            blocker,
                            attacker: animus,
                        }],
                    },
                );
                // Native rejections occupy their command ID just like commits.
                combat_id += 1;
                match illegal {
                    MagicOutcome::Rejected(reason) => assert_ne!(
                        reason,
                        CommandRejection::CommandIdPayloadMismatch,
                        "the illegal block must reach the rules engine"
                    ),
                    other @ (MagicOutcome::SuspendedValueChoice(_)
                    | MagicOutcome::SuspendedVariables(_)
                    | MagicOutcome::SuspendedModes(_)
                    | MagicOutcome::Suspended(_)
                    | MagicOutcome::SuspendedObjectChoice(_)
                    | MagicOutcome::SuspendedTapState(_)
                    | MagicOutcome::SuspendedBasicLandType(_)
                    | MagicOutcome::SuspendedTextWord(_)
                    | MagicOutcome::SuspendedManaAbility(_)
                    | MagicOutcome::SuspendedDamageOrder(_)
                    | MagicOutcome::SuspendedReplacement(_)
                    | MagicOutcome::SuspendedObjectGroup(_)
                    | MagicOutcome::SuspendedProliferate(_)
                    | MagicOutcome::SuspendedVenture(_)
                    | MagicOutcome::SuspendedComponent(_)
                    | MagicOutcome::SuspendedDiscardPlacement(_)
                    | MagicOutcome::SuspendedPayment(_)
                    | MagicOutcome::WorkYield(_)
                    | MagicOutcome::Committed(_)
                    | MagicOutcome::Faulted(_)
                    | MagicOutcome::DecisionAborted) => {
                        panic!("ground creature cannot block flying: {other:?}")
                    }
                }
                assert_eq!(combat.state(), &before);
                committed(submit(
                    &mut combat,
                    &mut combat_id,
                    B,
                    MagicCommand::DeclareBlockers { blocks: Vec::new() },
                ));
                for _ in 0..12 {
                    if combat.state().root_instance().players[&B].life.get() < 20 {
                        break;
                    }
                    committed(pass(&mut combat, &mut combat_id));
                }
                let damage = if threshold { 4 } else { 2 };
                assert_eq!(
                    combat.state().root_instance().players[&B].life.get(),
                    20 - damage
                );
                assert_eq!(
                    combat.state().root_instance().players[&A].life.get(),
                    if threshold { 20 + damage } else { 20 }
                );
            }
        }
    }
}
