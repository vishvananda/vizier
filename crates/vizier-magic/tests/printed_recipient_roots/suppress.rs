//! Two overlapping receipts. Both spells have the same controller, but the
//! second waits across two end steps before returning its own group.
use crate::{common, knight};
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, StepKind, TypedValue, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SPELL: &str = "b39651ad-1c05-45f8-b036-536c4d7324c0";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";

fn fixture(caster: PlayerId) -> (MagicEngine, u64) {
    let other = if caster == A { B } else { A };
    let pack = common::wire_pack(include_str!("suppress.jsonl"));
    let mut rows = vec![
        (SPELL, caster, ZoneKind::Hand),
        (SPELL, caster, ZoneKind::Hand),
        (FOREST, caster, ZoneKind::Hand),
        (ISLAND, other, ZoneKind::Hand),
        (PLAINS, other, ZoneKind::Hand),
    ];
    rows.extend(std::iter::repeat_n(
        (SWAMP, caster, ZoneKind::Battlefield),
        6,
    ));
    for owner in [A, B] {
        rows.extend(std::iter::repeat_n((MOUNTAIN, owner, ZoneKind::Library), 4));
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
        MatchId([87; 16]),
        [87; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    advance(&mut game, &mut id, caster, None);
    (game, id)
}

fn advance(game: &mut MagicEngine, id: &mut u64, active: PlayerId, step: Option<StepKind>) {
    for _ in 0..64 {
        let flow = game.state().active_flow_context().unwrap();
        let turn = &flow.flow().turn;
        if turn.normal_turn_player == active
            && turn.step == step
            && (step.is_some() || turn.phase == PhaseKind::PrecombatMain)
        {
            return;
        }
        assert!(matches!(
            common::advance_quietly(game, id),
            MagicOutcome::Committed(_)
        ));
    }
    panic!("expected priority window for {active:?} at {step:?}");
}

fn cast(game: &mut MagicEngine, id: &mut u64, caster: PlayerId, player: PlayerId) {
    let object = knight::object_in(game, Some(caster), ZoneKind::Hand, SPELL);
    assert!(matches!(
        common::issued(game, id, caster, &MagicCommand::CastSpell { object }),
        MagicOutcome::Suspended(_)
    ));
    for viewer in [A, B] {
        common::view_roundtrip_and_root(game, viewer, "Suppress", "targets");
    }
    let mut copy = knight::root(game, caster).expect("target root");
    let mut copy_id = copy.pending_command_id().unwrap().0;
    let answer = copy
        .pending_target_decision()
        .unwrap()
        .choose_single(Target::Player(player))
        .unwrap();
    assert!(matches!(
        common::issued(&mut copy, &mut copy_id, caster, &answer),
        MagicOutcome::SuspendedPayment(_)
    ));
    let pending = game.pending_target_decision().unwrap();
    assert!(pending.choose_single(Target::Object(object)).is_none());
    let command = pending.choose_single(Target::Player(player)).unwrap();
    *id = game.pending_command_id().unwrap().0;
    let MagicOutcome::SuspendedPayment(payment) = common::issued(game, id, caster, &command) else {
        panic!("three mana due");
    };
    for viewer in [A, B] {
        common::view_roundtrip_and_root(game, viewer, "Suppress", "mana");
    }
    let mut copy = knight::root(game, caster).expect("payment root");
    let copy_id = copy.pending_command_id().unwrap();
    let pending = copy.pending_payment().unwrap();
    assert!(matches!(
        common::issued_payment(&mut copy, &pending, copy_id),
        MagicOutcome::Committed(_)
    ));
    *id = game.pending_command_id().unwrap().0;
    assert!(matches!(
        common::issued_payment(game, &payment, ClientCommandId(*id)),
        MagicOutcome::Committed(_)
    ));
    *id += 1;
    for viewer in [A, B] {
        let mut root = knight::root(game, viewer).expect("cast on stack");
        knight::resolve(&mut root, &mut 1000);
        assert!(common::region(&root, player, ZoneKind::Hand).is_empty());
    }
    knight::resolve(game, id);
}

/// The graph contains one opaque occurrence per exiled card and no card
/// definition for either recipient, even for a card that viewer owns.
fn roots(game: &MagicEngine, hidden: [usize; 2], stack: usize) -> [MagicEngine; 2] {
    [A, B].map(|viewer| {
        knight::root_with_graph(game, viewer, |graph| {
            assert_eq!(graph.stack.len(), stack);
            let mut count = [0; 2];
            for row in graph.zones.iter().flat_map(|zone| &zone.cards) {
                if row.representation.is_face_down() {
                    assert!(row.representation.known().is_none());
                    count[usize::from(row.owner == B)] += 1;
                }
            }
            assert_eq!(count, hidden);
        })
        .expect("independent recipient root")
    })
}

fn check_returns(game: &mut MagicEngine, id: &mut u64) {
    advance(game, id, A, Some(StepKind::End));
    roots(game, [1, 2], 0);
    advance(game, id, B, None);
    knight::object_in(game, Some(B), ZoneKind::Hand, MOUNTAIN);
    assert_eq!(common::region(game, B, ZoneKind::Hand).len(), 1);
    roots(game, [1, 2], 0);
    advance(game, id, B, Some(StepKind::End));
    for mut copy in roots(game, [1, 2], 1) {
        knight::resolve(&mut copy, &mut 2000);
        assert!(common::region(&copy, A, ZoneKind::Hand).is_empty());
        assert_eq!(common::region(&copy, B, ZoneKind::Hand).len(), 3);
    }
    knight::resolve(game, id);
    roots(game, [1, 0], 0);
    advance(game, id, A, Some(StepKind::End));
    roots(game, [1, 0], 1);
    knight::resolve(game, id);
    for copy in roots(game, [0, 0], 0) {
        for (player, oracle) in [
            (A, FOREST),
            (B, ISLAND),
            (B, PLAINS),
            (A, MOUNTAIN),
            (B, MOUNTAIN),
        ] {
            knight::object_in(&copy, Some(player), ZoneKind::Hand, oracle);
        }
        assert_eq!(common::region(&copy, A, ZoneKind::Hand).len(), 2);
        assert_eq!(common::region(&copy, B, ZoneKind::Hand).len(), 3);
        assert_eq!(copy.audit_delayed_trigger_effects().count(), 0);
    }
}

#[test]
fn overlapping_hands_keep_private_receipts_and_separate_turns() {
    let (mut game, mut id) = fixture(A);
    roots(&game, [0, 0], 0);
    cast(&mut game, &mut id, A, B);
    roots(&game, [0, 2], 0);
    for viewer in [A, B] {
        let malformed = knight::root_with_graph(&game, viewer, |graph| {
            let waiting = graph
                .effects
                .iter_mut()
                .find(|effect| {
                    matches!(effect.captured.last(), Some(TypedValue::Player(player)) if *player == B)
                })
                .expect("waiting turn player");
            assert_eq!(waiting.controller, Some(A));
            assert_eq!(waiting.captured.len(), 3);
            waiting.captured.pop();
        });
        assert!(malformed.is_err(), "a waiting schedule needs its player");
    }
    cast(&mut game, &mut id, A, A);
    for mut copy in roots(&game, [1, 2], 0) {
        check_returns(&mut copy, &mut 3000);
    }
    check_returns(&mut game, &mut id);
}

#[test]
fn second_seat_cast_waits_for_first_seats_end_step() {
    let (mut game, mut id) = fixture(B);
    cast(&mut game, &mut id, B, A);
    for mut copy in roots(&game, [2, 0], 0) {
        let mut id = 4000;
        advance(&mut copy, &mut id, B, Some(StepKind::End));
        roots(&copy, [2, 0], 0);
        advance(&mut copy, &mut id, A, Some(StepKind::End));
        roots(&copy, [2, 0], 1);
        knight::resolve(&mut copy, &mut id);
        for returned in roots(&copy, [0, 0], 0) {
            knight::object_in(&returned, Some(A), ZoneKind::Hand, ISLAND);
            knight::object_in(&returned, Some(A), ZoneKind::Hand, PLAINS);
            knight::object_in(&returned, Some(B), ZoneKind::Hand, FOREST);
            assert_eq!(common::region(&returned, A, ZoneKind::Hand).len(), 3);
        }
    }
}
