use crate::game::test_support::{
    Driver, engine_with_card_source_and_opening, move_to_zone, object_in,
};
use crate::state::{DamageState, ObjectRole, PermanentState, ZoneKind};
use crate::{MagicCommand, MagicOutcome};
use vizier_core::{CheckedI64, MatchId, PlayerId};

const SOURCE: &str = "00000000-0000-4000-8000-000000008901";
const LAND: &str = "00000000-0000-4000-8000-000000008902";

pub(super) fn return_commits_before_surveil_and_checkpoints_resume_once() {
    exercise_chosen_movement(|_| {});
}

pub(in crate::game) fn exercise_chosen_movement(mut inspect: impl FnMut(&crate::MagicEngine)) {
    let a = PlayerId(1);
    let b = PlayerId(2);
    for (self_return, desert) in [(false, true), (false, false), (true, true)] {
        let source = [
            serde_json::json!({
                "oracle_id": SOURCE, "name": "Generic Return Source", "layout": "normal",
                "type_line": "Land — Desert",
                "oracle_text": "When this land enters, return a land you control to its owner's hand. If another Desert was returned this way, surveil 1."
            }).to_string(),
            serde_json::json!({
                "oracle_id": LAND, "name": "Generic Borrowed Land", "layout": "normal",
                "type_line": if desert { "Land — Desert" } else { "Land" }, "oracle_text": "{T}: Add {C}."
            }).to_string(),
        ].join("\n");
        let mut engine = engine_with_card_source_and_opening(
            MatchId(*b"chosen-return001"),
            &source,
            &[SOURCE; 6],
            &[LAND; 6],
            1,
        );
        let original_hand_count = engine
            .objects_in(engine.location(ZoneKind::Hand, Some(b)))
            .len();
        let borrowed = object_in(&engine, Some(b), ZoneKind::Hand, LAND);
        let timestamp = engine.state.next_timestamp;
        move_to_zone(
            &mut engine,
            borrowed,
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
        let borrowed = object_in(&engine, None, ZoneKind::Battlefield, LAND);
        let mut driver = Driver::new();
        driver.enter_main(&mut engine);
        let entrant = object_in(&engine, Some(a), ZoneKind::Hand, SOURCE);
        driver.commit(&mut engine, a, MagicCommand::PlayLand { object: entrant });
        driver.pass_holder(&mut engine);
        let MagicOutcome::SuspendedObjectChoice(choice) = driver.pass_holder(&mut engine) else {
            panic!("return must choose at resolution");
        };
        driver.checkpoint(&engine);
        let entrant = object_in(&engine, None, ZoneKind::Battlefield, SOURCE);
        let chosen = if self_return { entrant } else { borrowed };
        let outcome = driver.submit(
            &mut engine,
            a,
            choice.choose(chosen).unwrap(),
            "return chosen land".to_owned(),
        );
        if self_return || !desert {
            assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        } else {
            let MagicOutcome::SuspendedObjectGroup(surveil) = outcome else {
                panic!("another Desert must surveil: {outcome:?}");
            };
            assert_eq!((surveil.minimum, surveil.maximum), (0, 1));
            assert_eq!(
                engine
                    .objects_in(engine.location(ZoneKind::Hand, Some(b)))
                    .len(),
                original_hand_count
            );
            driver.checkpoint(&engine);
            let cursor = engine.in_flight.as_ref().expect("surveil continuation");
            let (rebuilt, _) = super::super::rebuild_object_group_prefix(
                &engine,
                cursor.subject.object(),
                cursor.decision_player,
                crate::ObjectGroupChoiceKind::LibrarySelection,
                &cursor.object_group_selections,
            )
            .expect("recipient rebuilds the chosen return prefix");
            assert!(
                super::super::equivalent_region_card_pending(
                    &engine,
                    &rebuilt,
                    cursor.evaluation.as_ref().expect("native evaluation"),
                ),
                "rebuilt: {rebuilt:?}; native: {:?}",
                cursor.evaluation,
            );
            let mut wrong_live_operand = rebuilt.clone();
            wrong_live_operand.continuation.registers.values[17] =
                Some(crate::state::EvaluationValue::Int(2));
            assert!(!super::super::equivalent_region_card_pending(
                &engine,
                &wrong_live_operand,
                &rebuilt,
            ));
            // The pending surveil is inside the branch of the successful
            // return, so no later instruction reads that outcome. Its
            // position proves it: the other branch is a different resolution.
            let mut dead_return_outcome = rebuilt.clone();
            dead_return_outcome.continuation.registers.values[14] =
                Some(crate::state::EvaluationValue::Bool(false));
            assert!(super::super::equivalent_region_card_pending(
                &engine,
                &dead_return_outcome,
                &rebuilt,
            ));
            let mut other_branch = rebuilt.clone();
            let step = other_branch
                .continuation
                .cursor
                .frames
                .last_mut()
                .and_then(|frame| frame.path.last_mut())
                .expect("the branch of the successful return");
            assert_eq!(step.branch, crate::state::EvaluationBranch::Then);
            step.branch = crate::state::EvaluationBranch::Else;
            assert!(!super::super::equivalent_region_card_pending(
                &engine,
                &other_branch,
                &rebuilt,
            ));
            inspect(&engine);
            let top = surveil.candidates[0];
            driver.commit(&mut engine, a, surveil.choose(vec![top]).unwrap());
            assert_eq!(
                engine
                    .objects_in(engine.location(ZoneKind::Graveyard, Some(a)))
                    .len(),
                1
            );
        }
        driver.checkpoint(&engine);
        assert!(
            engine
                .objects_in(engine.location(ZoneKind::Stack, None))
                .is_empty()
        );
    }
}

pub(super) fn empty_resolution_choice_completes_without_an_event_change() {
    const BOUNCE: &str = "00000000-0000-4000-8000-000000008903";
    let source = [
        serde_json::json!({
            "oracle_id": SOURCE, "name": "Generic Empty Choice Source", "layout": "normal",
            "type_line": "Land — Desert",
            "oracle_text": "When this land enters, return a land you control to its owner's hand. If another Desert was returned this way, surveil 1."
        }).to_string(),
        serde_json::json!({
            "oracle_id": BOUNCE, "name": "Generic Bounce", "layout": "normal",
            "type_line": "Instant", "mana_cost": "{0}",
            "oracle_text": "Return target permanent to its owner's hand."
        }).to_string(),
        serde_json::json!({
            "oracle_id": LAND, "name": "Generic Filler Land", "layout": "normal",
            "type_line": "Land", "oracle_text": "{T}: Add {C}."
        }).to_string(),
    ].join("\n");
    let a = PlayerId(1);
    let mut engine = engine_with_card_source_and_opening(
        MatchId(*b"empty-return0001"),
        &source,
        &[SOURCE, SOURCE, BOUNCE, BOUNCE, LAND],
        &[LAND; 6],
        4,
    );
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let library = engine.location(ZoneKind::Library, Some(a));
    let untouched = engine.objects_in(library).to_vec();
    assert!(!untouched.is_empty());
    let entrant = object_in(&engine, Some(a), ZoneKind::Hand, SOURCE);
    driver.commit(&mut engine, a, MagicCommand::PlayLand { object: entrant });
    let entrant = object_in(&engine, None, ZoneKind::Battlefield, SOURCE);
    let bounce = object_in(&engine, Some(a), ZoneKind::Hand, BOUNCE);
    driver.cast_target(&mut engine, a, bounce, crate::game::Target::Object(entrant));
    driver.pass_holder(&mut engine);
    driver.pass_holder(&mut engine);
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .is_empty()
    );
    driver.checkpoint(&engine);
    driver.pass_holder(&mut engine);
    let outcome = driver.pass_holder(&mut engine);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    driver.checkpoint(&engine);
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Stack, None))
            .is_empty()
    );
    assert_eq!(engine.objects_in(library), untouched);
}
