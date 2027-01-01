use crate::common::advance_quietly;
use crate::computed_proliferation::{
    A, B, BEAR, FOREST, answer, cast, committed, fixture, power, resolve, settled, waiting,
};
use crate::knight::{object_in, root};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{AbilityActivation, MagicCommand, MagicEngine, MagicOutcome};

const BUTLER: &str = "f088817a-570d-4480-bc59-f2ad6675a71b";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
const ORNITHOPTER: &str = "a3a98bc9-caa0-49b7-951c-fe4e4f54e4ba";

fn start() -> (MagicEngine, u64) {
    let mut rows = vec![
        (BUTLER, ZoneKind::Battlefield, 0),
        (FOREST, ZoneKind::Battlefield, 0),
        (BEAR, ZoneKind::Battlefield, 0),
        (MEMNITE, ZoneKind::Hand, 0),
        (ORNITHOPTER, ZoneKind::Hand, 0),
    ];
    rows.extend(std::iter::repeat_n((FOREST, ZoneKind::Library, 0), 4));
    let (mut game, mut id) = fixture(include_str!("tromell.jsonl"), &rows);
    // Advance beyond setup so neither original creature entered this turn.
    let mut opponent_turn = false;
    for _ in 0..128 {
        let flow = game.state().active_flow_context().unwrap();
        let turn = &flow.flow().turn;
        opponent_turn |= turn.normal_turn_player == B;
        if opponent_turn && turn.normal_turn_player == A && turn.phase == PhaseKind::PrecombatMain {
            return (game, id);
        }
        committed(&advance_quietly(&mut game, &mut id));
    }
    panic!("next main phase")
}

fn activate(game: &mut MagicEngine, id: &mut u64) -> MagicOutcome {
    let source = object_in(game, None, ZoneKind::Battlefield, BUTLER);
    let activation = AbilityActivation {
        source,
        ability_ordinal: 1,
    };
    resolve(game, id, &MagicCommand::ActivateAbility { activation })
}

#[test]
fn only_current_nontoken_creatures_that_entered_this_turn_count() {
    let (mut game, mut id) = start();
    settled(&game, BUTLER, 2);
    let mut none = root(&game, A).unwrap();
    let mut branch_id = 1000;
    committed(&activate(&mut none, &mut branch_id));
    settled(&none, BEAR, 2);
    committed(&cast(&mut game, &mut id, MEMNITE));
    settled(&game, MEMNITE, 2);
    let mut one = root(&game, A).unwrap();
    assert!(matches!(
        &activate(&mut one, &mut branch_id),
        MagicOutcome::SuspendedProliferate(_)
    ));
    let mut branch = waiting(&one, 0, 1);
    answer(&mut branch, &[MEMNITE], false);
    settled(&branch, MEMNITE, 3);

    committed(&cast(&mut game, &mut id, ORNITHOPTER));
    settled(&game, ORNITHOPTER, 1);
    assert!(matches!(
        &activate(&mut game, &mut id),
        MagicOutcome::SuspendedProliferate(_)
    ));
    let mut first = waiting(&game, 0, 2);
    answer(&mut first, &[MEMNITE], true);
    assert_eq!(power(&first, MEMNITE), 3);
    assert_eq!(power(&first, ORNITHOPTER), 1);
    let mut second = waiting(&first, 1, 1);
    answer(&mut second, &[MEMNITE, ORNITHOPTER], false);
    settled(&second, MEMNITE, 4);
    settled(&second, ORNITHOPTER, 2);
    settled(&second, BEAR, 2);
}
