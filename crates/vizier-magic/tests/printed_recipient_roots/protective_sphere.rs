//! Rules 602.2b and 609.7. A red activation can choose the opposing spell.
use crate::knight::{object_in, resolve, root, root_with_graph};
use crate::shared_color_sources::{
    A, B, BEARS, BOLT, MOUNTAIN, WASTES, activate, both, cast_bolt, committed, life,
    priority_round, protect_bolt, puzzle, waiting,
};
use vizier_magic_wire::state::ZoneKind;
use vizier_magic_wire::{MagicEngine, SimulationError};

const SOURCE: &str = include_str!("protective_sphere.jsonl");
const SPHERE: &str = "2037c4bf-bf0d-46ab-8b4b-61d9a50c431e";

fn fixture(land: &str, copies: usize) -> MagicEngine {
    let mut rows = vec![
        (SPHERE, B, ZoneKind::Battlefield),
        (BEARS, A, ZoneKind::Battlefield),
    ];
    for _ in 0..copies {
        rows.extend([
            (land, B, ZoneKind::Battlefield),
            (MOUNTAIN, A, ZoneKind::Battlefield),
            (BOLT, A, ZoneKind::Hand),
        ]);
    }
    puzzle(SOURCE, &rows)
}

#[test]
fn red_payment_binds_a_spell_and_retains_its_departed_incarnation() {
    let mut game = fixture(MOUNTAIN, 2);
    let mut id = 1;
    cast_bolt(&mut game, &mut id, A);
    activate(&mut game, &mut id, B, SPHERE, 0);
    both(&game, 19);
    protect_bolt(&mut game, &mut id, B, 19);

    // The first shield still refers to the old spell. Choosing it again
    // leaves the second spell of the same name free to deal damage.
    cast_bolt(&mut game, &mut id, A);
    activate(&mut game, &mut id, B, SPHERE, 0);
    priority_round(&mut game, &mut id);
    assert!(matches!(
        root_with_graph(&game, B, |graph| {
            let choice = graph.pending_object_choice.as_mut().unwrap();
            assert_eq!(choice.retained_candidates.len(), 1);
            choice.retained_candidates.clear();
        }),
        Err(SimulationError::InvalidObservation)
    ));
    let copy = waiting(&game, B);
    for mut position in [copy, game] {
        let spell = object_in(&position, None, ZoneKind::Stack, BOLT);
        let card = object_in(&position, Some(A), ZoneKind::Graveyard, BOLT);
        let pending = position.pending_object_choice_decision().unwrap();
        assert_eq!(pending.candidates.len(), 2);
        assert!(pending.choose(spell).is_some());
        assert!(pending.choose(card).is_none());
        let old = pending.candidates.iter().find(|id| **id != spell).unwrap();
        let command = pending.choose(*old).unwrap();
        let mut next = position.pending_command_id().unwrap().0;
        committed(&crate::common::issued(
            &mut position,
            &mut next,
            B,
            &command,
        ));
        resolve(&mut position, &mut next);
        both(&position, 15);
    }
}

#[test]
fn colorless_payment_spends_life_and_leaves_the_spell_effective() {
    let mut game = fixture(WASTES, 1);
    let mut id = 1;
    cast_bolt(&mut game, &mut id, A);
    activate(&mut game, &mut id, B, SPHERE, 0);
    both(&game, 19);
    for mut position in [root(&game, A).unwrap(), root(&game, B).unwrap(), game] {
        let mut next = 100;
        resolve(&mut position, &mut next);
        assert!(position.pending_object_choice_decision().is_none());
        resolve(&mut position, &mut next);
        assert_eq!(life(&position, B), 16);
    }
}
