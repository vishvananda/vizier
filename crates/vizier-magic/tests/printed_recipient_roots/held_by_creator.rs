//! A created ability keeps the object of its creation, and the clause about
//! it, in the view of each player.
use crate::common::{advance_quietly, issued, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{DecisionValue, StepKind, ZoneKind};
use vizier_magic_wire::{
    BlockAssignment, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target,
};

const SOURCE: &str = include_str!("held_by_creator.jsonl");
const ILHARG: &str = "8d571129-9030-47e0-9624-a49fb63e5a1b";
const GIANT: &str = "342199e0-15b6-4824-83da-25caef2592b3";
const XIRA: &str = "18d0e6e1-3824-465d-9245-21e0174f551f";
const DRAKE: &str = "d6ffdaf0-ac08-4de9-bbce-2eab2f86bcca";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);

/// The cards, each with its owner and its zone, as attackers are declared.
fn open(rows: &[(&str, PlayerId, ZoneKind)]) -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCE);
    let library = [A, B]
        .into_iter()
        .flat_map(|player| std::iter::repeat_n((SWAMP, player, ZoneKind::Library), 6));
    let cards = rows
        .iter()
        .copied()
        .chain(library)
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let setup = PuzzleSetup {
        life: [20, 20],
        cards,
    };
    let mut game = MagicEngine::new_puzzle(MatchId([94; 16]), [94; 32], pack, &setup).unwrap();
    let mut id = 1;
    while step(&game) != Some(StepKind::DeclareAttackers) {
        committed(&advance_quietly(&mut game, &mut id));
    }
    (game, id)
}

fn step(game: &MagicEngine) -> Option<StepKind> {
    game.state().active_flow_context().unwrap().flow().turn.step
}

fn committed(result: &MagicOutcome) {
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
}

fn passes(game: &mut MagicEngine, id: &mut u64, count: usize) {
    for _ in 0..count {
        pass(game, id);
    }
}

fn cards(game: &MagicEngine, zone: ZoneKind, player: Option<PlayerId>) -> usize {
    let flow = game.state().active_flow_context().unwrap();
    let location = flow.location(zone, player).unwrap();
    flow.objects_in(location).unwrap().len()
}

fn attack(game: &mut MagicEngine, id: &mut u64, attacker: &str) -> MagicOutcome {
    let attack = MagicCommand::DeclareAttackers {
        attackers: vec![object_in(game, None, ZoneKind::Battlefield, attacker)],
        defender: B,
        bands: Vec::new(),
        attacker_defenders: Vec::new(),
    };
    submit(game, id, A, attack)
}

fn block(game: &mut MagicEngine, id: &mut u64, blocks: Vec<BlockAssignment>) {
    let result = submit(game, id, B, MagicCommand::DeclareBlockers { blocks });
    committed(&result);
}

/// Accept the offer of the resolving ability with this card.
fn put(game: &mut MagicEngine, id: &mut u64, card: ObjectId) {
    for _ in 0..3 {
        let command = if let Some(choice) = game.pending_value_decision() {
            MagicCommand::ChooseValue {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
                value: DecisionValue::Bool(true),
            }
        } else if let Some(choice) = game.pending_object_choice_decision() {
            MagicCommand::ChooseObject {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
                object: card,
            }
        } else if let Some(choice) = game.pending_object_group_decision() {
            MagicCommand::ChooseObjectGroup {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
                objects: vec![card],
            }
        } else {
            return;
        };
        *id = game.pending_command_id().unwrap().0;
        let result = issued(game, id, A, &command);
        assert!(!matches!(result, MagicOutcome::Rejected(_)), "{result:?}");
    }
}

#[test]
fn the_creature_that_entered_attacking_is_kept_in_both_recipient_roots() {
    let (mut game, mut id) = open(&[
        (ILHARG, A, ZoneKind::Battlefield),
        (GIANT, A, ZoneKind::Hand),
    ]);
    committed(&attack(&mut game, &mut id, ILHARG));
    passes(&mut game, &mut id, 2);
    let giant = object_in(&game, Some(A), ZoneKind::Hand, GIANT);
    put(&mut game, &mut id, giant);
    assert_eq!(cards(&game, ZoneKind::Hand, Some(A)), 0);
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "kept attacker", "public record");
        let mut copied = root(&game, viewer).unwrap();
        let mut local = 9000;
        passes(&mut copied, &mut local, 2);
        block(&mut copied, &mut local, Vec::new());
        while step(&copied) != Some(StepKind::End) {
            committed(&advance_quietly(&mut copied, &mut local));
        }
        object_in(&copied, None, ZoneKind::Battlefield, GIANT);
        passes(&mut copied, &mut local, 2);
        // The trigger returns the giant, and neither its source nor a card.
        object_in(&copied, Some(A), ZoneKind::Hand, GIANT);
        object_in(&copied, None, ZoneKind::Battlefield, ILHARG);
        assert_eq!(cards(&copied, ZoneKind::Hand, Some(A)), 1, "{viewer:?}");
    }
}

#[test]
fn the_watched_creature_and_its_counter_are_kept_in_both_recipient_roots() {
    let (mut game, mut id) = open(&[
        (XIRA, A, ZoneKind::Battlefield),
        (DRAKE, B, ZoneKind::Battlefield),
        (GIANT, B, ZoneKind::Battlefield),
    ]);
    let declared = attack(&mut game, &mut id, XIRA);
    let choice = game
        .pending_target_decision()
        .unwrap_or_else(|| panic!("expected the target of the trigger: {declared:?}"));
    id = game.pending_command_id().unwrap().0;
    let drake = object_in(&game, None, ZoneKind::Battlefield, DRAKE);
    let answer = choice.choose_single(Target::Object(drake)).unwrap();
    committed(&issued(&mut game, &mut id, A, &answer));
    passes(&mut game, &mut id, 2);
    let hand = cards(&game, ZoneKind::Hand, Some(A));
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "watched creature", "public record");
        let mut copied = root(&game, viewer).unwrap();
        let mut local = 9000;
        passes(&mut copied, &mut local, 2);
        let blocker = object_in(&copied, None, ZoneKind::Battlefield, DRAKE);
        let attacker = object_in(&copied, None, ZoneKind::Battlefield, XIRA);
        let blocks = vec![BlockAssignment { blocker, attacker }];
        block(&mut copied, &mut local, blocks);
        let permanents = cards(&copied, ZoneKind::Battlefield, None);
        passes(&mut copied, &mut local, 2);
        object_in(&copied, Some(B), ZoneKind::Graveyard, DRAKE);
        assert_eq!(cards(&copied, ZoneKind::Stack, None), 1, "{viewer:?}");
        passes(&mut copied, &mut local, 2);
        // The dead creature is replaced by the Insect.
        let now = cards(&copied, ZoneKind::Battlefield, None);
        assert_eq!(now, permanents, "{viewer:?}");
        let drawn = cards(&copied, ZoneKind::Hand, Some(A));
        assert_eq!(drawn, hand + 1, "{viewer:?}");
    }
}
