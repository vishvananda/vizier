use super::*;
use crate::game::test_support::{CARDS, setup_battlefield};
use crate::state::{DamageSourceAssignment, GameInt};
use vizier_core::MatchId;

pub(in crate::game) fn source_damage_triggers_once_per_event_only_for_positive_received_damage() {
    const SUBJECT: &str = "00000000-0000-4000-8000-000000004411";
    const PROP: &str = "00000000-0000-4000-8000-000000004412";
    super::attached_opponent_tests::attached_opponent_damage_trigger_counts_only_players_opposed_to_its_controller();
    super::attached_opponent_tests::granted_source_combat_damage_trigger_uses_the_enchanted_creature_controller();
    let cards = format!(
        "{CARDS}\n{}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000004411","name":"Generic Damage Observer","layout":"normal","type_line":"Creature","oracle_text":"Enrage — Whenever this creature is dealt damage, draw a card.","keywords":["Enrage"],"power":"3","toughness":"8"}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000004412","name":"Generic Damage Source","layout":"normal","type_line":"Creature","oracle_text":"","power":"1","toughness":"5"}"#,
    );
    let (engine, _, _, subjects, props) = setup_battlefield(
        MatchId(*b"enrage-events-01"),
        &cards,
        &[SUBJECT],
        &[PROP, PROP],
    );
    let subject = subjects[0];
    let assignments = props
        .iter()
        .map(|source| DamageSourceAssignment {
            source: ObjectReference::Live(*source),
            combat: true,
            deathtouch: false,
            infect: None,
            recipients: vec![DamageRecipient::Object {
                object: subject,
                amount: GameInt::new(1),
            }],
            exceptions: crate::state::DamageExceptions::default(),
        })
        .collect();
    let mut damage = DamageEvent {
        results: Vec::new(),
        assignments,
        prevention: Vec::new(),
    };
    let mut observed = Vec::new();
    collect(
        engine.rules_query(),
        &damage,
        &std::collections::BTreeMap::default(),
        engine.state.next_event,
        &mut observed,
    )
    .unwrap();
    assert_eq!(
        observed.len(),
        1,
        "simultaneous sources produce one observation"
    );
    assert_eq!(observed[0].source, ObjectReference::Live(subject));
    assert!(observed[0].captured.is_empty());
    collect(
        engine.rules_query(),
        &damage,
        &std::collections::BTreeMap::default(),
        engine.state.next_event,
        &mut observed,
    )
    .unwrap();
    assert_eq!(observed.len(), 2, "a later damage event triggers again");
    for assignment in &mut damage.assignments {
        assignment.combat = false;
    }
    observed.clear();
    collect(
        engine.rules_query(),
        &damage,
        &std::collections::BTreeMap::default(),
        engine.state.next_event,
        &mut observed,
    )
    .unwrap();
    assert_eq!(observed.len(), 1, "noncombat damage also triggers");
    for assignment in &mut damage.assignments {
        assignment.recipients = vec![DamageRecipient::Object {
            object: subject,
            amount: GameInt::ZERO,
        }];
    }
    observed.clear();
    collect(
        engine.rules_query(),
        &damage,
        &std::collections::BTreeMap::default(),
        engine.state.next_event,
        &mut observed,
    )
    .unwrap();
    assert!(
        observed.is_empty(),
        "zero or fully prevented damage does not trigger"
    );
    damage.assignments[0].recipients = vec![DamageRecipient::Object {
        object: props[0],
        amount: GameInt::new(1),
    }];
    collect(
        engine.rules_query(),
        &damage,
        &std::collections::BTreeMap::default(),
        engine.state.next_event,
        &mut observed,
    )
    .unwrap();
    assert!(
        observed.is_empty(),
        "another recipient does not trigger the subject"
    );
}

#[test]
fn received_damage_captures_one_positive_total_for_the_source_only() {
    const SUBJECT: &str = "00000000-0000-4000-8000-000000004413";
    const PROP: &str = "00000000-0000-4000-8000-000000004412";
    let cards = format!(
        "{CARDS}\n{}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000004413","name":"Generic Damage Reader","layout":"normal","type_line":"Creature","oracle_text":"Whenever this creature is dealt damage, draw that many cards.","power":"3","toughness":"8"}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000004412","name":"Generic Damage Source","layout":"normal","type_line":"Creature","oracle_text":"","power":"1","toughness":"5"}"#,
    );
    let (engine, _, _, subjects, props) = setup_battlefield(
        MatchId(*b"enrage-events-02"),
        &cards,
        &[SUBJECT],
        &[PROP, PROP],
    );
    let recipient = |object, amount| DamageRecipient::Object {
        object,
        amount: GameInt::new(amount),
    };
    let assignment = |source, recipients| DamageSourceAssignment {
        source: ObjectReference::Live(source),
        combat: true,
        deathtouch: false,
        infect: None,
        recipients,
        exceptions: crate::state::DamageExceptions::default(),
    };
    let damage = DamageEvent {
        results: Vec::new(),
        assignments: vec![
            assignment(
                props[0],
                vec![recipient(subjects[0], 2), recipient(props[1], 4)],
            ),
            assignment(props[1], vec![recipient(subjects[0], 3)]),
        ],
        prevention: Vec::new(),
    };
    let mut observed = Vec::new();
    collect(
        engine.rules_query(),
        &damage,
        &std::collections::BTreeMap::default(),
        engine.state.next_event,
        &mut observed,
    )
    .unwrap();
    let [trigger] = observed.as_slice() else {
        panic!("one trigger for both sources")
    };
    let integer = |amount| TypedValue::Integer(GameInt::new(amount));
    assert_eq!(trigger.captured, [integer(5)]);
    let valid = |values: &[TypedValue]| {
        crate::game::trigger_capture_schema::valid(
            &trigger.ability,
            engine.rules_query().pack.catalog(),
            values,
        )
    };
    assert!(valid(&trigger.captured));
    assert!(!valid(&[]));
    assert!(!valid(&[integer(0)]));
    assert!(!valid(&[integer(-1)]));
    assert!(!valid(&[integer(2), integer(3)]));
}
