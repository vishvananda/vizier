//! A hidden library top becomes one public card and two snapshot values.
use crate::common::{issued, pass, region, wire_pack};
use crate::knight::{object_in, root, root_with_graph};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PriorityState, StepKind, ZoneKind};
use vizier_magic_wire::{
    CardPack, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const OOZE: &str = "f39777be-39af-4a97-a70d-824d713bf145";
const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const THOPTER: &str = "a3a98bc9-caa0-49b7-951c-fe4e4f54e4ba";
const CLONE: &str = "42226b87-0746-4ebf-9fd0-108d508462af";
const NIGHTMARE: &str = "375932e6-1b3e-48dc-8154-9b664c3add34";

fn fixture(pack: &CardPack, top: Option<&str>) -> MagicEngine {
    let card = |oracle: &str, owner, zone| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: u32::from(oracle == OOZE),
        attached_to: None,
    };
    let mut cards = vec![
        card(OOZE, A, ZoneKind::Battlefield),
        card(SWAMP, A, ZoneKind::Battlefield),
        card(SWAMP, A, ZoneKind::Battlefield),
        card(SWAMP, B, ZoneKind::Battlefield),
        card(THOPTER, B, ZoneKind::Library),
    ];
    if let Some(oracle) = top {
        cards.push(card(oracle, A, ZoneKind::Library));
    }
    MagicEngine::new_puzzle(
        MatchId([97; 16]),
        [97; 32],
        pack.clone(),
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn stats(game: &MagicEngine) -> (i64, i64) {
    let ooze = object_in(game, None, ZoneKind::Battlefield, OOZE);
    let stats = game.current_characteristics(ooze).unwrap();
    (stats.power.unwrap().get(), stats.toughness.unwrap().get())
}

fn count(game: &MagicEngine, zone: ZoneKind) -> usize {
    let flow = game.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(zone, None).unwrap())
        .unwrap()
        .len()
}

fn attack(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..10 {
        if game.state().active_flow_context().unwrap().flow().turn.step
            == Some(StepKind::DeclareAttackers)
        {
            let command = MagicCommand::DeclareAttackers {
                attackers: vec![object_in(game, None, ZoneKind::Battlefield, OOZE)],
                defender: B,
                bands: vec![],
                attacker_defenders: vec![],
            };
            assert!(matches!(
                issued(game, id, A, &command),
                MagicOutcome::Committed(_)
            ));
            assert_eq!(count(game, ZoneKind::Stack), 1);
            assert_eq!(count(game, ZoneKind::Exile), 0);
            assert_eq!(stats(game), (5, 5));
            return;
        }
        assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    }
    panic!("expected attack declaration");
}

fn finish_combat(game: &mut MagicEngine, id: &mut u64, power: i64) {
    for _ in 0..30 {
        let context = game.state().active_flow_context().unwrap();
        let flow = context.flow();
        if flow.turn.normal_turn_player == B {
            assert_eq!(
                game.state().root_instance().players[&B].life.get(),
                20 - power
            );
            assert_eq!(stats(game), (5, 5));
            return;
        }
        let outcome = if flow.turn.step == Some(StepKind::DeclareBlockers)
            && flow.priority == PriorityState::Unavailable
        {
            issued(
                game,
                id,
                B,
                &MagicCommand::DeclareBlockers { blocks: vec![] },
            )
        } else {
            pass(game, id)
        };
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
    panic!("expected the next turn");
}

#[test]
fn a_single_public_arrival_drives_both_stats_until_cleanup() {
    let pack = wire_pack(include_str!("bioplasm.jsonl"));
    for (top, expected) in [
        (Some(CRAB), (6, 11)),
        (Some(THOPTER), (5, 7)),
        (Some(NIGHTMARE), (7, 7)),
        (Some(CLONE), (5, 5)),
        (Some(FOREST), (5, 5)),
        (None, (5, 5)),
    ] {
        let initial = fixture(&pack, top);
        for viewer in [A, B] {
            let mut id = 100;
            let mut game = root(&initial, viewer).unwrap();
            attack(&mut game, &mut id);
            let mut branch = root_with_graph(&game, viewer, |graph| {
                assert!(graph.visible_library.is_empty());
                assert_eq!(graph.stack.len(), 1);
            })
            .unwrap();
            assert_eq!(
                region(&branch, A, ZoneKind::Library).len(),
                usize::from(top.is_some())
            );
            for _ in 0..2 {
                let outcome = pass(&mut branch, &mut id);
                assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
            }
            assert_eq!(stats(&branch), expected, "{viewer:?} {top:?}");
            let mut after = root(&branch, viewer).unwrap();
            assert_eq!(stats(&after), expected);
            assert_eq!(count(&after, ZoneKind::Stack), 0);
            assert_eq!(count(&after, ZoneKind::Exile), usize::from(top.is_some()));
            if let Some(card) = top {
                let _ = object_in(&after, None, ZoneKind::Exile, card);
            }
            assert!(region(&after, A, ZoneKind::Library).is_empty());
            assert_eq!(region(&after, B, ZoneKind::Library).len(), 1);
            finish_combat(&mut after, &mut id, expected.0);
            assert_eq!(stats(&root(&after, viewer).unwrap()), (5, 5));
        }
    }
}
