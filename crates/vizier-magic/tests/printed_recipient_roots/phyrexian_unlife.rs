//! A life guard is read separately for each damage event and each recipient.
use crate::common::{issued, issued_payment, wire_pack};
use crate::knight::{object_in, resolve, root, root_with_graph};
use vizier_content_magic::CounterKind;
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{EndReason, MatchStatus, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SimulationError, Target,
    counter_kind_id,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const UNLIFE: &str = "6598d988-d60e-4441-88b6-8d0995c4675a";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";
const REMOVE: &str = "a7e97fa9-4b72-4548-b854-5be5f18a6f1a";

fn fixture(life: i64) -> MagicEngine {
    let pack = wire_pack(include_str!("phyrexian_unlife.jsonl"));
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
    add(UNLIFE, B, ZoneKind::Battlefield);
    for land in [MOUNTAIN, MOUNTAIN, PLAINS, PLAINS] {
        add(land, A, ZoneKind::Battlefield);
    }
    for spell in [BOLT, SHOCK, REMOVE] {
        add(spell, A, ZoneKind::Hand);
    }
    for player in [A, B] {
        add(PLAINS, player, ZoneKind::Library);
    }
    MagicEngine::new_puzzle(
        MatchId([94; 16]),
        [94; 32],
        pack,
        &PuzzleSetup {
            life: [20, life],
            cards,
        },
    )
    .unwrap()
}

fn check(game: &MagicEngine, life: i64, poison: i64) {
    let b = &game.state().active_instance().players[&B];
    assert_eq!(b.life.get(), life);
    assert_eq!(
        b.counters
            .get(&counter_kind_id(CounterKind::Poison))
            .map_or(0, |n| n.get()),
        poison
    );
    assert!(matches!(game.state().status(), MatchStatus::InProgress));
}

fn pending(game: &MagicEngine) -> MagicEngine {
    let mut hidden = false;
    let observer = root_with_graph(game, B, |graph| {
        hidden = graph.is_private_wait_for(B);
    });
    if hidden {
        assert!(matches!(
            observer,
            Err(SimulationError::IncompleteKnowledge)
        ));
    } else {
        let observer = observer.unwrap();
        if let Some(target) = observer.pending_target_decision() {
            assert_eq!(target.authority, A);
        } else {
            assert_eq!(observer.pending_payment().unwrap().authority, A);
        }
    }
    root(game, A).unwrap()
}

fn cast(game: &mut MagicEngine, id: &mut u64, oracle: &str) {
    let object = object_in(game, Some(A), ZoneKind::Hand, oracle);
    assert!(matches!(
        issued(game, id, A, &MagicCommand::CastSpell { object }),
        MagicOutcome::Suspended(_)
    ));
    *game = pending(game);
    *id = game.pending_command_id().unwrap().0;
    let choice = game.pending_target_decision().unwrap();
    let target = if oracle == REMOVE {
        Target::Object(object_in(game, None, ZoneKind::Battlefield, UNLIFE))
    } else {
        Target::Player(B)
    };
    let command = choice.choose_single(target).unwrap();
    assert!(matches!(
        issued(game, id, A, &command),
        MagicOutcome::SuspendedPayment(_)
    ));
    *game = pending(game);
    let payment = game.pending_payment().unwrap();
    let command = game.pending_command_id().unwrap();
    assert!(matches!(
        issued_payment(game, &payment, ClientCommandId(command.0)),
        MagicOutcome::Committed(_)
    ));
    *id = command.0 + 1;
}

fn resolve_hit(game: &mut MagicEngine, id: &mut u64, life: i64, poison: i64) {
    for viewer in [A, B] {
        let mut copy = root(game, viewer).unwrap();
        let mut next = *id;
        resolve(&mut copy, &mut next);
        check(&copy, life, poison);
    }
    resolve(game, id);
    check(game, life, poison);
    for viewer in [A, B] {
        check(&root(game, viewer).unwrap(), life, poison);
    }
}

#[test]
fn life_before_the_hit_controls_its_entire_result() {
    for life in [3, 1] {
        let mut game = fixture(life);
        for viewer in [A, B] {
            check(&root(&game, viewer).unwrap(), life, 0);
        }
        let mut id = 1;
        cast(&mut game, &mut id, BOLT);
        resolve_hit(&mut game, &mut id, life - 3, 0);
        cast(&mut game, &mut id, SHOCK);
        resolve_hit(&mut game, &mut id, life - 3, 2);
    }
}

#[test]
fn leaving_at_zero_restores_the_life_loss_condition() {
    let mut game = fixture(2);
    let mut id = 1;
    cast(&mut game, &mut id, SHOCK);
    resolve_hit(&mut game, &mut id, 0, 0);
    cast(&mut game, &mut id, REMOVE);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let mut next = id;
        resolve(&mut copy, &mut next);
        assert!(matches!(
            copy.state().status(),
            MatchStatus::Ended {
                reason: EndReason::LifeTotal,
                ..
            }
        ));
    }
}
