//! The new target of the copy that the second player of a loop makes.
use crate::common::{issued, issued_payment, pass, wire_pack};
use crate::knight::{object_in, root};
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{
    PhaseKind, PlayerTopology, RegionPlacement, SeatId, TopologyDescriptor, ZoneKind,
};
use vizier_magic_wire::{
    EditorTurnBoundary, EditorTurnHistory, EditorZone, MagicCommand, MagicEngine, MagicOutcome,
    PositionEdit, SimulationError, Target,
};

const SOURCE: &str = include_str!("copy_in_a_loop.jsonl");
const HIVE: &str = "f97e405d-4c24-4d4d-9e19-e349c073113c";
const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const C: PlayerId = PlayerId(3);

/// Three players. A holds the enchantment and B an instant with its land.
fn open() -> MagicEngine {
    let pack = wire_pack(SOURCE);
    let mut topology = TopologyDescriptor::standard_two_player([A, B], 20_i64.into());
    topology.players.push(PlayerTopology {
        seat: SeatId(2),
        player: C,
        starting_life: 20_i64.into(),
    });
    let decks = topology
        .players
        .iter()
        .map(|p| (p.player, vec![pack.id_for_oracle(ISLAND).unwrap(); 4]))
        .collect();
    let game =
        MagicEngine::new_with_topology(MatchId([91; 16]), [91; 32], pack, &topology, decks, 0)
            .unwrap();
    let mut draft = game.begin_position_edit().unwrap();
    let add = |oracle: &str, owner, destination| PositionEdit::Add {
        definition: game.card_pack().id_for_oracle(oracle).unwrap(),
        owner,
        destination,
        placement: RegionPlacement::Top,
    };
    let edits = [
        add(HIVE, A, EditorZone::Battlefield),
        add(MOUNTAIN, B, EditorZone::Battlefield),
        add(BOLT, B, EditorZone::Hand(B)),
        PositionEdit::Turn {
            player: A,
            boundary: EditorTurnBoundary::PrecombatMain,
            history: EditorTurnHistory::NewTurn,
        },
    ];
    draft.apply(0, &edits).unwrap();
    draft.fork(1, MatchId([92; 16])).unwrap()
}

#[test]
fn the_second_copy_of_a_loop_waits_in_the_root_of_its_chooser() {
    let mut game = open();
    let mut id = 1;
    assert!(matches!(
        pass(&mut game, &mut id),
        MagicOutcome::Committed(_)
    ));
    let object = object_in(&game, Some(B), ZoneKind::Hand, BOLT);
    let MagicOutcome::Suspended(choice) =
        issued(&mut game, &mut id, B, &MagicCommand::CastSpell { object })
    else {
        panic!("expected a spell target")
    };
    id = game.pending_command_id().unwrap().0;
    let target = choice.choose_single(Target::Player(A)).unwrap();
    let mut result = issued(&mut game, &mut id, B, &target);
    if let MagicOutcome::SuspendedPayment(payment) = result {
        id = game.pending_command_id().unwrap().0;
        result = issued_payment(&mut game, &payment, ClientCommandId(id));
        id += 1;
    }
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    for _ in 0..3 {
        pass(&mut game, &mut id);
    }
    let first = game.pending_target_decision().unwrap();
    assert_eq!(first.player, A);
    id = game.pending_command_id().unwrap().0;
    let answer = first.choose_single(Target::Player(B)).unwrap();
    let next = issued(&mut game, &mut id, A, &answer);
    assert!(
        matches!(
            next,
            MagicOutcome::Suspended(_) | MagicOutcome::Committed(_)
        ),
        "{next:?}"
    );
    assert_eq!(game.pending_target_decision().unwrap().player, C);
    // Only the chooser has an independent root at the question.
    for viewer in [A, B] {
        assert!(matches!(
            root(&game, viewer),
            Err(SimulationError::IncompleteKnowledge)
        ));
    }
    let mut copied = root(&game, C).unwrap();
    let mut local = copied.pending_command_id().unwrap().0;
    id = game.pending_command_id().unwrap().0;
    for (engine, command_id) in [(&mut copied, &mut local), (&mut game, &mut id)] {
        let pending = engine.pending_target_decision().unwrap();
        let answer = pending.choose_single(Target::Player(A)).unwrap();
        let next = issued(engine, command_id, C, &answer);
        assert!(matches!(next, MagicOutcome::Committed(_)), "{next:?}");
        assert!(engine.pending_target_decision().is_none());
    }
}
