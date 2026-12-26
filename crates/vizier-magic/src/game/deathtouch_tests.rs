use super::damage_triggers;
use super::prevention::DamageResolution;
use super::test_support::{CARDS, setup_battlefield};
use crate::state::{
    CombatDamageAssignment, CombatDamageRecipient, DamageDivision, DamageEvent, DamageRecipient,
    DamageSourceAssignment, ObjectReference, TypedValue,
};
use vizier_core::{CheckedI64, MatchId, PlayerId};

pub(in crate::game) fn assert_deathtouch_sets_lethal_assignment_and_damage_provenance() {
    const TOUCH: &str = "00000000-0000-4000-8000-000000009911";
    const VICTIM: &str = "00000000-0000-4000-8000-000000009912";
    let cards = concat!(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000009911","name":"Generic Toucher","layout":"normal","mana_cost":"{B}","type_line":"Creature — Warrior","oracle_text":"Deathtouch\nWhenever this creature deals combat damage to a player, that player loses life equal to the number of creature cards in your graveyard.","power":"1","toughness":"4","keywords":["Deathtouch"]}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000009912","name":"Generic Victim","layout":"normal","mana_cost":"{3}","type_line":"Creature — Beast","oracle_text":"","power":"0","toughness":"5","keywords":[]}"#,
    );
    let cards = format!("{CARDS}\n{cards}");
    let (engine, _, _, attackers, blockers) =
        setup_battlefield(MatchId(*b"deathtouch-test1"), &cards, &[TOUCH], &[VICTIM]);
    let attacker = attackers[0];
    let blocker = blockers[0];
    assert_eq!(engine.lethal_damage(blocker).unwrap(), CheckedI64::new(5));
    assert_eq!(
        engine.lethal_damage_from(attacker, blocker).unwrap(),
        CheckedI64::new(1)
    );
    let events = engine
        .damage_events(&[CombatDamageAssignment {
            source: attacker,
            recipients: vec![DamageDivision {
                recipient: CombatDamageRecipient::Object(ObjectReference::Live(blocker)),
                amount: CheckedI64::new(1),
            }],
        }])
        .unwrap();
    assert_eq!(events.len(), 1);
    assert!(events[0].combat && events[0].deathtouch);
    assert_eq!(
        events[0].recipients,
        [DamageRecipient::Object {
            object: blocker,
            amount: CheckedI64::new(1),
        }]
    );

    let mut damage = DamageEvent {
        results: Vec::new(),
        assignments: vec![DamageSourceAssignment {
            source: ObjectReference::Live(attacker),
            combat: false,
            deathtouch: true,
            infect: None,
            recipients: vec![DamageRecipient::Player {
                game: engine.state.active_game_id(),
                player: PlayerId(2),
                amount: CheckedI64::new(1),
            }],
            exceptions: crate::state::DamageExceptions::default(),
        }],
        prevention: Vec::new(),
    };
    let mut observed = Vec::new();
    let resolved = engine.damage_after_prevention(damage.clone()).unwrap();
    assert!(matches!(resolved, DamageResolution::Complete {
        damage: Some(damage), ..
    } if damage.assignments[0].deathtouch && !damage.assignments[0].combat));
    damage_triggers::collect(
        engine.rules_query(),
        &damage,
        &std::collections::BTreeMap::default(),
        engine.state.next_event,
        &mut observed,
    )
    .unwrap();
    assert!(observed.is_empty());
    damage.assignments[0].combat = true;
    damage_triggers::collect(
        engine.rules_query(),
        &damage,
        &std::collections::BTreeMap::default(),
        engine.state.next_event,
        &mut observed,
    )
    .unwrap();
    assert_eq!(observed.len(), 1);
    assert_eq!(observed[0].captured, [TypedValue::Player(PlayerId(2))]);
}
