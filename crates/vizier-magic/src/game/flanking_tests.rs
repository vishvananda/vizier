use super::*;

const FLANKER: &str = "00000000-0000-4000-8000-000000009425";
const BLOCKER: &str = "00000000-0000-4000-8000-000000009426";

fn cards() -> String {
    format!(
        "{CARDS}\n{}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000009425","name":"Generic Flanker","layout":"normal","mana_cost":"{0}","type_line":"Creature — Knight","oracle_text":"Flanking","power":"0","toughness":"4","keywords":["Flanking"]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000009426","name":"Generic Blocker","layout":"normal","mana_cost":"{0}","type_line":"Creature — Beast","oracle_text":"Hexproof","power":"2","toughness":"4","keywords":["Hexproof"]}"#,
    )
}

pub(super) fn blocking_origin_and_captured_subject_control_flanking() {
    let (mut engine, _, mut driver, attackers, blockers) = setup_battlefield(
        MatchId(*b"flanking-origin1"),
        &cards(),
        &[FLANKER],
        &[BLOCKER],
    );
    declare_attack(&mut engine, &mut driver, attackers[0]);
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: vec![BlockAssignment {
                blocker: blockers[0],
                attacker: attackers[0],
            }],
        },
    );
    assert_eq!(engine.stack_objects().len(), 1);
    assert_eq!(
        engine.current_characteristics(blockers[0]).unwrap().power,
        Some(CheckedI64::new(2))
    );
    let combat = engine.active_flow().combat.clone().unwrap();
    for (origin, count) in [
        (crate::state::BlockOrigin::Declared, 1),
        (crate::state::BlockOrigin::EffectMadeBlocking, 1),
        (crate::state::BlockOrigin::PutBlocking, 0),
    ] {
        let mut observed_combat = combat.clone();
        observed_combat.blockers[0].origin = origin;
        let triggers = super::super::delayed_destruction::combat_block_triggers(
            &engine,
            &observed_combat,
            engine.state.next_event,
        )
        .unwrap();
        assert_eq!(triggers.len(), count);
        if let Some(trigger) = triggers.first() {
            assert_eq!(trigger.source, ObjectReference::Live(attackers[0]));
            assert_eq!(
                trigger.captured,
                vec![TypedValue::Object(ObjectReference::Live(blockers[0]))]
            );
        }
    }
    // The trigger's historical blocker capture survives a checkpoint.
    let mut engine =
        MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
            .unwrap();
    driver.pass_window(&mut engine);
    let blocker = engine.current_characteristics(blockers[0]).unwrap();
    assert_eq!(blocker.power, Some(CheckedI64::new(1)));
    assert_eq!(blocker.toughness, Some(CheckedI64::new(3)));
    assert!(engine.stack_objects().is_empty());
}

pub(super) fn immune_blocker_and_defensive_flanker_do_not_trigger() {
    for (attacker, blocker) in [(FLANKER, FLANKER), (BLOCKER, FLANKER)] {
        let (mut engine, _, mut driver, attackers, blockers) = setup_battlefield(
            MatchId(*b"flanking-immune1"),
            &cards(),
            &[attacker],
            &[blocker],
        );
        declare_attack(&mut engine, &mut driver, attackers[0]);
        driver.commit(
            &mut engine,
            PlayerId(2),
            MagicCommand::DeclareBlockers {
                blocks: vec![BlockAssignment {
                    blocker: blockers[0],
                    attacker: attackers[0],
                }],
            },
        );
        assert!(engine.stack_objects().is_empty());
        let characteristics = engine.current_characteristics(blockers[0]).unwrap();
        assert_eq!(characteristics.power, Some(CheckedI64::new(0)));
        assert_eq!(characteristics.toughness, Some(CheckedI64::new(4)));
    }
}

#[test]
fn flanking_does_not_follow_a_blocker_into_a_new_incarnation() {
    for resolve_before_departure in [false, true] {
        let (mut engine, _, mut driver, attackers, blockers) = setup_battlefield(
            MatchId(*b"flanking-reenter"),
            &cards(),
            &[FLANKER],
            &[BLOCKER],
        );
        declare_attack(&mut engine, &mut driver, attackers[0]);
        driver.commit(
            &mut engine,
            PlayerId(2),
            MagicCommand::DeclareBlockers {
                blocks: vec![BlockAssignment {
                    blocker: blockers[0],
                    attacker: attackers[0],
                }],
            },
        );
        let role = engine
            .state
            .objects()
            .get(blockers[0])
            .unwrap()
            .role
            .clone();
        let definition = engine.card_definition(blockers[0]);
        if resolve_before_departure {
            driver.pass_window(&mut engine);
            assert_eq!(
                engine.current_characteristics(blockers[0]).unwrap().power,
                Some(1.into())
            );
        }
        let hand_object = return_to_hand(&mut engine, &mut driver, blockers[0]);
        move_to_zone(
            &mut engine,
            hand_object,
            ZoneKind::Battlefield,
            None,
            role,
            driver.next_command,
        );
        driver.next_command += 1;
        let returned = engine
            .rules_query()
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .iter()
            .copied()
            .find(|id| engine.card_definition(*id) == definition)
            .unwrap();
        assert_ne!(returned, blockers[0]);
        if !resolve_before_departure {
            driver.pass_window(&mut engine);
        }
        let restored = MagicEngine::from_serialization_record(
            engine.pack.clone(),
            engine.serialization_record(),
        )
        .unwrap();
        let current = restored.current_characteristics(returned).unwrap();
        assert_eq!(current.power, Some(2.into()));
        assert_eq!(current.toughness, Some(4.into()));
    }
}
