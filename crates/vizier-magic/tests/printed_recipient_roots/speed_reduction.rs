//! CR 603.3d, 608.2b, 608.2h and 702.179. Seed public speed once, then
//! continue the printed ability independently from both unmodified views.
use crate::common::{issued, issued_payment, pass, region, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root, root_with_graph, tap_mana};
use vizier_core::{Hash256, MatchId, PlayerId};
use vizier_magic_wire::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, OpenDecision, PuzzleCard, PuzzleSetup,
    SemanticLocation, SemanticRegionHandle, Target, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const HARRIER: &str = "23102d8a-3a93-4e83-af5b-401c85ba9dbc";
const SKIFF: &str = "f2c43b85-8c42-4b23-84c2-bec8d6230039";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const AXE: &str = "452e3f5f-ce17-4682-966b-5cc100210aee";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";

fn board() -> MagicEngine {
    let pack = wire_pack(include_str!("speed_reduction.jsonl"));
    let mut rows = vec![
        (HARRIER, A, ZoneKind::Hand),
        (SHOCK, A, ZoneKind::Hand),
        (MOUNTAIN, A, ZoneKind::Battlefield),
        (BEAR, A, ZoneKind::Battlefield),
        (SKIFF, B, ZoneKind::Battlefield),
        (AXE, B, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n((ISLAND, A, ZoneKind::Battlefield), 5));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((ISLAND, player, ZoneKind::Library), 4));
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
        MatchId([78; 16]),
        [78; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    loop {
        let context = game.state().active_flow_context().unwrap();
        let turn = &context.flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            return game;
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
}

fn check(game: &MagicEngine, speeds: [u8; 2], field: usize, stack: usize, hands: [usize; 2]) {
    for (index, viewer) in [A, B].into_iter().enumerate() {
        let graph = game.semantic_reference_graph(viewer).unwrap();
        let public = game.project(viewer);
        assert_eq!(graph.battlefield.len(), field);
        assert_eq!(graph.stack.len(), stack);
        assert_eq!(graph.recipient_hand.len(), hands[index]);
        for (seat, player) in [A, B].into_iter().enumerate() {
            let state = graph
                .players
                .iter()
                .find(|state| state.id == player)
                .unwrap();
            assert_eq!(state.speed, speeds[seat]);
            let visible = public
                .players
                .iter()
                .find(|state| state.id == player)
                .unwrap();
            assert_eq!(visible.speed, speeds[seat]);
            assert_eq!(usize::try_from(visible.hand_size).unwrap(), hands[seat]);
        }
    }
}

fn target_wait(game: &MagicEngine, viewer: PlayerId) {
    let cursor = ObservationCursor::new(
        StreamScope {
            session: game.match_id().0,
            recipient: viewer,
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
    let mut projection = ViewerProjection::for_player_view(viewer, 7);
    let view = game
        .player_view(&mut projection, cursor, |seat, kind| {
            Some(SemanticLocation {
                region: SemanticRegionHandle(u64::from(seat.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .unwrap();
    let bytes = vizier_magic_wire::encode_player_view(&view).unwrap();
    let decoded = vizier_magic_wire::decode_player_view(&bytes, game.card_pack()).unwrap();
    assert_eq!(view, decoded);
    let graph = decoded.recipient().graph();
    assert!(graph.pending);
    assert_eq!(graph.decision_control.unwrap().authority, A);
    assert_eq!(decoded.view().decision.is_some(), viewer == A);
    if viewer == B {
        assert!(graph.pending_targets.is_none());
    }
}

fn choose(game: &mut MagicEngine, id: &mut u64, target: &str, entering: bool) -> MagicOutcome {
    let Some(OpenDecision::Targets(pending)) = game.open_decision() else {
        panic!("expected target selection");
    };
    assert_eq!(pending.authority, A);
    let object = |oracle| Target::Object(object_in(game, None, ZoneKind::Battlefield, oracle));
    if entering {
        let [group] = pending.groups.as_slice() else {
            panic!("one target group");
        };
        assert_eq!((group.minimum, group.maximum), (1, 1));
        assert_eq!(group.legal_targets.len(), 2);
        assert!(group.legal_targets.contains(&object(BEAR)));
        assert!(group.legal_targets.contains(&object(SKIFF)));
        assert!(!group.legal_targets.contains(&object(HARRIER)));
        assert!(!group.legal_targets.contains(&object(AXE)));
    }
    let command = pending.choose_single(object(target)).unwrap();
    *id = game.pending_command_id().unwrap().0;
    issued(game, id, A, &command)
}

fn pay(game: &mut MagicEngine, id: &mut u64, outcome: MagicOutcome) {
    if let MagicOutcome::SuspendedPayment(payment) = outcome {
        for viewer in [A, B] {
            view_roundtrip_and_root(game, viewer, "speed", "payment");
        }
        let pending = game.pending_command_id().unwrap();
        let result = issued_payment(game, &payment, pending);
        assert!(matches!(result, MagicOutcome::Committed(_)));
        *id = pending.0 + 1;
    } else {
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
}

fn play(board: &MagicEngine, speeds: [u8; 2], target: &str, expected: u8, invalidate: bool) {
    let initial = root_with_graph(board, A, |graph| {
        for player in &mut graph.players {
            player.speed = speeds[usize::from(player.id == B)];
        }
        // A owns the only creature, but B controls it when Harrier enters.
        let bear = graph
            .battlefield
            .iter_mut()
            .find(|row| row.characteristics.power.is_some() && row.owner == A)
            .unwrap();
        bear.characteristics.controller = Some(B);
        bear.permanent.as_mut().unwrap().base_controller = B;
    })
    .unwrap();
    let hands = [A, B].map(|seat| region(&initial, seat, ZoneKind::Hand).len());
    check(&initial, speeds, 9, 0, hands);
    for viewer in [A, B] {
        let mut game = root(&initial, viewer).unwrap();
        let mut id = 500;
        tap_mana(&mut game, &mut id, A, ISLAND, 5);
        let object = object_in(&game, Some(A), ZoneKind::Hand, HARRIER);
        let cast = issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object });
        pay(&mut game, &mut id, cast);
        let on_stack = [hands[0] - 1, hands[1]];
        check(&game, speeds, 9, 1, on_stack);
        for seat in [A, B] {
            view_roundtrip_and_root(&game, seat, "speed", "cast");
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_) | MagicOutcome::Suspended(_)
        ));
        for seat in [A, B] {
            target_wait(&game, seat);
        }
        assert!(matches!(
            choose(&mut game, &mut id, target, true),
            MagicOutcome::Committed(_)
        ));
        check(&game, speeds, 10, 1, on_stack);
        let mut copy = root(&game, viewer).unwrap();
        id = 900;
        let mut after = on_stack;
        if invalidate {
            let shock = object_in(&copy, Some(A), ZoneKind::Hand, SHOCK);
            let cast = issued(
                &mut copy,
                &mut id,
                A,
                &MagicCommand::CastSpell { object: shock },
            );
            assert!(matches!(cast, MagicOutcome::Suspended(_)));
            let result = choose(&mut copy, &mut id, BEAR, false);
            pay(&mut copy, &mut id, result);
            resolve(&mut copy, &mut id);
            after[0] -= 1;
            check(&copy, speeds, 9, 1, after);
            object_in(&copy, Some(A), ZoneKind::Graveyard, BEAR);
        } else {
            after[usize::from(target == SKIFF)] += 1;
        }
        resolve(&mut copy, &mut id);
        check(&copy, [speeds[0], expected], 9, 0, after);
        let owner = if target == SKIFF { B } else { A };
        let zone = if invalidate {
            ZoneKind::Graveyard
        } else {
            ZoneKind::Hand
        };
        object_in(&copy, Some(owner), zone, target);
        for seat in [A, B] {
            let restored = root(&copy, seat).unwrap();
            check(&restored, [speeds[0], expected], 9, 0, after);
        }
    }
}

#[test]
fn controller_leads_after_return_to_a_different_owner() {
    let game = board();
    play(&game, [2, 4], BEAR, 3, false);
    play(&game, [1, 2], SKIFF, 1, false);
}

#[test]
fn tie_trailing_floor_and_illegal_target_leave_speed_unchanged() {
    let game = board();
    play(&game, [3, 3], BEAR, 3, false);
    play(&game, [4, 2], SKIFF, 2, false);
    play(&game, [0, 1], BEAR, 1, false);
    play(&game, [1, 4], BEAR, 4, true);
}
