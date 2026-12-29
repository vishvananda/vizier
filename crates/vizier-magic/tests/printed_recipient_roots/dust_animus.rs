//! Printed Dust Animus: the entry condition is read at resolution, including
//! when the spell and its payment are reconstructed from recipient views.
use crate::common::{pass, wire_pack};
use crate::knight::{object_in, root, root_with_graph};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{ObjectRole, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    CommandRejection, MagicCommand, MagicEngine, MagicOutcome, ManaAbilityActivation,
    ManaPaymentChoice, PaymentSelection, PuzzleCard, PuzzleSetup, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const ANIMUS: &str = "494f8c29-7626-43ed-b0b8-fb9afd4cd5d3";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const CAT: &str = "c623bc4b-7fc1-4bc1-84e9-71c301dd402f";
const SOURCES: &str = include_str!("dust-animus-sources.jsonl");

fn committed(outcome: MagicOutcome) {
    match outcome {
        MagicOutcome::Committed(_) => (),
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
        | MagicOutcome::SuspendedPayment(_)
        | MagicOutcome::WorkYield(_)
        | MagicOutcome::Faulted(_)
        | MagicOutcome::DecisionAborted) => panic!("expected committed command: {other:?}"),
    }
}

fn fixture(hidden: &str) -> MagicEngine {
    let pack = wire_pack(SOURCES);
    let mut rows = vec![
        (ANIMUS, A, ZoneKind::Hand),
        (hidden, B, ZoneKind::Hand),
        (BEAR, B, ZoneKind::Battlefield),
        (PLAINS, A, ZoneKind::Battlefield),
        (PLAINS, A, ZoneKind::Battlefield),
        (FOREST, B, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n((FOREST, A, ZoneKind::Battlefield), 5));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((FOREST, player, ZoneKind::Library), 4));
    }
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([201; 16]),
        [201; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    while {
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
        turn.phase != PhaseKind::PrecombatMain || turn.step.is_some()
    } {
        committed(pass(&mut game, &mut id));
    }
    game
}

// Every command here is bound to A's actual issued recipient capability.
fn dispatch(game: &mut MagicEngine, id: &mut u64, command: MagicCommand) -> MagicOutcome {
    let mut projection = ViewerProjection::for_player_view(A, 7);
    let action = game
        .player_view_action_for_command(&mut projection, A, &command)
        .expect("A's issued action");
    let bytes = vizier_magic_wire::encode_recipient_action(&action);
    let action = vizier_magic_wire::decode_recipient_action(&bytes).unwrap();
    assert!(
        game.player_view_dispatch(
            &mut ViewerProjection::for_player_view(B, 7),
            &action,
            ActorId(102),
            ClientCommandId(*id)
        )
        .is_err()
    );
    let (meta, bound) = game
        .player_view_dispatch(&mut projection, &action, ActorId(101), ClientCommandId(*id))
        .expect("A can dispatch");
    assert_eq!(bound, command);
    let outcome = game.submit(meta, bound);
    match &outcome {
        MagicOutcome::Committed(_) => {
            *id += 1;
            // Dispatch refreshes object handles; a tapped source can retain
            // its handle even though that action can no longer be performed.
            // Require refusal at dispatch or at the actual command boundary.
            let before = game.state().clone();
            if let Ok((stale_meta, stale_command)) = game.player_view_dispatch(
                &mut projection,
                &action,
                ActorId(101),
                ClientCommandId(*id),
            ) {
                let stale = game.submit(stale_meta, stale_command);
                assert!(
                    matches!(stale, MagicOutcome::Rejected(ref reason)
                        if *reason != CommandRejection::CommandIdPayloadMismatch),
                    "consumed action: {stale:?}"
                );
            }
            // A submitted rejection is recorded under this actor and ID too.
            // Reserve the probe ID even when dispatch refused it before submit.
            *id += 1;
            assert_eq!(
                game.state(),
                &before,
                "stale action must not mutate the game"
            );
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
        | MagicOutcome::SuspendedPayment(_)
        | MagicOutcome::WorkYield(_)
        | MagicOutcome::Faulted(_)
        | MagicOutcome::DecisionAborted) => {
            let _ = other;
        }
    }
    outcome
}

fn tap(game: &mut MagicEngine, id: &mut u64, oracle: &str) {
    let definition = game.card_pack().id_for_oracle(oracle).unwrap();
    let flow = game.state().active_flow_context().unwrap();
    let source =
        flow.objects_in(flow.location(ZoneKind::Battlefield, None).unwrap())
            .unwrap()
            .iter()
            .copied()
            .find(|object| {
                flow.objects().any(|(candidate, state)| {
                    candidate == *object
                        && state.representation.card_like().and_then(
                            vizier_magic_wire::state::CardLikeRepresentation::card_definition,
                        ) == Some(definition)
                        && if let ObjectRole::Permanent(permanent) = &state.role {
                            permanent.base_controller == A && !permanent.tapped
                        } else {
                            false
                        }
                })
            })
            .expect("untapped controlled source");
    committed(dispatch(
        game,
        id,
        MagicCommand::ActivateManaAbility {
            activation: ManaAbilityActivation {
                source,
                ability_ordinal: 0,
                mana_kind: None,
                counters_removed: None,
                sacrifice: None,
            },
        },
    ));
}

fn cast(game: &mut MagicEngine, id: &mut u64) {
    tap(game, id, PLAINS);
    tap(game, id, PLAINS);
    let object = object_in(game, Some(A), ZoneKind::Hand, ANIMUS);
    let outcome = dispatch(game, id, MagicCommand::CastSpell { object });
    match outcome {
        MagicOutcome::SuspendedPayment(payment) => {
            for viewer in [A, B] {
                crate::common::view_roundtrip_and_root(game, viewer, "dust-animus", "payment");
            }
            *id = game.pending_command_id().unwrap().0;
            let forged = MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::Pay(PaymentSelection {
                    floating: vec![999],
                    ..Default::default()
                }),
            };
            // Translation of a scalar index is not payment authorization.
            // If it binds, dispatch it through the same recipient boundary
            // and require the actual payment owner to reject it atomically.
            let mut rejected = game.clone();
            let before = rejected.state().clone();
            let mut projection = ViewerProjection::for_player_view(A, 7);
            if let Ok(action) = rejected.player_view_action_for_command(&mut projection, A, &forged)
            {
                let action = vizier_magic_wire::decode_recipient_action(
                    &vizier_magic_wire::encode_recipient_action(&action),
                )
                .unwrap();
                let command_id = rejected.pending_command_id().unwrap();
                assert!(
                    rejected
                        .player_view_dispatch(
                            &mut ViewerProjection::for_player_view(B, 7),
                            &action,
                            ActorId(102),
                            command_id,
                        )
                        .is_err(),
                    "the other player cannot dispatch this payment"
                );
                if let Ok((meta, bound)) = rejected.player_view_dispatch(
                    &mut projection,
                    &action,
                    ActorId(101),
                    command_id,
                ) {
                    assert_eq!(bound, forged);
                    let outcome = rejected.submit(meta, bound);
                    assert!(
                        matches!(outcome, MagicOutcome::Rejected(CommandRejection::CannotPay)),
                        "invalid floating unit must be rejected by payment: {outcome:?}"
                    );
                }
            }
            assert_eq!(
                rejected.state(),
                &before,
                "forged payment must not mutate the state"
            );
            let still_pending = rejected.pending_payment().expect("payment remains pending");
            assert_eq!(still_pending.id, payment.id);
            assert_eq!(still_pending.expected_revision, payment.expected_revision);
            let mut payer = root(game, A).expect("payer root at payment");
            let held = payer.pending_payment().expect("payment continuation");
            let mut payer_id = payer.pending_command_id().unwrap().0;
            committed(dispatch(
                &mut payer,
                &mut payer_id,
                MagicCommand::ChoosePayment {
                    decision_id: held.id,
                    decision_revision: held.expected_revision,
                    choice: ManaPaymentChoice::Pay(PaymentSelection {
                        floating: vec![0, 1],
                        ..Default::default()
                    }),
                },
            ));
            object_in(&payer, None, ZoneKind::Stack, ANIMUS);
            committed(dispatch(
                game,
                id,
                MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.expected_revision,
                    choice: ManaPaymentChoice::Pay(PaymentSelection {
                        floating: vec![0, 1],
                        ..Default::default()
                    }),
                },
            ));
        }
        MagicOutcome::Committed(_) => (),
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
        | MagicOutcome::DecisionAborted) => panic!("cast must commit or offer payment: {other:?}"),
    }
    object_in(game, None, ZoneKind::Stack, ANIMUS);
}

fn assert_entry(game: &MagicEngine, expected: i64) {
    let object = object_in(game, None, ZoneKind::Battlefield, ANIMUS);
    let chars = game.current_characteristics(object).unwrap();
    assert_eq!(chars.power.unwrap().get(), expected);
    assert_eq!(chars.toughness.unwrap().get(), expected + 1);
    let flow = game.state().active_flow_context().unwrap();
    let state = flow.objects().find(|(id, _)| *id == object).unwrap().1;
    let total: i64 = state.counters.values().map(|n| n.get()).sum();
    assert_eq!(total, if expected == 4 { 3 } else { 0 });
    use vizier_content_magic::CounterKind;
    for (kind, count) in [
        (
            CounterKind::PlusOnePlusOne,
            if expected == 4 { 2 } else { 0 },
        ),
        (CounterKind::Lifelink, if expected == 4 { 1 } else { 0 }),
    ] {
        assert_eq!(
            state
                .counters
                .get(&vizier_magic_wire::counter_kind_id(kind))
                .map_or(0, |value| value.get()),
            count,
        );
    }
}

#[test]
fn dust_animus_serialized_roots_read_untapped_land_count_on_resolution() {
    let initial = fixture(BEAR);
    for viewer in [A, B] {
        let mut branch = root(&initial, viewer).expect("serialized independent initial root");
        let mut id = 1000;
        cast(&mut branch, &mut id);
        for at_stack in [A, B] {
            for tap_before_resolution in [false, true] {
                let mut resolution = root(&branch, at_stack).expect("serialized stack root");
                let mut next = 2000;
                if tap_before_resolution {
                    tap(&mut resolution, &mut next, FOREST);
                }
                committed(pass(&mut resolution, &mut next));
                committed(pass(&mut resolution, &mut next));
                let expected = if tap_before_resolution { 2 } else { 4 };
                assert_entry(&resolution, expected);
                for recipient in [A, B] {
                    let after = root(&resolution, recipient).expect("serialized entry root");
                    assert_entry(&after, expected);
                }
            }
        }
    }
}

#[test]
fn dust_animus_hidden_hand_twins_have_identical_opponent_graphs() {
    let first = fixture(BEAR);
    let second = fixture(CAT);
    let mut graphs = Vec::new();
    for game in [&first, &second] {
        root_with_graph(game, A, |graph| {
            assert!(graph.visible_other_hands.is_empty());
            graphs.push(graph.clone());
        })
        .expect("A root with hidden opponent hand");
    }
    assert_eq!(
        graphs[0], graphs[1],
        "hidden identity cannot affect A's view"
    );
}

#[path = "dust_animus_combat.rs"]
mod combat;
#[path = "dust_animus_plot.rs"]
mod plot;

#[test]
fn dust_animus_plot_payment_and_later_cast_survive_both_serialized_roots() {
    plot::run();
}

#[test]
fn dust_animus_flying_and_lifelink_combat_from_serialized_roots() {
    combat::run();
}
