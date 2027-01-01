//! Actual public token identities across a delayed trigger with more
//! members than an enumerated choice can have positions.
use crate::common::{issued, pass, wire_pack};
use crate::knight::{cast_target, object_in, resolve, root, root_with_graph, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{ObjectRole, PhaseKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};

const SOURCE: &str = include_str!("large_arrival_groups.jsonl");
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const MYSTERIO: &str = "40f664d8-4c73-44aa-8fb1-d38771a42520";
const SPAWN: &str = "7c3ff360-461a-44f3-a8f2-eb061b149cf5";
const BOUNCE: &str = "837182db-1bf3-4a2c-bd01-1af9d9873561";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";

fn fixture() -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCE);
    let mut rows = vec![(MYSTERIO, A, ZoneKind::Hand), (BOUNCE, A, ZoneKind::Hand)];
    rows.extend(std::iter::repeat_n((SPAWN, A, ZoneKind::Battlefield), 64));
    rows.extend(std::iter::repeat_n((ISLAND, A, ZoneKind::Battlefield), 5));
    for owner in [A, B] {
        rows.extend(std::iter::repeat_n((BEAR, owner, ZoneKind::Library), 3));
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
        MatchId([94; 16]),
        [94; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    loop {
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            return (game, id);
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
}

fn count(game: &MagicEngine) -> usize {
    game.state()
        .active_flow_context()
        .unwrap()
        .objects()
        .filter(|(_, row)| row.is_token() && matches!(row.role, ObjectRole::Permanent(_)))
        .count()
}

#[test]
fn both_roots_resolve_one_trigger_for_65_created_members() {
    let (mut game, mut id) = fixture();
    tap_mana(&mut game, &mut id, A, ISLAND, 4);
    let object = object_in(&game, Some(A), ZoneKind::Hand, MYSTERIO);
    let cast = issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object });
    crate::common::finish_payment(&mut game, &mut id, cast);
    resolve(&mut game, &mut id);
    resolve(&mut game, &mut id);
    assert_eq!(count(&game), 65);
    for viewer in [A, B] {
        let mut waiting = root(&game, viewer).expect("waiting receipt");
        let mut next = 1000;
        let source = object_in(&waiting, None, ZoneKind::Battlefield, MYSTERIO);
        tap_mana(&mut waiting, &mut next, A, ISLAND, 1);
        cast_target(&mut waiting, &mut next, A, BOUNCE, source);
        resolve(&mut waiting, &mut next);
        assert_eq!(count(&waiting), 65);
        assert_eq!(waiting.audit_delayed_trigger_effects().count(), 0);
        let mut stacked = root_with_graph(&waiting, viewer, |graph| {
            assert_eq!(graph.stack.len(), 1);
            let trigger = graph.stack[0].references.triggered.as_ref().unwrap();
            assert_eq!(trigger.captures.len(), 65);
        })
        .expect("stacked receipt");
        let malformed = root_with_graph(&waiting, viewer, |graph| {
            let trigger = graph.stack[0].references.triggered.as_mut().unwrap();
            trigger.captures[64] = trigger.captures[0].clone();
        });
        assert!(malformed.is_err());
        resolve(&mut stacked, &mut 2000);
        assert_eq!(count(&stacked), 0);
        let flow = stacked.state().active_flow_context().unwrap();
        assert_eq!(
            flow.objects()
                .filter(|(_, row)| matches!(row.role, ObjectRole::Permanent(_)))
                .count(),
            69
        );
    }
}
