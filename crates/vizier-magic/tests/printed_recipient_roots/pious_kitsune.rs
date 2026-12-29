//! Printed Pious Kitsune upkeep and devotion-counter payment across recipient roots.
use crate::common::{issued, issued_payment, pass, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{CounterKindId, ObjectRole, PriorityState, StepKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const KITSUNE: &str = "58c33104-2406-4849-88f3-d629e433aca0";
const TAILS: &str = "01c8d29f-4924-4d55-80bc-0c0c06bcb733";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";

fn fixture(companion: Option<PlayerId>) -> MagicEngine {
    let pack = wire_pack(include_str!("pious_kitsune_sources.jsonl"));
    let mut rows = vec![(KITSUNE, A, ZoneKind::Battlefield)];
    if let Some(owner) = companion {
        rows.push((TAILS, owner, ZoneKind::Battlefield));
    }
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((PLAINS, player, ZoneKind::Library), 8));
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
    MagicEngine::new_puzzle(
        MatchId([206; 16]),
        [206; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn pair(game: &MagicEngine, stage: &str) {
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "Pious Kitsune", stage);
    }
}

fn counters(game: &MagicEngine) -> i64 {
    let id = object_in(game, None, ZoneKind::Battlefield, KITSUNE);
    let flow = game.state().active_flow_context().unwrap();
    let row = flow.objects().find(|(object, _)| *object == id).unwrap().1;
    row.counters
        .get(&CounterKindId(93))
        .map_or(0, |value| value.get())
}

fn stack_count(game: &MagicEngine) -> usize {
    let flow = game.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(ZoneKind::Stack, None).unwrap())
        .unwrap()
        .len()
}

fn next_upkeep(game: &mut MagicEngine, id: &mut u64) {
    let initial_turn = game.state().active_flow_context().unwrap().flow().turn.turn;
    for _ in 0..180 {
        let flow = game.state().active_flow_context().unwrap();
        let turn = &flow.flow().turn;
        if turn.player.active() == Some(A)
            && turn.turn > initial_turn
            && turn.step == Some(StepKind::Upkeep)
            && stack_count(game) == 1
        {
            return;
        }
        if turn.step == Some(StepKind::DeclareAttackers)
            && flow.flow().priority == PriorityState::Unavailable
        {
            let attacker = turn.player.active().unwrap();
            let defender = if attacker == A { B } else { A };
            let command = MagicCommand::DeclareAttackers {
                attackers: vec![],
                defender,
                bands: vec![],
                attacker_defenders: vec![],
            };
            assert!(matches!(
                issued(game, id, attacker, &command),
                MagicOutcome::Committed(_)
            ));
        } else {
            assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
        }
    }
    panic!("next upkeep trigger");
}

fn activate(game: &mut MagicEngine, id: &mut u64) {
    let source = object_in(game, None, ZoneKind::Battlefield, KITSUNE);
    let command = MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source,
            ability_ordinal: 1,
        },
    };
    match issued(game, id, A, &command) {
        MagicOutcome::Committed(_) => {}
        MagicOutcome::SuspendedPayment(payment) => {
            let pending = game.pending_command_id().unwrap();
            assert!(matches!(
                issued_payment(game, &payment, pending),
                MagicOutcome::Committed(_)
            ));
            *id = pending.0 + 1;
        }
        outcome => panic!("devotion activation: {outcome:?}"),
    }
    let flow = game.state().active_flow_context().unwrap();
    let row = flow
        .objects()
        .find(|(object, _)| *object == source)
        .unwrap()
        .1;
    assert!(matches!(&row.role, ObjectRole::Permanent(permanent) if permanent.tapped));
}

#[test]
fn printed_pious_kitsune_upkeeps_and_counter_payment_survive_recipient_roots() {
    for companion in [None, Some(A), Some(B)] {
        let mut game = fixture(companion);
        let mut id = 1;
        assert_eq!(counters(&game), 0);
        next_upkeep(&mut game, &mut id);
        pair(&game, "first upkeep trigger");
        for first_viewer in [A, B] {
            let mut first = root(&game, first_viewer).expect("first trigger root");
            let mut next = 1000 + u64::from(first_viewer.0) * 100;
            resolve(&mut first, &mut next);
            assert_eq!(counters(&first), 1);
            let life_after_first = 20 + i64::from(companion.is_some());
            assert_eq!(
                first.state().root_instance().players[&A].life.get(),
                life_after_first
            );
            assert_eq!(first.state().root_instance().players[&B].life.get(), 20);
            pair(&first, "first upkeep resolved");
            next_upkeep(&mut first, &mut next);
            pair(&first, "second upkeep trigger");
            for second_viewer in [A, B] {
                let mut second = root(&first, second_viewer).expect("second trigger root");
                let mut last = 4000 + u64::from(second_viewer.0) * 100;
                resolve(&mut second, &mut last);
                assert_eq!(counters(&second), 2);
                let life_after_second = 20 + if companion.is_some() { 3 } else { 0 };
                assert_eq!(
                    second.state().root_instance().players[&A].life.get(),
                    life_after_second
                );
                pair(&second, "second upkeep resolved");
                let mut payer = root(&second, A).expect("activation authority root");
                activate(&mut payer, &mut last);
                assert_eq!(
                    counters(&payer),
                    1,
                    "one devotion counter is paid before resolution"
                );
                assert_eq!(
                    payer.state().root_instance().players[&A].life.get(),
                    life_after_second
                );
                pair(&payer, "paid activation on stack");
                for viewer in [A, B] {
                    let mut final_root = root(&payer, viewer).expect("paid activation root");
                    let mut resolution_id = 7000 + u64::from(viewer.0) * 100;
                    resolve(&mut final_root, &mut resolution_id);
                    assert_eq!(counters(&final_root), 1);
                    assert_eq!(
                        final_root.state().root_instance().players[&A].life.get(),
                        life_after_second + 1
                    );
                    assert_eq!(
                        final_root.state().root_instance().players[&B].life.get(),
                        20
                    );
                    pair(&final_root, "activation resolved");
                }
            }
        }
    }
}
