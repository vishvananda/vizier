//! A graveyard discard permission with two slots and a resolution-time choice.
use crate::carried::{A, B, BEAR, ISLAND, MOUNTAIN, SWAMP, cast_target, setup};
use crate::common::{issued, issued_payment_with_picks, pass, region};
use crate::knight::{object_in, resolve, root, root_with_graph, tap_mana};
use vizier_content_magic::CounterKind;
use vizier_magic_wire::state::{DecisionValue, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, SimulationError, counter_kind_id,
};

const SOURCE: &str = include_str!("immortal.jsonl");
const ME: &str = "26ad696e-9f17-4110-9c59-b9211e662900";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const MURDER: &str = "938b4e2c-88d9-4637-bc00-e228920c9a78";

fn kill(game: &mut MagicEngine, id: &mut u64) {
    let target = object_in(game, None, ZoneKind::Battlefield, ME);
    tap_mana(game, id, A, SWAMP, 3);
    cast_target(game, id, MURDER, target);
}

fn assert_counters(game: &MagicEngine, zone: ZoneKind, kind: CounterKind) {
    let object = object_in(game, (zone == ZoneKind::Graveyard).then_some(A), zone, ME);
    let context = game.state().active_flow_context().unwrap();
    let (_, state) = context.objects().find(|(id, _)| *id == object).unwrap();
    let counter = counter_kind_id(kind);
    assert_eq!(state.counters.len(), 1);
    assert_eq!(state.counters[&counter].get(), 1);
    let current = game.current_characteristics(object).unwrap();
    if kind == CounterKind::PlusOnePlusOne {
        assert_eq!(current.power.unwrap().get(), 4);
        assert_eq!(current.toughness.unwrap().get(), 4);
        assert!(state.keyword_counter_stamps.is_none());
    } else {
        assert!(
            state
                .keyword_counter_stamps
                .as_ref()
                .unwrap()
                .contains_key(&counter)
        );
        let keyword = vizier_content_magic::GrantedKeyword::from_counter(kind).unwrap();
        let id = game
            .card_pack()
            .catalog()
            .registries
            .keywords
            .id_for(keyword.oracle_name())
            .unwrap();
        assert!(current.keywords.contains(&id));
    }
}

#[test]
fn two_discard_slots_survive_payment_stack_and_resolution() {
    let (mut game, mut id) = setup(
        SOURCE,
        &[
            (ME, ZoneKind::Battlefield, 1),
            (SWAMP, ZoneKind::Battlefield, 0),
            (SWAMP, ZoneKind::Battlefield, 0),
            (SWAMP, ZoneKind::Battlefield, 0),
            (MURDER, ZoneKind::Hand, 0),
            (FOREST, ZoneKind::Battlefield, 0),
            (FOREST, ZoneKind::Battlefield, 0),
            (FOREST, ZoneKind::Battlefield, 0),
            (ISLAND, ZoneKind::Battlefield, 0),
            (MOUNTAIN, ZoneKind::Battlefield, 0),
            (BEAR, ZoneKind::Hand, 0),
            (ISLAND, ZoneKind::Hand, 0),
            (FOREST, ZoneKind::Hand, 0),
        ],
    );
    for viewer in [A, B] {
        assert_counters(
            &root(&game, viewer).unwrap(),
            ZoneKind::Battlefield,
            CounterKind::PlusOnePlusOne,
        );
    }
    kill(&mut game, &mut id);
    for viewer in [A, B] {
        assert_counters(
            &root(&game, viewer).unwrap(),
            ZoneKind::Graveyard,
            CounterKind::PlusOnePlusOne,
        );
    }
    tap_mana(&mut game, &mut id, A, FOREST, 3);
    tap_mana(&mut game, &mut id, A, ISLAND, 1);
    tap_mana(&mut game, &mut id, A, MOUNTAIN, 1);
    let object = object_in(&game, Some(A), ZoneKind::Graveyard, ME);
    assert!(matches!(
        issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object }),
        MagicOutcome::SuspendedPayment(_)
    ));
    assert!(matches!(
        root(&game, B),
        Err(SimulationError::IncompleteKnowledge)
    ));
    assert!(
        root_with_graph(&game, A, |graph| {
            graph
                .pending_payment
                .as_mut()
                .unwrap()
                .offered_sacrifices
                .pop();
        })
        .is_err()
    );
    let pending_root = root(&game, A).unwrap();
    for mut paying in [game, pending_root] {
        let payment = paying.pending_payment().unwrap();
        assert_eq!(payment.sacrifices.len(), 3);
        let picks = [BEAR, ISLAND].map(|card| object_in(&paying, Some(A), ZoneKind::Hand, card));
        let command = paying.pending_command_id().unwrap();
        assert!(matches!(
            issued_payment_with_picks(&mut paying, &payment, command, &picks),
            MagicOutcome::Committed(_)
        ));
        let kept = object_in(&paying, Some(A), ZoneKind::Hand, FOREST);
        assert_eq!(region(&paying, A, ZoneKind::Hand), [kept]);
        for viewer in [A, B] {
            let mut stack = root(&paying, viewer).unwrap();
            assert_counters(&stack, ZoneKind::Stack, CounterKind::PlusOnePlusOne);
            assert!(
                root_with_graph(&paying, viewer, |graph| {
                    let entry = graph.stack.last_mut().unwrap();
                    let choices = &mut entry.spell.as_mut().unwrap().references.ordered;
                    assert_eq!(choices.len(), 2);
                    choices[1] = choices[0];
                    entry.references.ordered.clone_from(choices);
                })
                .is_err()
            );
            let mut local = 200;
            resolve(&mut stack, &mut local);
            assert_counters(&stack, ZoneKind::Battlefield, CounterKind::PlusOnePlusOne);
            assert_eq!(region(&stack, A, ZoneKind::Graveyard).len(), 3);
        }
    }
}

#[test]
fn combat_options_are_bound_to_the_controller_and_follow_me_to_the_graveyard() {
    let (mut game, mut id) = setup(
        SOURCE,
        &[
            (ME, ZoneKind::Battlefield, 0),
            (SWAMP, ZoneKind::Battlefield, 0),
            (SWAMP, ZoneKind::Battlefield, 0),
            (SWAMP, ZoneKind::Battlefield, 0),
            (MURDER, ZoneKind::Hand, 0),
        ],
    );
    for viewer in [A, B] {
        root(&game, viewer).unwrap();
    }
    for _ in 0..8 {
        if game.pending_value_decision().is_some() {
            break;
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
        ));
    }
    assert!(matches!(
        root(&game, B),
        Err(SimulationError::IncompleteKnowledge)
    ));
    assert!(
        root_with_graph(&game, A, |graph| {
            graph
                .pending_value_choice
                .as_mut()
                .unwrap()
                .candidates
                .pop();
        })
        .is_err()
    );
    let alternatives = [
        CounterKind::PlusOnePlusOne,
        CounterKind::FirstStrike,
        CounterKind::Vigilance,
        CounterKind::Menace,
    ];
    for (index, kind) in alternatives.into_iter().enumerate() {
        let mut live = root(&game, A).unwrap();
        let choice = live.pending_value_decision().unwrap();
        assert_eq!(choice.authority, A);
        assert_eq!(
            choice.candidates,
            (0..4).map(DecisionValue::VoteOption).collect::<Vec<_>>()
        );
        let mut local = live.pending_command_id().unwrap().0;
        let answer = MagicCommand::ChooseValue {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            value: choice.candidates[index].clone(),
        };
        assert!(matches!(
            issued(&mut live, &mut local, A, &answer),
            MagicOutcome::Committed(_)
        ));
        for viewer in [A, B] {
            assert_counters(&root(&live, viewer).unwrap(), ZoneKind::Battlefield, kind);
        }
        kill(&mut live, &mut local);
        for viewer in [A, B] {
            assert_counters(&root(&live, viewer).unwrap(), ZoneKind::Graveyard, kind);
        }
    }
}
