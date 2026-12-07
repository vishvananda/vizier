//! Announced gifts survive every cast declaration before targets and payment.
use super::*;
use crate::game::test_support::{Driver, engine_with_card_source_and_opening, object_in};
use crate::game::{MagicCommand, MagicOutcome};
use crate::state::{GameInt, ModeId, ZoneKind};
use vizier_core::MatchId;

pub(in crate::game) fn retains_election_through_modes_variables_and_back_face() {
    const SUBJECT: &str = "00000000-0000-4000-8000-000000009175";
    for (back, variable, modal) in [
        (false, false, true),
        (false, true, false),
        (true, false, false),
        (true, true, true),
    ] {
        let text = if modal {
            "Gift a card\nChoose one —\n• You gain 2 life.\n• You gain 3 life."
        } else {
            "Gift a card\nYou gain 2 life."
        };
        let face = serde_json::json!({"name": "Generic Gift Face", "type_line": "Instant", "mana_cost": if variable { "{X}" } else { "{0}" }, "oracle_text": text});
        let source = if back {
            serde_json::json!({"oracle_id": SUBJECT, "name": "Generic Plain Face // Generic Gift Face", "layout": "modal_dfc", "card_faces": [{"name": "Generic Plain Face", "type_line": "Instant", "mana_cost": "{0}", "oracle_text": "You gain 1 life."}, face]})
        } else {
            let mut source = face;
            source["oracle_id"] = SUBJECT.into();
            source["layout"] = "normal".into();
            source
        };
        let mut engine = engine_with_card_source_and_opening(
            MatchId([0x75; 16]),
            &source.to_string(),
            &[SUBJECT; 4],
            &[SUBJECT; 4],
            1,
        );
        let mut driver = Driver::new();
        let subject = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SUBJECT);
        let outcome = driver.submit(
            &mut engine,
            PlayerId(1),
            if back {
                MagicCommand::PlayBackFace { object: subject }
            } else {
                MagicCommand::CastSpell { object: subject }
            },
            String::new(),
        );
        let MagicOutcome::Suspended(decision) = outcome else {
            panic!("gift election: {outcome:?}");
        };
        driver.checkpoint(&engine);
        let mut outcome = driver.submit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ChooseTargets {
                decision_id: decision.id,
                decision_revision: decision.expected_revision,
                groups: vec![TargetSelection {
                    group_id: 0,
                    targets: vec![Target::Player(PlayerId(2))],
                    divisions: vec![],
                }],
            },
            String::new(),
        );
        if modal {
            let MagicOutcome::SuspendedModes(decision) = outcome else {
                panic!("mode election: {outcome:?}");
            };
            driver.checkpoint(&engine);
            outcome = driver.submit(
                &mut engine,
                PlayerId(1),
                decision.choose_modes(vec![ModeId(2)]).unwrap(),
                String::new(),
            );
        }
        if variable {
            let MagicOutcome::SuspendedVariables(decision) = outcome else {
                panic!("X election: {outcome:?}");
            };
            driver.checkpoint(&engine);
            outcome = driver.submit(
                &mut engine,
                PlayerId(1),
                decision.choose_x(GameInt::ZERO).unwrap(),
                String::new(),
            );
        }
        assert!(
            matches!(outcome, MagicOutcome::Committed(_)),
            "cast: {outcome:?}"
        );
        driver.checkpoint(&engine);
        driver.next_command += 1;
        driver.pass_window(&mut engine);
        assert_eq!(
            engine.player(PlayerId(1)).unwrap().life.get(),
            if modal { 23 } else { 22 }
        );
        assert_eq!(
            engine
                .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(2))))
                .len(),
            2,
            "back={back} variable={variable} modal={modal}"
        );
    }
}

#[test]
fn concurrent_spells_keep_independent_gift_promises_after_checkpoint() {
    const SUBJECT: &str = "00000000-0000-4000-8000-000000009176";
    let source = serde_json::json!({"oracle_id": SUBJECT, "name": "Generic Concurrent Offering", "layout": "normal", "type_line": "Instant", "mana_cost": "{0}", "oracle_text": "Gift a card\nYou gain 2 life."});
    let mut engine = engine_with_card_source_and_opening(
        MatchId([0x76; 16]),
        &source.to_string(),
        &[SUBJECT; 6],
        &[SUBJECT; 6],
        2,
    );
    let mut driver = Driver::new();
    for promised in [true, false] {
        let subject = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SUBJECT);
        let outcome = driver.submit(
            &mut engine,
            PlayerId(1),
            MagicCommand::CastSpell { object: subject },
            String::new(),
        );
        let MagicOutcome::Suspended(decision) = outcome else {
            panic!("{outcome:?}");
        };
        driver.checkpoint(&engine);
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ChooseTargets {
                decision_id: decision.id,
                decision_revision: decision.expected_revision,
                groups: vec![TargetSelection {
                    group_id: 0,
                    targets: if promised {
                        vec![Target::Player(PlayerId(2))]
                    } else {
                        vec![]
                    },
                    divisions: vec![],
                }],
            },
        );
    }
    driver.checkpoint(&engine);
    driver.pass_window(&mut engine);
    assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 22);
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(2))))
            .len(),
        2
    );
    driver.checkpoint(&engine);
    driver.pass_window(&mut engine);
    assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 24);
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(2))))
            .len(),
        3
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))
            .len(),
        2
    );
}
