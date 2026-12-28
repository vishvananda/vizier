//! Optional waterbend in hand must not interrupt an unrelated land play.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::common::{pass, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root_with_graph};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const WATER: &str = "7d3a0216-871b-4c1b-adb1-de99b832f577";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const BEARS: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const SOURCES: &str = include_str!("waterbend_preview-sources.jsonl");

fn fixture(helper: bool) -> MagicEngine {
    let pack = wire_pack(SOURCES);
    let mut rows = vec![
        (WATER, A, ZoneKind::Hand),
        (FOREST, A, ZoneKind::Hand),
        (ISLAND, B, ZoneKind::Hand),
    ];
    if helper {
        rows.push((BEARS, A, ZoneKind::Battlefield));
    }
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((FOREST, player, ZoneKind::Library), 4));
    }
    let cards = rows
        .into_iter()
        .map(|(id, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(id).expect("printed definition"),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([223; 16]),
        [223; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("puzzle");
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

#[test]
fn optional_waterbend_held_land_play_survives_both_serialized_roots() {
    for helper in [true, false] {
        let live = fixture(helper);
        for viewer in [A, B] {
            view_roundtrip_and_root(&live, viewer, "waterbend_preview", "before land");
            let mut game = root_with_graph(&live, viewer, |graph| {
                assert!(
                    graph.visible_other_hands.is_empty(),
                    "opposing hand is private"
                );
            })
            .expect("independent priority root");
            let forest = object_in(&game, Some(A), ZoneKind::Hand, FOREST);
            let command = MagicCommand::PlayLand { object: forest };
            let mut projection = ViewerProjection::for_player_view(A, 7);
            let action = game
                .player_view_action_for_command(&mut projection, A, &command)
                .expect("land play capability");
            let bytes = vizier_magic_wire::encode_recipient_action(&action);
            let decoded = vizier_magic_wire::decode_recipient_action(&bytes).expect("action wire");
            assert_eq!(decoded, action);
            assert!(
                game.player_view_dispatch(
                    &mut ViewerProjection::for_player_view(B, 7),
                    &decoded,
                    ActorId(102),
                    ClientCommandId(100)
                )
                .is_err(),
                "wrong authority"
            );
            let (meta, bound) = game
                .player_view_dispatch(
                    &mut projection,
                    &decoded,
                    ActorId(101),
                    ClientCommandId(100),
                )
                .expect("issued land play");
            assert_eq!(bound, command);
            let outcome = game.submit(meta, bound);
            assert!(
                matches!(outcome, MagicOutcome::Committed(_)),
                "land play with helper={helper}: {outcome:?}"
            );
            assert!(
                game.player_view_dispatch(
                    &mut projection,
                    &decoded,
                    ActorId(101),
                    ClientCommandId(101)
                )
                .is_err(),
                "stale land play capability"
            );
            object_in(&game, None, ZoneKind::Battlefield, FOREST);
            object_in(&game, Some(A), ZoneKind::Hand, WATER);
            object_in(&game, Some(B), ZoneKind::Hand, ISLAND);
            if helper {
                object_in(&game, None, ZoneKind::Battlefield, BEARS);
            }
            for recipient in [A, B] {
                view_roundtrip_and_root(&game, recipient, "waterbend_preview", "after land");
            }
        }
    }
}

#[test]
fn printed_waterbend_payment_resumes_from_decoded_authority_root() {
    use crate::common::submit;
    use crate::knight::{root, tap_mana};
    use vizier_core::Hash256;
    use vizier_magic_wire::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
    use vizier_magic_wire::state::{CardLikeRepresentation, ModeId, ObjectRole};
    use vizier_magic_wire::{
        PaymentOutcomeScope, PaymentPlanningLimits, RecipientPaymentFactsSource, SemanticLocation,
        SemanticRegionHandle, SimulationActionKind,
    };

    const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
    let swamp = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/game/testdata/printed-knight-hexproof-sources.jsonl"
    ))
    .lines()
    .find(|line| line.contains(SWAMP))
    .expect("printed Swamp");
    let source = format!("{SOURCES}\n{swamp}");
    let pack = wire_pack(&source);
    let mut rows = vec![
        (WATER, A, ZoneKind::Hand),
        (ISLAND, B, ZoneKind::Hand),
        (FOREST, A, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n((SWAMP, A, ZoneKind::Battlefield), 2));
    rows.extend(std::iter::repeat_n((BEARS, A, ZoneKind::Battlefield), 4));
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
        MatchId([224; 16]),
        [224; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    for _ in 0..20 {
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            break;
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    tap_mana(&mut game, &mut id, A, SWAMP, 2);
    tap_mana(&mut game, &mut id, A, FOREST, 1);
    let spell = object_in(&game, Some(A), ZoneKind::Hand, WATER);
    let outcome = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::CastSpell { object: spell },
    );
    let MagicOutcome::SuspendedModes(choice) = outcome else {
        panic!("optional waterbend: {outcome:?}")
    };
    let answer = choice
        .choose_modes(vec![ModeId(2)])
        .expect("pay optional waterbend");
    let outcome = submit(&mut game, &mut id, A, answer);
    assert!(
        matches!(outcome, MagicOutcome::SuspendedPayment(_)),
        "payment pending: {outcome:?}"
    );
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "waterbend", "pending payment");
    }
    let mut payer = root(&game, A).expect("independent authorized payment root");
    let pending = payer.pending_payment().expect("restored payment");
    assert_eq!(pending.player, A);
    let mut projection = ViewerProjection::for_player_view(A, 7);
    let cursor = ObservationCursor::new(
        StreamScope {
            session: payer.match_id().0,
            recipient: A,
            rules: payer.card_pack().ruleset().hash(),
            content: payer.card_pack().canonical_hash(),
            schema: CURSOR_SCHEMA,
        },
        Position {
            sequence: 0,
            digest: Hash256::ZERO,
        },
    )
    .unwrap();
    let view = payer
        .player_view(&mut projection, cursor, |player, kind| {
            Some(SemanticLocation {
                region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .expect("issued payment view");
    let view_bytes = vizier_magic_wire::encode_player_view(&view).expect("encode payment view");
    let view = vizier_magic_wire::decode_player_view(&view_bytes, payer.card_pack())
        .expect("decode payment view");
    let request = view
        .recipient()
        .search_request(&RecipientPaymentFactsSource, &[], 1, [0; 32]);
    let report = vizier_magic_wire::plan_recipient_payment(
        payer.card_pack(),
        &request,
        PaymentPlanningLimits {
            outcome_scope: PaymentOutcomeScope::CostBoundary,
            ..Default::default()
        },
    )
    .expect("recipient payment planning");
    let plan = report.plan.expect("complete waterbend payment plan");
    let [action] = plan.decision.steps.as_slice() else {
        panic!("expected one complete payment")
    };
    assert!(
        matches!(&action.kind, SimulationActionKind::Pay(_)),
        "planner must return an explicit payment"
    );
    let bytes = vizier_magic_wire::encode_recipient_action(action);
    let decoded =
        vizier_magic_wire::decode_recipient_action(&bytes).expect("decoded payment capability");
    assert_eq!(&decoded, action);
    let pending_id = payer.pending_command_id().unwrap().0;
    assert!(
        payer
            .player_view_dispatch(
                &mut ViewerProjection::for_player_view(B, 7),
                &decoded,
                ActorId(102),
                ClientCommandId(pending_id)
            )
            .is_err(),
        "opponent cannot dispatch payment"
    );
    let (meta, bound) = payer
        .player_view_dispatch(
            &mut projection,
            &decoded,
            ActorId(101),
            ClientCommandId(pending_id),
        )
        .expect("authorized payment dispatch");
    assert!(
        matches!(
            &bound,
            MagicCommand::ChoosePayment {
                choice: vizier_magic_wire::ManaPaymentChoice::Pay(_),
                ..
            }
        ),
        "planner must dispatch a native explicit Pay"
    );
    assert!(
        payer
            .player_view_action_for_command(&mut ViewerProjection::for_player_view(B, 7), B, &bound)
            .is_err(),
        "opponent cannot bind payment"
    );
    let result = payer.submit(meta, bound);
    assert!(
        matches!(result, MagicOutcome::Committed(_)),
        "issued waterbend payment: {result:?}"
    );
    assert!(
        payer
            .player_view_dispatch(
                &mut projection,
                &decoded,
                ActorId(101),
                ClientCommandId(pending_id + 1)
            )
            .is_err(),
        "payment capability is stale"
    );
    object_in(&payer, None, ZoneKind::Stack, WATER);
    object_in(&payer, Some(B), ZoneKind::Hand, ISLAND);
    let flow = payer.state().active_flow_context().unwrap();
    let definition = payer.card_pack().id_for_oracle(BEARS).unwrap();
    let mut tapped = 0;
    for (_, state) in flow.objects() {
        if state
            .representation
            .card_like()
            .and_then(CardLikeRepresentation::card_definition)
            == Some(definition)
            && let ObjectRole::Permanent(permanent) = &state.role
            && permanent.base_controller == A
            && permanent.tapped
        {
            tapped += 1;
        }
    }
    assert_eq!(
        tapped, 4,
        "all four waterbend helpers pay the additional cost"
    );
    for viewer in [A, B] {
        view_roundtrip_and_root(&payer, viewer, "waterbend", "paid spell");
        let mut continuation = root(&payer, viewer).expect("independent paid-spell root");
        let mut continuation_id = 5000 + u64::from(viewer.0) * 100;
        for _ in 0..2 {
            let result = pass(&mut continuation, &mut continuation_id);
            assert!(
                matches!(result, MagicOutcome::Committed(_)),
                "spell resolution: {result:?}"
            );
        }
        assert_eq!(
            crate::common::region(&continuation, A, ZoneKind::Graveyard).len(),
            5,
            "the resolved spell and four -2/-2 creatures go to the graveyard"
        );
    }
}
