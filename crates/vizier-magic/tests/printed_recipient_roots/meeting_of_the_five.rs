//! Meeting's restricted mana survives checkpoint and each recipient root.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::common::{finish_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root_with_graph, tap_mana};
use vizier_core::{ActorId, ClientCommandId, Hash256, MatchId, PlayerId};
use vizier_magic_wire::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    CommandRejection, MagicCommand, MagicEngine, MagicOutcome, PaymentOutcomeScope,
    PaymentPlanningLimits, PuzzleCard, PuzzleSetup, RecipientPaymentFactsSource, SemanticLocation,
    SemanticRegionHandle, ViewerProjection, plan_recipient_payment_with_picks,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const MEETING: &str = "60fc4c2d-1bf9-4c9a-a240-ab9b1c9c6817";
const THREE: &str = "809edfed-89a9-4327-b7db-1bcec63f3e66";
const TWO: &str = "a35c2e20-eb90-4132-b65f-be1fcb569819";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const SOURCE: &str = include_str!("meeting-of-the-five-sources.jsonl");

fn fixture() -> MagicEngine {
    let pack = wire_pack(SOURCE);
    let mut rows = vec![
        (MEETING, A, ZoneKind::Hand),
        (THREE, A, ZoneKind::Hand),
        (TWO, A, ZoneKind::Hand),
        (FOREST, A, ZoneKind::Hand),
        (BEAR, B, ZoneKind::Hand),
        (PLAINS, A, ZoneKind::Battlefield),
        (ISLAND, A, ZoneKind::Battlefield),
        (SWAMP, A, ZoneKind::Battlefield),
        (MOUNTAIN, A, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n((FOREST, A, ZoneKind::Battlefield), 4));
    rows.extend(std::iter::repeat_n((FOREST, A, ZoneKind::Library), 12));
    rows.extend(std::iter::repeat_n((FOREST, B, ZoneKind::Library), 4));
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
        MatchId([196; 16]),
        [196; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    while game
        .state()
        .active_flow_context()
        .unwrap()
        .flow()
        .turn
        .phase
        != PhaseKind::PrecombatMain
        || game
            .state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .step
            .is_some()
    {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    game
}

fn rooted(game: &MagicEngine, viewer: PlayerId) -> MagicEngine {
    view_roundtrip_and_root(game, viewer, "meeting", "restricted mana");
    root_with_graph(game, viewer, |graph| {
        assert!(!graph.recipient_hand.is_empty());
        assert!(graph.visible_other_hands.is_empty());
    })
    .expect("independent recipient root")
}

fn issue(game: &mut MagicEngine, id: &mut u64, command: &MagicCommand) -> MagicOutcome {
    let cursor = ObservationCursor::new(
        StreamScope {
            session: game.match_id().0,
            recipient: A,
            rules: game.card_pack().ruleset().hash(),
            content: game.card_pack().canonical_hash(),
            schema: CURSOR_SCHEMA,
        },
        Position {
            sequence: 0,
            digest: Hash256::ZERO,
        },
    )
    .unwrap();
    let mut projection = ViewerProjection::for_player_view(A, 7);
    game.player_view(&mut projection, cursor, |player, kind| {
        Some(SemanticLocation {
            region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
            container: None,
        })
    })
    .unwrap();
    let action = game
        .player_view_action_for_command(&mut projection, A, command)
        .expect("payer action");
    assert!(
        game.player_view_action_for_command(
            &mut ViewerProjection::for_player_view(B, 7),
            B,
            command
        )
        .is_err()
    );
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
        .expect("payer dispatch");
    assert_eq!(&bound, command);
    let outcome = game.submit(meta, bound);
    if matches!(outcome, MagicOutcome::Committed(_)) {
        *id += 1;
    }
    outcome
}

fn finish_issued_payment(game: &mut MagicEngine, id: &mut u64, outcome: MagicOutcome) {
    match outcome {
        MagicOutcome::Committed(_) => {}
        MagicOutcome::SuspendedPayment(payment) => {
            *id = game.pending_command_id().unwrap().0;
            view_roundtrip_and_root(game, A, "meeting", "pending payment");
            view_roundtrip_and_root(game, B, "meeting", "pending payment");
            let cursor = ObservationCursor::new(
                StreamScope {
                    session: game.match_id().0,
                    recipient: A,
                    rules: game.card_pack().ruleset().hash(),
                    content: game.card_pack().canonical_hash(),
                    schema: CURSOR_SCHEMA,
                },
                Position {
                    sequence: 0,
                    digest: Hash256::ZERO,
                },
            )
            .unwrap();
            let mut projection = ViewerProjection::for_player_view(A, 7);
            let view = game
                .player_view(&mut projection, cursor, |player, kind| {
                    Some(SemanticLocation {
                        region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                        container: None,
                    })
                })
                .unwrap();
            let bytes = vizier_magic_wire::encode_player_view(&view).unwrap();
            let decoded = vizier_magic_wire::decode_player_view(&bytes, game.card_pack()).unwrap();
            assert_eq!(decoded, view);
            assert_eq!(payment.authority, A);
            let source = RecipientPaymentFactsSource;
            let report = plan_recipient_payment_with_picks(
                game.card_pack(),
                &decoded.recipient().search_request(&source, &[], 1, [0; 32]),
                decoded.view(),
                &[],
                PaymentPlanningLimits {
                    outcome_scope: PaymentOutcomeScope::CostBoundary,
                    work_per_transition: 4096,
                    ..PaymentPlanningLimits::default()
                },
            )
            .expect("recipient payment planning");
            let plan = report.plan.expect("complete recipient payment");
            let [action] = plan.decision.steps.as_slice() else {
                panic!("expected one complete payment");
            };
            let bytes = vizier_magic_wire::encode_recipient_action(action);
            let action = vizier_magic_wire::decode_recipient_action(&bytes).unwrap();
            let (meta, command) = game
                .player_view_dispatch(&mut projection, &action, ActorId(101), ClientCommandId(*id))
                .expect("recipient payment dispatch");
            let result = game.submit(meta, command);
            if matches!(result, MagicOutcome::Committed(_)) {
                *id += 1;
            }
            assert!(
                matches!(result, MagicOutcome::Committed(_)),
                "recipient payment: {result:?}"
            );
        }
        MagicOutcome::SuspendedValueChoice(_)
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
        | MagicOutcome::DecisionAborted
        | MagicOutcome::WorkYield(_)
        | MagicOutcome::Faulted(_) => panic!("recipient cast: {outcome:?}"),
    }
}

#[test]
fn meeting_mana_checkpoint_and_both_recipient_roots_keep_exact_color_count() {
    let mut game = fixture();
    let mut id = 1000;
    for land in [PLAINS, ISLAND, SWAMP, MOUNTAIN] {
        tap_mana(&mut game, &mut id, A, land, 1);
    }
    tap_mana(&mut game, &mut id, A, FOREST, 4);
    let meeting = object_in(&game, Some(A), ZoneKind::Hand, MEETING);
    let outcome = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::CastSpell { object: meeting },
    );
    finish_payment(&mut game, &mut id, outcome);
    resolve(&mut game, &mut id);
    let bytes = vizier_magic_wire::encode_checkpoint_bytes(&game);
    let restored = vizier_magic_wire::decode_checkpoint_bytes(&bytes, game.card_pack().clone())
        .expect("checkpoint with restricted mana");
    for viewer in [A, B] {
        let origin = rooted(&restored, viewer);
        for (oracle, allowed) in [(THREE, true), (TWO, false)] {
            let mut branch = rooted(&origin, viewer);
            let mut next = 2000;
            let object = object_in(&branch, Some(A), ZoneKind::Hand, oracle);
            let command = MagicCommand::CastSpell { object };
            let outcome = if allowed {
                issue(&mut branch, &mut next, &command)
            } else {
                submit(&mut branch, &mut next, A, command)
            };
            if allowed {
                finish_issued_payment(&mut branch, &mut next, outcome);
                object_in(&branch, None, ZoneKind::Stack, THREE);
                for recipient in [A, B] {
                    rooted(&branch, recipient);
                }
            } else {
                assert!(
                    matches!(outcome, MagicOutcome::Rejected(CommandRejection::CannotPay)),
                    "two-color spell: {outcome:?}"
                );
                object_in(&branch, Some(A), ZoneKind::Hand, TWO);
            }
            object_in(&branch, Some(A), ZoneKind::Hand, FOREST);
            object_in(&branch, Some(B), ZoneKind::Hand, BEAR);
        }
    }
}
