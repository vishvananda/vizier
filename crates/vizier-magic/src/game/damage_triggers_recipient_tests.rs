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
        engine.state.next_event,
        &mut observed,
    )
    .unwrap();
    assert!(
        observed.is_empty(),
        "another recipient does not trigger the subject"
    );
}
