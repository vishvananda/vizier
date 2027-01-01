//! The card of the observed move supplies both the price and the guarded return.
use crate::common::{issued, issued_payment, pass, region, submit, wire_pack};
use crate::knight::{object_in, resolve, root, root_with_graph, tap_mana};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{DecisionValue, MagicEventKind, ObjectRole, ZoneKind};
use vizier_magic_wire::{
    CardPack, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SimulationError,
    Target,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const LORCAN: &str = "6c87c261-00a8-46f2-92c8-42009a0a2faf";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";
const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const PURIFY: &str = "1dafc03b-6c45-4f28-8a1f-b4f1044adc97";

fn fixture(pack: &CardPack, life: i64) -> MagicEngine {
    let cards = [
        (LORCAN, A, ZoneKind::Battlefield),
        (MOUNTAIN, A, ZoneKind::Battlefield),
        (MOUNTAIN, A, ZoneKind::Battlefield),
        (PLAINS, A, ZoneKind::Battlefield),
        (SHOCK, A, ZoneKind::Hand),
        (BOLT, A, ZoneKind::Hand),
        (PURIFY, A, ZoneKind::Hand),
        (BEAR, B, ZoneKind::Battlefield),
        (MEMNITE, B, ZoneKind::Graveyard),
        (MOUNTAIN, A, ZoneKind::Library),
        (MOUNTAIN, B, ZoneKind::Library),
    ]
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
        MatchId([98; 16]),
        [98; 32],
        pack.clone(),
        &PuzzleSetup {
            life: [life, 20],
            cards,
        },
    )
    .unwrap();
    // Setup puts Memnite into the opponent's graveyard, which is
    // already an event for Lorcan. Decline its zero-life offer.
    let mut id = 1;
    assert_eq!(stack(&game), 1);
    assert!(matches!(
        pass(&mut game, &mut id),
        MagicOutcome::Committed(_)
    ));
    let outcome = pass(&mut game, &mut id);
    assert!(
        matches!(
            outcome,
            MagicOutcome::SuspendedValueChoice(_) | MagicOutcome::Committed(_)
        ) && game.pending_value_decision().is_some(),
        "{outcome:?}"
    );
    answer(&mut game, false);
    game
}

fn cast(game: &mut MagicEngine, id: &mut u64, spell: &str, target: ObjectId) {
    tap_mana(
        game,
        id,
        A,
        if spell == PURIFY { PLAINS } else { MOUNTAIN },
        1,
    );
    let object = object_in(game, Some(A), ZoneKind::Hand, spell);
    let MagicOutcome::Suspended(choice) = issued(game, id, A, &MagicCommand::CastSpell { object })
    else {
        panic!("expected one target");
    };
    let command = choice.choose_single(Target::Object(target)).unwrap();
    let outcome = submit(game, id, A, command);
    if let MagicOutcome::SuspendedPayment(payment) = outcome {
        let pending = game.pending_command_id().unwrap();
        let paid = issued_payment(game, &payment, pending);
        assert!(matches!(paid, MagicOutcome::Committed(_)));
        *id = pending.0 + 1;
    } else {
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
    resolve(game, id);
}

fn stack(game: &MagicEngine) -> usize {
    let flow = game.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(ZoneKind::Stack, None).unwrap())
        .unwrap()
        .len()
}

fn answer(game: &mut MagicEngine, accept: bool) {
    let before = game.state().root_instance().players[&A].life.get();
    let choice = game.pending_value_decision().unwrap();
    assert_eq!((choice.player, choice.authority), (A, A));
    let command = MagicCommand::ChooseValue {
        decision_id: choice.id,
        decision_revision: choice.expected_revision,
        value: DecisionValue::Bool(accept),
    };
    let mut id = game.pending_command_id().unwrap().0;
    let start = game.batches().len();
    let result = issued(game, &mut id, A, &command);
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    let life_events = game
        .batches()
        .iter()
        .skip(start)
        .flat_map(|b| &b.events)
        .filter(|e| {
            matches!(&e.kind, MagicEventKind::LifeChanged { player, before, after, .. }
            if *player == A && before.get() == 20 && after.get() == 18)
        })
        .count();
    assert_eq!(life_events, usize::from(accept));
    assert_eq!(
        game.state().root_instance().players[&A].life.get(),
        if accept { 18 } else { before }
    );
    assert_eq!(stack(game), 0);
}

fn assert_warlock(game: &MagicEngine) -> ObjectId {
    let bear = object_in(game, None, ZoneKind::Battlefield, BEAR);
    let flow = game.state().active_flow_context().unwrap();
    let state = flow.objects().find(|(id, _)| *id == bear).unwrap().1;
    assert_eq!(game.object_owner(bear), Some(B));
    assert!(matches!(&state.role, ObjectRole::Permanent(p) if p.base_controller == A));
    let current = game.current_characteristics(bear).unwrap();
    for name in ["Bear", "Warlock"] {
        let subtype = game
            .card_pack()
            .catalog()
            .registries
            .subtypes
            .id_for(name)
            .unwrap();
        assert!(current.type_line.subtypes.contains(&subtype));
    }
    bear
}

#[test]
fn the_graveyard_card_prices_the_offer_and_only_that_incarnation_returns() {
    let pack = wire_pack(include_str!("lorcan.jsonl"));
    let initial = fixture(&pack, 20);
    for viewer in [A, B] {
        let mut game = root(&initial, viewer).unwrap();
        let mut id = 100;
        let bear = object_in(&game, None, ZoneKind::Battlefield, BEAR);
        cast(&mut game, &mut id, SHOCK, bear);
        assert_eq!(stack(&game), 1);
        for removed in [false, true] {
            let mut offered = root(&game, viewer).unwrap();
            let grave = object_in(&offered, Some(B), ZoneKind::Graveyard, BEAR);
            if removed {
                cast(&mut offered, &mut id, PURIFY, grave);
                assert_eq!(stack(&offered), 1);
            }
            assert!(matches!(
                pass(&mut offered, &mut id),
                MagicOutcome::Committed(_)
            ));
            let wait = pass(&mut offered, &mut id);
            assert!(
                matches!(
                    wait,
                    MagicOutcome::SuspendedValueChoice(_) | MagicOutcome::Committed(_)
                ) && offered.pending_value_decision().is_some(),
                "{wait:?}"
            );
            let observer = root_with_graph(&offered, B, |graph| {
                assert_eq!(graph.decision_control.unwrap().authority, A);
                assert!(graph.pending_value_choice.is_none());
                assert!(graph.is_private_wait_for(B));
            });
            assert!(matches!(
                observer,
                Err(SimulationError::IncompleteKnowledge)
            ));
            for accept in [false, true] {
                let mut branch = root(&offered, A).unwrap();
                answer(&mut branch, accept);
                for recipient in [A, B] {
                    let mut after = root(&branch, recipient).unwrap();
                    let _ = object_in(&after, Some(B), ZoneKind::Graveyard, MEMNITE);
                    if removed {
                        let _ = object_in(&after, None, ZoneKind::Exile, BEAR);
                    } else if !accept {
                        let _ = object_in(&after, Some(B), ZoneKind::Graveyard, BEAR);
                    } else {
                        let returned = assert_warlock(&after);
                        cast(&mut after, &mut id, BOLT, returned);
                        assert_eq!(stack(&after), 0);
                        let final_root = root(&after, recipient).unwrap();
                        let _ = object_in(&final_root, None, ZoneKind::Exile, BEAR);
                        assert_eq!(region(&final_root, B, ZoneKind::Graveyard).len(), 1);
                    }
                }
            }
        }
    }
}

#[test]
fn insufficient_life_skips_the_offer_in_both_roots() {
    let pack = wire_pack(include_str!("lorcan.jsonl"));
    let initial = fixture(&pack, 1);
    for viewer in [A, B] {
        let mut game = root(&initial, viewer).unwrap();
        let mut id = 200;
        let bear = object_in(&game, None, ZoneKind::Battlefield, BEAR);
        cast(&mut game, &mut id, SHOCK, bear);
        assert_eq!(stack(&game), 1);
        resolve(&mut game, &mut id);
        assert_eq!(stack(&game), 0);
        assert_eq!(game.state().root_instance().players[&A].life.get(), 1);
        let _ = object_in(&game, Some(B), ZoneKind::Graveyard, BEAR);
    }
}
