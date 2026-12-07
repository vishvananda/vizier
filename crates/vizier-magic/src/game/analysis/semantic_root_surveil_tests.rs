//! Surveil's inspected subset resumes on recipient roots without replaying entry or destruction.
use super::library_inspection::{answer, assert_parity, graph_and_bindings, independent};
use crate::game::test_support::{
    Driver, engine_with_card_source_and_opening, move_to_zone, object_in,
};
use crate::state::{DamageState, ObjectRole, PermanentState, ZoneKind};
use crate::{HypotheticalPosition, MagicCommand, MagicEngine, MagicOutcome, Target};
use vizier_core::{MatchId, PlayerId};

fn pending(destruction: bool, count: usize) -> MagicEngine {
    let (text, kind) = if destruction {
        (
            format!("Destroy target creature.\\nSurveil {count}."),
            "Sorcery",
        )
    } else {
        (
            format!("When this creature enters, surveil {count}."),
            "Creature",
        )
    };
    let source = format!(
        r#"{{"oracle_id":"00000000-0000-4000-8000-000000009901","name":"Generic Survey Subject","layout":"normal","mana_cost":"{{0}}","type_line":"{kind}","power":"2","toughness":"3","oracle_text":"{text}"}}
{{"oracle_id":"00000000-0000-4000-8000-000000009902","name":"Generic Survey Filler","layout":"normal","mana_cost":"{{0}}","type_line":"Creature","power":"2","toughness":"2","oracle_text":""}}"#
    );
    let subject = "00000000-0000-4000-8000-000000009901";
    let filler = "00000000-0000-4000-8000-000000009902";
    let mut engine = engine_with_card_source_and_opening(
        MatchId([241; 16]),
        &source,
        &[filler, filler, filler, subject],
        &[filler, filler],
        1,
    );
    let a = PlayerId(1);
    let b = PlayerId(2);
    let mut driver = Driver::new();
    let spell = object_in(&engine, Some(a), ZoneKind::Hand, subject);
    if destruction {
        let target = object_in(&engine, Some(b), ZoneKind::Hand, filler);
        let timestamp = engine.state.next_timestamp;
        move_to_zone(
            &mut engine,
            target,
            ZoneKind::Battlefield,
            None,
            ObjectRole::Permanent(PermanentState {
                base_controller: b,
                controlled_since: timestamp,
                tapped: false,
                tap_state_epoch: timestamp,
                phased_out: false,
                damage: DamageState {
                    marked: vizier_core::CheckedI64::ZERO,
                    deathtouch_sources: Vec::new(),
                    last_marked_at: None,
                },
                battlefield_timestamp: timestamp,
                last_declared_attacker_turn: None,
            }),
            991,
        );
        let target = object_in(&engine, None, ZoneKind::Battlefield, filler);
        driver.cast_target(&mut engine, a, spell, Target::Object(target));
    } else {
        driver.commit(&mut engine, a, MagicCommand::CastSpell { object: spell });
    }
    for _ in 0..8 {
        if engine.pending_object_group_decision().is_some() {
            return engine;
        }
        assert!(matches!(
            driver.pass_holder(&mut engine),
            MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectGroup(_)
        ));
    }
    panic!("surveil did not suspend");
}

#[test]
fn surveil_recipient_roots_restore_entry_and_destroy_subset_and_order() {
    let a = PlayerId(1);
    for (destruction, count) in [(false, 1), (false, 3), (true, 3)] {
        let engine = pending(destruction, count);
        let (graph, bindings) = graph_and_bindings(&engine);
        let choice = graph.pending_object_group.as_ref().expect("surveil");
        assert_eq!(choice.candidates.len(), count);
        assert_eq!(graph.visible_library.len(), count);
        let native = HypotheticalPosition::new(engine.clone(), 1, bindings);
        let rebuilt = independent(&engine, &graph);
        assert_eq!(
            native.pending_answers(64).unwrap(),
            rebuilt.pending_answers(64).unwrap()
        );
        for selected_count in [0, 1, count] {
            let selected = choice.candidates[..selected_count].to_vec();
            let mut actual = answer(&native, &graph, selected.clone());
            let mut restored = answer(&rebuilt, &graph, selected);
            assert_parity(&actual, &restored);
            if actual.engine.pending_object_group_decision().is_some() {
                let (next, next_bindings) = graph_and_bindings(&actual.engine);
                assert_eq!(next.pending_object_group.as_ref().unwrap().prior.len(), 1);
                let mut order = next
                    .pending_object_group
                    .as_ref()
                    .unwrap()
                    .candidates
                    .clone();
                order.reverse();
                restored = answer(&independent(&actual.engine, &next), &next, order.clone());
                actual = answer(
                    &HypotheticalPosition::new(*actual.engine, 1, next_bindings),
                    &next,
                    order,
                );
                assert_parity(&actual, &restored);
            }
            assert!(restored.engine.pending_object_group_decision().is_none());
            assert_eq!(
                restored
                    .engine
                    .objects_in(restored.engine.location(ZoneKind::Graveyard, Some(a)))
                    .len(),
                selected_count + usize::from(destruction)
            );
            assert_eq!(
                restored
                    .engine
                    .objects_in(
                        restored
                            .engine
                            .location(ZoneKind::Graveyard, Some(PlayerId(2)))
                    )
                    .len(),
                usize::from(destruction)
            );
        }
    }
}
