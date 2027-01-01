use crate::common::{issued, region};
use crate::computed_proliferation::{
    A, B, BEAR, FOREST, answer, cast, committed, fixture, power, settled, waiting,
};
use crate::knight::{root, root_with_graph};
use vizier_magic_wire::state::{ObjectRole, ZoneKind};
use vizier_magic_wire::{MagicEngine, MagicOutcome, SimulationError};

const SPELL: &str = "0fac3187-9b86-4854-854b-a4c203526a64";

fn land_choice() -> MagicEngine {
    let mut rows = vec![(SPELL, ZoneKind::Hand, 0), (BEAR, ZoneKind::Battlefield, 1)];
    rows.extend(std::iter::repeat_n((FOREST, ZoneKind::Battlefield, 0), 4));
    // Every six-card window contains at least two lands and two nonlands.
    for _ in 0..4 {
        rows.push((BEAR, ZoneKind::Library, 0));
        rows.push((FOREST, ZoneKind::Library, 0));
    }
    let (mut game, mut id) = fixture(include_str!("expand_the_sphere.jsonl"), &rows);
    settled(&game, BEAR, 3);
    let outcome = cast(&mut game, &mut id, SPELL);
    assert!(matches!(&outcome, MagicOutcome::SuspendedObjectGroup(_)));
    assert!(matches!(
        root_with_graph(&game, B, |graph| assert!(
            graph.pending_object_group.is_none()
        )),
        Err(SimulationError::IncompleteKnowledge)
    ));
    game
}

fn select(game: &mut MagicEngine, number: usize) {
    let before = region(game, A, ZoneKind::Library);
    let choice = game.pending_object_group_decision().unwrap();
    assert_eq!((choice.player, choice.minimum, choice.maximum), (A, 0, 2));
    assert!(!choice.ordered);
    let selected = choice.candidates[..number].to_vec();
    let command = choice.choose(selected).unwrap();
    let mut id = game.pending_command_id().unwrap().0;
    let outcome = issued(game, &mut id, A, &command);
    if number == 2 {
        committed(&outcome);
    } else {
        assert!(matches!(&outcome, MagicOutcome::SuspendedProliferate(_)));
    }
    let after = region(game, A, ZoneKind::Library);
    assert_eq!(after.len(), before.len() - number);
    // Cards below the inspected six stay together, above the randomized rest.
    assert!(after.ends_with(&before[..before.len() - 6]));
    let context = game.state().active_flow_context().unwrap();
    let tapped = context.objects().filter(|(_, object)| {
        matches!(&object.role, ObjectRole::Permanent(permanent) if permanent.tapped)
    }).count();
    assert_eq!(tapped, 4 + number);
}

#[test]
fn actual_land_arrivals_bound_the_repetitions() {
    let game = land_choice();
    for number in [2, 1, 0] {
        let mut copy = root(&game, A).expect("private library selection");
        select(&mut copy, number);
        let library = region(&copy, A, ZoneKind::Library);
        for completed in 0..2 - number {
            let mut branch = waiting(
                &copy,
                i64::try_from(completed).unwrap(),
                i64::try_from(2 - number - completed).unwrap(),
            );
            let more = completed + number == 0;
            answer(&mut branch, &[BEAR], more);
            answer(&mut copy, &[BEAR], more);
            assert_eq!(power(&branch, BEAR), power(&copy, BEAR));
            assert_eq!(region(&copy, A, ZoneKind::Library), library);
        }
        settled(&copy, BEAR, 5 - i64::try_from(number).unwrap());
    }
}
