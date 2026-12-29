//! Venerated Teacher's printed entry trigger across recipient roots.
use crate::common::{issued, issued_payment, pass, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root, root_with_graph, tap_mana};
use vizier_content_magic::CounterKind;
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};

const SOURCES: &str = include_str!("venerated_teacher-sources.jsonl");
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const TEACHER: &str = "be118a2d-a27e-4174-86db-d9a2d304da2f";
const KNIGHT: &str = "5045cfc3-ea63-4e0d-bf6a-bdeaf841ae3c";
const OUTRIDER: &str = "4c03e0db-ce26-41f6-a12c-861a919e52fb";
const ADEPT: &str = "d63725af-be6d-4f91-b5c8-04df82d6f805";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const CAT: &str = "c623bc4b-7fc1-4bc1-84e9-71c301dd402f";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";

fn fixture(hidden: &str) -> MagicEngine {
    let pack = wire_pack(SOURCES);
    let mut rows = vec![
        (TEACHER, A, ZoneKind::Hand),
        (hidden, B, ZoneKind::Hand),
        (KNIGHT, A, ZoneKind::Battlefield),
        (OUTRIDER, A, ZoneKind::Battlefield),
        (ADEPT, B, ZoneKind::Battlefield),
        (BEAR, A, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n((ISLAND, A, ZoneKind::Battlefield), 3));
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
    while {
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
        turn.phase != PhaseKind::PrecombatMain || turn.step.is_some()
    } {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    game
}

fn stack_count(game: &MagicEngine) -> usize {
    let flow = game.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(ZoneKind::Stack, None).unwrap())
        .unwrap()
        .len()
}

fn assert_creature(game: &MagicEngine, oracle: &str, levels: i64, pt: (i64, i64)) {
    let object = object_in(game, None, ZoneKind::Battlefield, oracle);
    let chars = game.current_characteristics(object).unwrap();
    assert_eq!(
        (chars.power.unwrap().get(), chars.toughness.unwrap().get()),
        pt
    );
    let flow = game.state().active_flow_context().unwrap();
    let state = flow.objects().find(|(id, _)| *id == object).unwrap().1;
    assert_eq!(
        state
            .counters
            .get(&vizier_magic_wire::counter_kind_id(CounterKind::Level))
            .map_or(0, |count| count.get()),
        levels
    );
    assert_eq!(
        state
            .counters
            .values()
            .map(|count| count.get())
            .sum::<i64>(),
        levels
    );
}

fn assert_board(game: &MagicEngine, resolved: bool) {
    assert_creature(
        game,
        KNIGHT,
        if resolved { 2 } else { 0 },
        if resolved { (2, 3) } else { (2, 2) },
    );
    assert_creature(
        game,
        OUTRIDER,
        if resolved { 2 } else { 0 },
        if resolved { (2, 6) } else { (1, 2) },
    );
    assert_creature(game, ADEPT, 0, (1, 1));
    assert_creature(game, BEAR, 0, (2, 2));
}

fn cast_teacher(game: &mut MagicEngine, id: &mut u64) {
    tap_mana(game, id, A, ISLAND, 3);
    let spell = object_in(game, Some(A), ZoneKind::Hand, TEACHER);
    let outcome = issued(game, id, A, &MagicCommand::CastSpell { object: spell });
    match outcome {
        MagicOutcome::Committed(_) => (),
        MagicOutcome::SuspendedPayment(payment) => {
            for viewer in [A, B] {
                view_roundtrip_and_root(game, viewer, "venerated-teacher", "payment");
            }
            let mut payer = root(game, A).expect("payer continuation root");
            let pending = payer.pending_payment().expect("restored payment");
            let command_id = payer.pending_command_id().unwrap();
            assert!(matches!(
                issued_payment(&mut payer, &pending, command_id),
                MagicOutcome::Committed(_)
            ));
            object_in(&payer, None, ZoneKind::Stack, TEACHER);
            let command_id = game.pending_command_id().unwrap();
            assert_eq!(command_id, ClientCommandId(*id));
            assert!(matches!(
                issued_payment(game, &payment, command_id),
                MagicOutcome::Committed(_)
            ));
            *id += 1;
        }
        other => panic!("teacher cast: {other:?}"),
    }
    object_in(game, None, ZoneKind::Stack, TEACHER);
    assert_eq!(stack_count(game), 1);
    assert_board(game, false);
}

fn resolve_top(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..2 {
        assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    }
}

#[test]
fn printed_venerated_teacher_entry_resolves_through_both_recipient_roots() {
    let initial = fixture(CAT);
    assert_board(&initial, false);
    let mut native = initial.clone();
    let mut native_id = 5000;
    cast_teacher(&mut native, &mut native_id);
    resolve_top(&mut native, &mut native_id);
    assert_eq!(stack_count(&native), 1);
    assert_board(&native, false);
    resolve_top(&mut native, &mut native_id);
    assert_eq!(stack_count(&native), 0);
    assert_board(&native, true);
    for viewer in [A, B] {
        let mut casting = root(&initial, viewer).expect("initial recipient root");
        assert_board(&casting, false);
        let mut id = 1000;
        cast_teacher(&mut casting, &mut id);
        for stack_viewer in [A, B] {
            let mut entry = root(&casting, stack_viewer).expect("paid spell root");
            assert_eq!(stack_count(&entry), 1);
            assert_board(&entry, false);
            let mut entry_id = 2000;
            resolve_top(&mut entry, &mut entry_id);
            object_in(&entry, None, ZoneKind::Battlefield, TEACHER);
            assert_eq!(stack_count(&entry), 1, "one entry trigger");
            assert_board(&entry, false);
            for trigger_viewer in [A, B] {
                let mut trigger = root(&entry, trigger_viewer).expect("trigger continuation root");
                assert_eq!(stack_count(&trigger), 1);
                assert_board(&trigger, false);
                let mut trigger_id = 3000;
                resolve_top(&mut trigger, &mut trigger_id);
                assert_eq!(stack_count(&trigger), 0);
                assert_board(&trigger, true);
                for final_viewer in [A, B] {
                    let final_root = root(&trigger, final_viewer).expect("resolved root");
                    assert_board(&final_root, true);
                }
            }
        }
    }
    assert_board(&initial, false);
}

#[test]
fn printed_venerated_teacher_opponent_hand_identity_is_private() {
    let mut twins = [fixture(BEAR), fixture(CAT)];
    for stage in 0..2 {
        let mut graphs = Vec::new();
        for game in &mut twins {
            if stage == 1 {
                let mut id = 4000;
                cast_teacher(game, &mut id);
            }
            root_with_graph(game, A, |graph| {
                assert!(graph.visible_other_hands.is_empty());
                graphs.push(graph.clone());
            })
            .expect("recipient root with hidden opposing hand");
            root_with_graph(game, B, |graph| {
                assert!(graph.visible_other_hands.is_empty());
            })
            .expect("opponent root with concealed hand");
        }
        assert_eq!(graphs[0], graphs[1]);
    }
}
