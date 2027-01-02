//! Replay the printed object ballot from each authority's independent root.
use crate::common::{issued, issued_payment, pass, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root, root_with_graph};
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};

pub(super) const A: PlayerId = PlayerId(1);
pub(super) const B: PlayerId = PlayerId(2);
pub(super) const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
pub(super) const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";
const JUDGMENT: &str = "acf4d685-a718-42f7-9a7a-dee069ae8db2";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";

pub(super) fn open(printed: &str, observers: &[(&str, PlayerId)]) -> (MagicEngine, u64) {
    let pack = wire_pack(printed);
    let mut cards = Vec::new();
    let mut add = |oracle: &str, owner, zone| {
        cards.push(PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        });
    };
    for &(observer, player) in observers {
        add(observer, player, ZoneKind::Battlefield);
    }
    add(BEAR, B, ZoneKind::Battlefield);
    add(CRAB, B, ZoneKind::Battlefield);
    for _ in 0..3 {
        add(PLAINS, A, ZoneKind::Battlefield);
    }
    add(JUDGMENT, A, ZoneKind::Hand);
    for player in [A, B] {
        for oracle in [FOREST, PLAINS, FOREST, PLAINS] {
            add(oracle, player, ZoneKind::Library);
        }
    }
    let mut game = MagicEngine::new_puzzle(
        MatchId([88; 16]),
        [88; 32],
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
            break;
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    for viewer in [A, B] {
        root(&game, viewer).unwrap();
    }
    let object = object_in(&game, Some(A), ZoneKind::Hand, JUDGMENT);
    let outcome = issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object });
    if let MagicOutcome::SuspendedPayment(payment) = outcome {
        assert!(matches!(
            issued_payment(&mut game, &payment, ClientCommandId(id)),
            MagicOutcome::Committed(_)
        ));
        id += 1;
    } else {
        assert!(matches!(outcome, MagicOutcome::Committed(_)));
    }
    for viewer in [A, B] {
        root(&game, viewer).unwrap();
    }
    assert!(matches!(
        pass(&mut game, &mut id),
        MagicOutcome::Committed(_)
    ));
    // The start of the resolution is committed with the first question.
    assert!(matches!(
        pass(&mut game, &mut id),
        MagicOutcome::Committed(_)
    ));
    assert!(game.pending_object_group_decision().is_some());
    (game, id)
}

pub(super) fn vote(
    game: &mut MagicEngine,
    id: &mut u64,
    player: PlayerId,
    oracle: &str,
    last: bool,
) {
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "ballot", "public choice");
    }
    let mut copy = root(game, player).unwrap();
    let mut local_id = copy.pending_command_id().unwrap().0;
    *id = game.pending_command_id().unwrap().0;
    for (engine, command_id) in [(&mut copy, &mut local_id), (game, id)] {
        let pending = engine.pending_object_group_decision().expect("ballot");
        assert_eq!(pending.authority, player);
        assert_eq!((pending.minimum, pending.maximum), (1, 1));
        let object = object_in(engine, None, ZoneKind::Battlefield, oracle);
        let answer = pending.choose(vec![object]).unwrap();
        let outcome = issued(engine, command_id, player, &answer);
        if last {
            assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        } else {
            assert!(
                matches!(outcome, MagicOutcome::SuspendedObjectGroup(_)),
                "{outcome:?}"
            );
        }
    }
}

pub(super) fn reject_bad_evidence(game: &MagicEngine) {
    for viewer in [A, B] {
        assert!(
            root_with_graph(game, viewer, |graph| {
                graph.stack[0]
                    .references
                    .triggered
                    .as_mut()
                    .unwrap()
                    .captures
                    .clear();
            })
            .is_err()
        );
        assert!(
            root_with_graph(game, viewer, |graph| {
                let values = &mut graph.stack[0]
                    .references
                    .triggered
                    .as_mut()
                    .unwrap()
                    .captures;
                values.push(values.last().unwrap().clone());
            })
            .is_err()
        );
    }
}
