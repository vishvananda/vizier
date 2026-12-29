use super::*;

pub(super) fn run() {
    use crate::common::submit;
    use vizier_magic_wire::state::{PriorityState, StepKind};
    use vizier_magic_wire::{AbilityActivation, VisibleActionKind};

    let initial = fixture(BEAR);
    for viewer in [A, B] {
        let mut game = root(&initial, viewer).expect("initial recipient root");
        let mut id = 4000;
        tap(&mut game, &mut id, PLAINS);
        tap(&mut game, &mut id, PLAINS);
        let source = object_in(&game, Some(A), ZoneKind::Hand, ANIMUS);
        let mut observer = ViewerProjection::for_player_view(B, 7);
        let _ = game.project_with(&mut observer);
        assert!(
            observer.issued_handle(source).is_none(),
            "opponent hand stays private"
        );
        root_with_graph(&game, B, |graph| {
            assert!(graph.visible_other_hands.is_empty());
        })
        .expect("opponent's serialized pre-plot root");
        let mut projection = ViewerProjection::for_player_view(A, 7);
        let view = game.project_with(&mut projection);
        let handle = projection.issued_handle(source).expect("own card handle");
        let offers: Vec<_> = view
            .actions
            .iter()
            .filter(|offer| {
                offer.kind == VisibleActionKind::ActivateAbility && offer.source == Some(handle)
            })
            .collect();
        assert_eq!(offers.len(), 1, "the printed Plot action is unique");
        let ordinal = offers[0].ability_ordinal.expect("Plot ordinal");
        let result = dispatch(
            &mut game,
            &mut id,
            &MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source,
                    ability_ordinal: ordinal,
                },
            },
        );
        match result {
            MagicOutcome::Committed(_) => (),
            MagicOutcome::SuspendedPayment(payment) => {
                for recipient in [A, B] {
                    crate::common::view_roundtrip_and_root(
                        &game,
                        recipient,
                        "dust-animus",
                        "plot payment",
                    );
                }
                let mut payer = root(&game, A).expect("payer's plotted payment root");
                let held = payer.pending_payment().expect("plot payment continuation");
                assert_eq!(held.authority, A);
                let mut payer_id = payer.pending_command_id().unwrap().0;
                committed(dispatch(
                    &mut payer,
                    &mut payer_id,
                    &MagicCommand::ChoosePayment {
                        decision_id: held.id,
                        decision_revision: held.expected_revision,
                        choice: ManaPaymentChoice::auto_pay(),
                    },
                ));
                object_in(&payer, None, ZoneKind::Exile, ANIMUS);
                id = game.pending_command_id().unwrap().0;
                committed(dispatch(
                    &mut game,
                    &mut id,
                    &MagicCommand::ChoosePayment {
                        decision_id: payment.id,
                        decision_revision: payment.expected_revision,
                        choice: ManaPaymentChoice::auto_pay(),
                    },
                ));
            }
            other @ (MagicOutcome::SuspendedValueChoice(_)
            | MagicOutcome::Rejected(_)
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
            | MagicOutcome::WorkYield(_)
            | MagicOutcome::Faulted(_)
            | MagicOutcome::DecisionAborted) => panic!("Plot payment: {other:?}"),
        }
        let exiled = object_in(&game, None, ZoneKind::Exile, ANIMUS);
        let early = MagicCommand::CastSpell { object: exiled };
        assert!(
            game.player_view_action_for_command(
                &mut ViewerProjection::for_player_view(A, 7),
                A,
                &early
            )
            .is_err(),
            "Plot cannot be cast on the same turn"
        );
        for recipient in [A, B] {
            let mut rebuilt = root(&game, recipient).expect("plotted card root");
            let rebuilt_exile = object_in(&rebuilt, None, ZoneKind::Exile, ANIMUS);
            let premature = MagicCommand::CastSpell {
                object: rebuilt_exile,
            };
            assert!(
                rebuilt
                    .player_view_action_for_command(
                        &mut ViewerProjection::for_player_view(A, 7),
                        A,
                        &premature
                    )
                    .is_err(),
                "same-turn cast has no issued action after rebuild"
            );
            let before = rebuilt.state().clone();
            let mut rejected_id = 4500;
            assert!(
                matches!(
                    submit(&mut rebuilt, &mut rejected_id, A, premature),
                    MagicOutcome::Rejected(_)
                ),
                "same-turn native cast is rejected"
            );
            assert_eq!(
                rebuilt.state(),
                &before,
                "rejection preserves the rebuilt state"
            );
        }
        let plot_turn = game.state().active_flow_context().unwrap().flow().turn.turn;
        let mut reached = false;
        for _ in 0..100 {
            let flow = game.state().active_flow_context().unwrap();
            let turn = &flow.flow().turn;
            if turn.turn > plot_turn
                && turn.player.active() == Some(A)
                && turn.phase == PhaseKind::PrecombatMain
                && turn.step.is_none()
            {
                reached = true;
                break;
            }
            let attacker = turn.player.active().unwrap();
            let declaring = turn.step == Some(StepKind::DeclareAttackers)
                && flow.flow().priority == PriorityState::Unavailable;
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
        assert!(reached, "later main phase");
        for recipient in [A, B] {
            let mut later = root(&game, recipient).expect("later plotted root");
            let mut next = 5000;
            let exiled = object_in(&later, None, ZoneKind::Exile, ANIMUS);
            let untapped = |engine: &MagicEngine| {
                engine
                    .state()
                    .active_flow_context()
                    .unwrap()
                    .objects()
                    .filter(|(_, object)| {
                        matches!(&object.role,
                        ObjectRole::Permanent(permanent)
                            if permanent.base_controller == A && !permanent.tapped)
                    })
                    .count()
            };
            let before_cast = untapped(&later);
            assert_eq!(before_cast, 7, "all seven lands untapped on A's later turn");
            let result = dispatch(
                &mut later,
                &mut next,
                &MagicCommand::CastSpell { object: exiled },
            );
            // Plot's alternative cost is zero; a payment continuation would
            // obscure whether the reconstructed permission actually applies.
            committed(result);
            assert_eq!(
                untapped(&later),
                before_cast,
                "Plot cast taps no payment sources"
            );
            object_in(&later, None, ZoneKind::Stack, ANIMUS);
            for viewer in [A, B] {
                root(&later, viewer).expect("plotted spell stack root");
            }
            committed(pass(&mut later, &mut next));
            committed(pass(&mut later, &mut next));
            assert_entry(&later, 4);
            for viewer in [A, B] {
                let after = root(&later, viewer).expect("plotted entry root");
                assert_entry(&after, 4);
            }
        }
    }
}
