use vizier_core::{CheckedI64, MatchId, PlayerId};

use crate::game::test_support::{
    Driver, engine_with_card_source_and_opening, move_to_zone, object_in,
};
use crate::game::{MagicOutcome, Target};
use crate::state::{DamageState, ObjectRole, PermanentState, ZoneKind};

const SPELL: &str = "00000000-0000-4000-8000-000000008701";
const SUBJECT: &str = "00000000-0000-4000-8000-000000008702";
const FILLER: &str = "00000000-0000-4000-8000-000000008703";
const CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000008701","name":"Generic Return and Survey","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Return target nonland permanent to its owner's hand. Surveil 3."}
{"oracle_id":"00000000-0000-4000-8000-000000008702","name":"Generic Borrowed Subject","layout":"normal","mana_cost":"{0}","type_line":"Artifact Creature","oracle_text":"","power":"1","toughness":"1"}
{"oracle_id":"00000000-0000-4000-8000-000000008703","name":"Generic Survey Filler","layout":"normal","mana_cost":"{0}","type_line":"Artifact Creature","oracle_text":"","power":"1","toughness":"1"}"#;

pub(in crate::game) fn return_precedes_surveil_and_subset_choices_resume_without_repeating_it() {
    super::super::surveil_composed_tests::counter_and_token_prefixes_stage_before_trailing_surveil_choice();
    super::super::destroy_surveil_tests::destruction_precedes_surveil_and_resumes_without_repeating_it();
    exercise_composed_surveil(CARDS, ZoneKind::Hand);
}

pub(in crate::game::resolution_evaluation) fn destroy_precedes_surveil_and_subset_choices_resume_without_repeating_it()
 {
    let source = CARDS.replace(
        "Return target nonland permanent to its owner's hand. Surveil 3.",
        "Destroy target creature.\\nSurveil 3.",
    );
    exercise_composed_surveil(&source, ZoneKind::Graveyard);
}

fn exercise_composed_surveil(source: &str, destination: ZoneKind) {
    let a = PlayerId(1);
    let b = PlayerId(2);
    for moved_count in [0, 1, 3] {
        let mut engine = engine_with_card_source_and_opening(
            MatchId(*b"return-survey001"),
            source,
            &[FILLER, FILLER, FILLER, SPELL],
            &[FILLER, SUBJECT],
            1,
        );
        let target = object_in(&engine, Some(b), ZoneKind::Hand, SUBJECT);
        let timestamp = engine.state.next_timestamp;
        move_to_zone(
            &mut engine,
            target,
            ZoneKind::Battlefield,
            None,
            ObjectRole::Permanent(PermanentState {
                base_controller: a,
                controlled_since: timestamp,
                tapped: false,
                tap_state_epoch: timestamp,
                phased_out: false,
                damage: DamageState {
                    marked: CheckedI64::ZERO,
                    deathtouch_sources: Vec::new(),
                    last_marked_at: None,
                },
                battlefield_timestamp: timestamp,
                last_declared_attacker_turn: None,
            }),
            900,
        );
        let target = object_in(&engine, None, ZoneKind::Battlefield, SUBJECT);
        let spell = object_in(&engine, Some(a), ZoneKind::Hand, SPELL);
        let library = engine.location(ZoneKind::Library, Some(a));
        let top = engine
            .objects_in(library)
            .iter()
            .rev()
            .copied()
            .collect::<Vec<_>>();
        let mut driver = Driver::new();
        driver.cast_target(&mut engine, a, spell, Target::Object(target));
        driver.pass_holder(&mut engine);
        let MagicOutcome::SuspendedObjectGroup(choice) = driver.pass_holder(&mut engine) else {
            panic!("surveil must ask for its subset");
        };
        assert_eq!(choice.candidates, top);
        assert_eq!((choice.minimum, choice.maximum), (0, 3));
        assert!(engine.objects_in(engine.location(destination, Some(b)))
            .iter().any(|object| engine.card_definition(*object)
                == engine.pack.id_for_oracle(SUBJECT)));
        assert!(
            engine
                .objects_in(engine.location(ZoneKind::Battlefield, None))
                .is_empty()
        );
        driver.checkpoint(&engine);
        let moved = top[..moved_count].to_vec();
        let outcome = driver.submit(
            &mut engine,
            a,
            choice.choose(moved.clone()).unwrap(),
            "surveil subset".to_owned(),
        );
        let remaining = top[moved_count..].iter().rev().copied().collect::<Vec<_>>();
        if let MagicOutcome::SuspendedObjectGroup(order) = outcome {
            assert_eq!(order.candidates.len(), remaining.len());
            driver.checkpoint(&engine);
            driver.commit(&mut engine, a, order.choose(remaining.clone()).unwrap());
        } else {
            assert!(
                matches!(outcome, MagicOutcome::Committed(_)),
                "moved {moved_count}: {outcome:?}"
            );
        }
        assert_eq!(
            engine.objects_in(library),
            remaining.iter().rev().copied().collect::<Vec<_>>()
        );
        let graveyard = engine.location(ZoneKind::Graveyard, Some(a));
        assert_eq!(engine.objects_in(graveyard).len(), moved_count + 1);
        assert!(engine.stack_objects().is_empty());
    }
}
