//! Rules 603.5, 607.2a and 609.7. Target and imprint precede the source choice.
use crate::common::{issued, pass};
use crate::knight::{object_in, resolve, root};
use crate::shared_color_sources::{
    A, B, BEARS, BOLT, MOUNTAIN, WASTES, activate, both, cast_bolt, committed, life, pay,
    priority_round, protect_bolt, puzzle, waiting,
};
use vizier_magic_wire::state::{DecisionValue, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, Target};

const SOURCE: &str = include_str!("mourners_shield.jsonl");
const SHIELD: &str = "34cadd9d-b8e6-422c-b0ec-a2420cd983ad";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";

fn imprint(game: &mut MagicEngine, id: &mut u64, oracle: &str) {
    let card = object_in(game, Some(B), ZoneKind::Graveyard, oracle);
    let decoy = object_in(game, None, ZoneKind::Battlefield, BEARS);
    let pending = game.pending_target_decision().expect("imprint target");
    assert_eq!(pending.authority, A);
    assert!(pending.choose_single(Target::Object(decoy)).is_none());
    let command = pending.choose_single(Target::Object(card)).unwrap();
    *id = game.pending_command_id().unwrap().0;
    committed(&issued(game, id, A, &command));
    both(game, 20);
    priority_round(game, id);
    let mut copy = waiting(game, A);
    for position in [&mut copy, game] {
        let command = if let Some(choice) = position.pending_value_decision() {
            MagicCommand::ChooseValue {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
                value: DecisionValue::Bool(true),
            }
        } else {
            let choice = position.pending_object_choice_decision().unwrap();
            choice.choose(choice.source).unwrap()
        };
        *id = position.pending_command_id().unwrap().0;
        committed(&issued(position, id, A, &command));
        let moved = object_in(position, None, ZoneKind::Exile, oracle);
        assert_eq!(position.object_owner(moved), Some(B));
        both(position, 20);
    }
}

fn fixture(oracle: &str) -> (MagicEngine, u64) {
    let mut rows = vec![
        (SHIELD, A, ZoneKind::Hand),
        (BEARS, A, ZoneKind::Battlefield),
        (BEARS, A, ZoneKind::Graveyard),
        (oracle, B, ZoneKind::Graveyard),
        (BOLT, B, ZoneKind::Hand),
        (MOUNTAIN, B, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n((WASTES, A, ZoneKind::Battlefield), 6));
    let mut game = puzzle(SOURCE, &rows);
    let mut id = 1;
    let object = object_in(&game, Some(A), ZoneKind::Hand, SHIELD);
    let outcome = issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object });
    pay(&mut game, &mut id, &outcome);
    both(&game, 20);
    priority_round(&mut game, &mut id);
    let mut copy = waiting(&game, A);
    let mut next = copy.pending_command_id().unwrap().0;
    imprint(&mut copy, &mut next, oracle);
    imprint(&mut game, &mut id, oracle);
    committed(&pass(&mut game, &mut id));
    cast_bolt(&mut game, &mut id, B);
    activate(&mut game, &mut id, A, SHIELD, 1);
    both(&game, 20);
    (game, id)
}

#[test]
fn exiled_red_card_lets_the_controller_protect_the_opponent() {
    let (mut game, mut id) = fixture(SHOCK);
    protect_bolt(&mut game, &mut id, A, 20);
}

#[test]
fn exiled_colorless_card_supplies_no_source_color() {
    let (game, _) = fixture(MEMNITE);
    for mut position in [root(&game, A).unwrap(), root(&game, B).unwrap(), game] {
        let mut next = 100;
        resolve(&mut position, &mut next);
        assert!(position.pending_object_choice_decision().is_none());
        resolve(&mut position, &mut next);
        assert_eq!(life(&position, B), 17);
    }
}
