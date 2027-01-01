//! The first cast outside its caster's hand gains demonstrate (702.144a).
use crate::common::region;
use crate::first_cast::{A, B, answer, cast, main_phase, prompt, resolve, setup, shared};
use crate::knight::{object_in, root, root_with_graph};
use vizier_magic_wire::MagicEngine;
use vizier_magic_wire::state::{CastMethod, ObjectRole, ZoneKind};

const DOCTOR: &str = "9ecf19ba-754e-4bb3-b526-fe9df87a0f08";
const THINK: &str = "fa85c5a2-8e83-4624-a35a-a0bbf17ecbb4";

fn power(game: &MagicEngine) -> i64 {
    let doctor = object_in(game, None, ZoneKind::Battlefield, DOCTOR);
    game.current_characteristics(doctor)
        .unwrap()
        .power
        .unwrap()
        .get()
}

fn waiting() -> MagicEngine {
    let (mut game, mut id) = setup(
        include_str!("the_twelfth_doctor.jsonl"),
        &[
            ("The Twelfth Doctor", A, ZoneKind::Battlefield, 1),
            ("Island", A, ZoneKind::Battlefield, 11),
            ("Think Twice", A, ZoneKind::Hand, 1),
            ("Think Twice", A, ZoneKind::Graveyard, 2),
            ("Island", A, ZoneKind::Library, 7),
            ("Island", B, ZoneKind::Library, 4),
        ],
    );
    for viewer in [A, B] {
        assert_eq!(power(&root(&game, viewer).unwrap()), 4);
    }
    cast(&mut game, &mut id, ZoneKind::Hand, THINK);
    assert_eq!(shared(&game, ZoneKind::Stack).len(), 1);
    resolve(&mut game, &mut id);
    cast(&mut game, &mut id, ZoneKind::Graveyard, THINK);
    assert_eq!(shared(&game, ZoneKind::Stack).len(), 2);
    prompt(&mut game, &mut id);
    game
}

fn copy_order(game: &MagicEngine) {
    let stack = shared(game, ZoneKind::Stack);
    assert_eq!(stack.len(), 4);
    let context = game.state().active_flow_context().unwrap();
    let spells: Vec<_> = stack
        .iter()
        .map(|object| {
            let (_, state) = context.objects().find(|(id, _)| id == object).unwrap();
            match &state.role {
                ObjectRole::Spell(spell) => {
                    Some((spell.controller, spell.cast_via == CastMethod::Copy))
                }
                ObjectRole::StackAbility(_) => None,
                ObjectRole::ZoneCard
                | ObjectRole::Permanent(_)
                | ObjectRole::InherentAbility(_)
                | ObjectRole::Emblem { .. } => panic!("unexpected stack entry"),
            }
        })
        .collect();
    assert_eq!(
        spells,
        [Some((A, false)), Some((A, true)), Some((B, true)), None]
    );
}

#[test]
fn demonstrate_both_roots_order_copies_and_award_one_counter() {
    let live = waiting();
    for viewer in [A, B] {
        let mut game = root(&live, viewer).unwrap();
        let mut id = answer(&mut game, true);
        copy_order(&game);
        assert_eq!(power(&game), 4);
        let hand = |player| region(&game, player, ZoneKind::Hand).len();
        let (own, opponent) = (hand(A), hand(B));
        resolve(&mut game, &mut id);
        assert_eq!(power(&game), 5);
        resolve(&mut game, &mut id);
        assert_eq!(region(&game, B, ZoneKind::Hand).len(), opponent + 1);
        assert_eq!(region(&game, A, ZoneKind::Hand).len(), own);
        resolve(&mut game, &mut id);
        resolve(&mut game, &mut id);
        assert_eq!(region(&game, A, ZoneKind::Hand).len(), own + 2);
        assert_eq!(shared(&game, ZoneKind::Exile).len(), 1);
        assert_eq!(power(&game), 5);
    }
}

#[test]
fn declining_uses_the_first_cast_but_the_next_turn_qualifies() {
    let live = waiting();
    for viewer in [A, B] {
        let mut game = root(&live, viewer).unwrap();
        let mut id = answer(&mut game, false);
        assert_eq!(shared(&game, ZoneKind::Stack).len(), 1);
        resolve(&mut game, &mut id);
        cast(&mut game, &mut id, ZoneKind::Graveyard, THINK);
        assert_eq!(shared(&game, ZoneKind::Stack).len(), 1);
        resolve(&mut game, &mut id);
        assert_eq!(power(&game), 4);
        main_phase(&mut game, &mut id, B);
        let priority = crate::common::pass(&mut game, &mut id);
        assert!(matches!(
            &priority,
            vizier_magic_wire::MagicOutcome::Committed(_)
        ));
        cast(&mut game, &mut id, ZoneKind::Graveyard, THINK);
        assert_eq!(shared(&game, ZoneKind::Stack).len(), 2);
        prompt(&mut game, &mut id);
        answer(&mut game, true);
        copy_order(&game);
    }
}

#[test]
fn demonstrate_rejects_a_different_acceptance_marker() {
    let game = waiting();
    for viewer in [A, B] {
        assert!(
            root_with_graph(&game, viewer, |graph| {
                let original = graph.stack.iter().find(|row| row.spell.is_some()).unwrap();
                graph.pending_object_choice.as_mut().unwrap().candidates[0] = original.object;
            })
            .is_err()
        );
    }
}
