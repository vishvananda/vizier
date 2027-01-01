//! Printed linked player triggers across the recipient boundary.
use crate::common::{issued, issued_payment, pass, wire_pack};
use crate::knight::{object_in, resolve, root, root_with_graph, tap_mana};
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SimulationError, Target,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";

fn lives(game: &MagicEngine) -> [i64; 2] {
    let flow = game.state().active_flow_context().unwrap();
    [A, B].map(|seat| flow.instance().players.get(&seat).unwrap().life.get())
}

fn finish(game: &mut MagicEngine, id: &mut u64, outcome: MagicOutcome) {
    match outcome {
        MagicOutcome::Committed(_) => {}
        MagicOutcome::SuspendedPayment(payment) => {
            let pending = game.pending_command_id().unwrap().0;
            assert!(matches!(
                issued_payment(game, &payment, ClientCommandId(pending)),
                MagicOutcome::Committed(_)
            ));
            *id = pending + 1;
        }
        other => panic!("expected a cast or its payment, got {other:?}"),
    }
}

fn start(source: &str, creature: &str, cost: usize) -> MagicEngine {
    let pack = wire_pack(source);
    let mut rows = vec![
        (creature, A, ZoneKind::Hand),
        (BOLT, A, ZoneKind::Hand),
        (MOUNTAIN, A, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n((SWAMP, A, ZoneKind::Battlefield), cost));
    for seat in [A, B] {
        rows.extend(std::iter::repeat_n((BEAR, seat, ZoneKind::Library), 4));
    }
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            zone,
            owner,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([149; 16]),
        [149; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    loop {
        let flow = game.state().active_flow_context().unwrap();
        if flow.flow().turn.phase == PhaseKind::PrecombatMain && flow.flow().turn.step.is_none() {
            break;
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    for seat in [A, B] {
        assert_eq!(lives(&root(&game, seat).unwrap()), [20, 20]);
    }
    tap_mana(&mut game, &mut id, A, SWAMP, cost);
    let object = object_in(&game, Some(A), ZoneKind::Hand, creature);
    let outcome = issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object });
    finish(&mut game, &mut id, outcome);
    resolve(&mut game, &mut id);
    game
}

fn select(game: &mut MagicEngine, target: PlayerId) -> u64 {
    let pending = game.pending_target_decision().unwrap();
    assert_eq!(pending.authority, A);
    assert!(pending.choose_single(Target::Player(A)).is_some());
    assert!(pending.choose_single(Target::Player(B)).is_some());
    let choice = pending.choose_single(Target::Player(target)).unwrap();
    let mut id = game.pending_command_id().unwrap().0;
    assert!(matches!(
        issued(game, &mut id, A, &choice),
        MagicOutcome::Committed(_)
    ));
    id
}

fn kill(game: &mut MagicEngine, id: &mut u64, creature: &str) {
    tap_mana(game, id, A, MOUNTAIN, 1);
    let target = object_in(game, None, ZoneKind::Battlefield, creature);
    let object = object_in(game, Some(A), ZoneKind::Hand, BOLT);
    let MagicOutcome::Suspended(pending) = issued(game, id, A, &MagicCommand::CastSpell { object })
    else {
        panic!("Bolt must ask for a target");
    };
    let choice = pending.choose_single(Target::Object(target)).unwrap();
    *id = game.pending_command_id().unwrap().0;
    let outcome = issued(game, id, A, &choice);
    finish(game, id, outcome);
    resolve(game, id);
    let _ = object_in(game, Some(A), ZoneKind::Graveyard, creature);
}

pub(crate) fn prove(source: &str, creature: &str, cost: usize, amount: i64) {
    let pending = start(source, creature, cost);
    let mut acting = root(&pending, A).expect("target authority reconstructs pending choice");
    let mut id = select(&mut acting, A);
    resolve(&mut acting, &mut id);
    assert_eq!(lives(&acting), [20 - amount, 20]);
    kill(&mut acting, &mut id, creature);
    resolve(&mut acting, &mut id);
    assert_eq!(lives(&acting), [20, 20]);
    match root(&pending, B) {
        Ok(copy) => {
            if let Some(choice) = copy.pending_target_decision() {
                assert_eq!(choice.authority, A);
            }
        }
        Err(SimulationError::IncompleteKnowledge) => {}
        Err(error) => panic!("observer failed during target selection {error:?}"),
    }

    let mut game = pending;
    let mut id = select(&mut game, B);
    for seat in [A, B] {
        let mut early = root(&game, seat).unwrap();
        let mut local = 1000;
        kill(&mut early, &mut local, creature);
        resolve(&mut early, &mut local);
        assert_eq!(lives(&early), [20, 20], "no player was noted");
        resolve(&mut early, &mut local);
        assert_eq!(lives(&early), [20, 20 - amount]);
    }
    resolve(&mut game, &mut id);
    assert_eq!(lives(&game), [20, 20 - amount]);
    for viewer in [A, B] {
        let broken = root_with_graph(&game, viewer, |graph| {
            let records = graph
                .battlefield
                .iter_mut()
                .map(|object| &mut object.designations)
                .find(|rows| rows.iter().any(|row| row.kind.0 == 70_532))
                .unwrap();
            records.retain(|row| row.kind.0 != 70_532 || row.slot != 0);
        });
        assert!(broken.is_err(), "a player without a writer is invalid");
        let mut live = root(&game, viewer).unwrap();
        let mut local = 2000;
        kill(&mut live, &mut local, creature);
        assert_eq!(lives(&live), [20, 20 - amount]);
        for recipient in [A, B] {
            let mut departed = root(&live, recipient).unwrap();
            let mut next = 3000;
            resolve(&mut departed, &mut next);
            assert_eq!(lives(&departed), [20, 20]);
        }
    }
}
