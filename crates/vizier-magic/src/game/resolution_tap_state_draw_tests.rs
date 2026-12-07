//! Counterexample for scalar decisions with no event between their answers.

use crate::game::test_support::{Driver, engine_with_cardpack_and_opening, object_in};
use crate::state::{DecisionValue, ObjectRole, ZoneKind};
use crate::{CommandRejection, MagicCommand, MagicEngine, MagicOutcome};
use vizier_core::{MatchId, PlayerId};

pub(super) fn consecutive_choices_preserve_draw_and_checkpoint() {
    const SPELL: &str = "00000000-0000-4000-8000-00000000e502";
    const ARTIFACT: &str = "00000000-0000-4000-8000-00000000e503";
    let source = concat!(
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000e502","name":"Generic Optional Tap Draw","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"You may tap or untap target artifact, creature, or land.\nDraw a card."}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000e503","name":"Generic Target Artifact","layout":"normal","mana_cost":"{0}","type_line":"Artifact Creature","power":"1","toughness":"3","oracle_text":""}"#,
    );
    let pack = crate::game::test_support::oracle_fixture_pack(source);
    let mut deck = vec![SPELL; 12];
    deck.push(ARTIFACT);
    let mut engine = engine_with_cardpack_and_opening(
        MatchId(*b"tap-draw-choices"),
        pack,
        &deck,
        &[SPELL; 12],
        4,
    );
    let player = PlayerId(1);
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let target = object_in(&engine, Some(player), ZoneKind::Hand, ARTIFACT);
    driver.commit(
        &mut engine,
        player,
        MagicCommand::CastSpell { object: target },
    );
    driver.resolve(&mut engine);
    let target = object_in(&engine, None, ZoneKind::Battlefield, ARTIFACT);
    for (answers, tapped) in [
        (vec![true], true),
        (vec![false, false], true),
        (vec![false, true], false),
    ] {
        let library = engine.location(ZoneKind::Library, Some(player));
        let before = engine.objects_in(library).len();
        let spell = object_in(&engine, Some(player), ZoneKind::Hand, SPELL);
        driver.cast_target(
            &mut engine,
            player,
            spell,
            crate::game::Target::Object(target),
        );
        driver.pass_holder(&mut engine);
        let outcome = driver.pass_holder(&mut engine);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
            ),
            "{outcome:?}"
        );
        let next_command = driver.next_command;
        driver.next_command = engine.pending_command_id().expect("retained resolution").0;
        let mut previous_revision = None;
        for (index, answer) in answers.iter().enumerate() {
            let decision = engine.pending_value_decision().expect("next scalar choice");
            if let Some(revision) = previous_revision {
                assert!(decision.expected_revision > revision);
                let before_stale = engine.serialization_record();
                let stale = driver.submit(
                    &mut engine,
                    player,
                    MagicCommand::ChooseValue {
                        decision_id: decision.id,
                        decision_revision: revision,
                        value: DecisionValue::Bool(true),
                    },
                    String::new(),
                );
                assert_eq!(
                    stale,
                    MagicOutcome::Rejected(CommandRejection::IllegalObjectDecision)
                );
                assert_eq!(engine.serialization_record(), before_stale);
            }
            previous_revision = Some(decision.expected_revision);
            assert_eq!(
                engine.objects_in(library).len(),
                before,
                "draw waits for choices"
            );
            driver.checkpoint(&engine);
            let command = MagicCommand::ChooseValue {
                decision_id: decision.id,
                decision_revision: decision.expected_revision,
                value: DecisionValue::Bool(*answer),
            };
            let outcome = driver.submit(&mut engine, player, command, String::new());
            if index + 1 == answers.len() {
                assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
            } else {
                assert!(
                    matches!(outcome, MagicOutcome::SuspendedValueChoice(_)),
                    "{outcome:?}"
                );
            }
        }
        driver.next_command = next_command;
        assert_eq!(engine.objects_in(library).len(), before - 1);
        assert!(engine.pending_value_decision().is_none());
        let ObjectRole::Permanent(permanent) = &engine.state().objects().get(target).unwrap().role
        else {
            panic!("target permanent");
        };
        assert_eq!(permanent.tapped, tapped);
    }
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches()).unwrap(),
        *engine.state()
    );
}
