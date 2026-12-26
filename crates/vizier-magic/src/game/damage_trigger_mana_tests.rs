use super::*;
use crate::game::test_support::{CARDS, setup_battlefield};
use crate::state::DamageSourceAssignment;
use vizier_core::{MatchId, PlayerId};

pub(super) fn damage_mana_keeps_amount_without_changing_other_combat_capture_shapes() {
    const MANA: &str = "00000000-0000-4000-8000-000000001b11";
    const DRAW: &str = "00000000-0000-4000-8000-000000001b12";
    let cards = format!(
        "{CARDS}\n{}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000001b11","name":"Generic Damage Mana","layout":"normal","type_line":"Creature","power":"2","toughness":"2","oracle_text":"Whenever this creature deals combat damage to a player, add that much {G}. Until end of turn, you don't lose this mana as steps and phases end."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000001b12","name":"Generic Damage Draw","layout":"normal","type_line":"Creature","power":"2","toughness":"2","oracle_text":"Whenever this creature deals combat damage to a player, draw a card."}"#,
    );
    let (engine, _, _, sources, _) =
        setup_battlefield(MatchId(*b"combat-mana-test"), &cards, &[MANA, DRAW], &[]);
    let event = |combat, amount| DamageEvent {
        results: Vec::new(),
        assignments: sources
            .iter()
            .map(|source| DamageSourceAssignment {
                source: ObjectReference::Live(*source),
                combat,
                deathtouch: false,
                infect: None,
                recipients: vec![DamageRecipient::Player {
                    game: engine.state.active_flow_address().game,
                    player: PlayerId(2),
                    amount,
                }],
                exceptions: crate::state::DamageExceptions::default(),
            })
            .collect(),
        prevention: Vec::new(),
    };
    let mut observed = Vec::new();
    for event in [event(false, 3.into()), event(true, 0.into())] {
        collect(
            (&engine).into(),
            &event,
            &std::collections::BTreeMap::default(),
            EventSeq(10),
            &mut observed,
        )
        .unwrap();
    }
    assert!(observed.is_empty());
    collect(
        (&engine).into(),
        &event(true, 3.into()),
        &std::collections::BTreeMap::default(),
        EventSeq(11),
        &mut observed,
    )
    .unwrap();
    assert_eq!(observed.len(), 2);
    let ability = &observed
        .iter()
        .find(|trigger| trigger.source == ObjectReference::Live(sources[0]))
        .unwrap()
        .ability;
    let mut catalog = engine.pack.catalog().clone();
    let program = &mut catalog.programs
        [usize::try_from(ability.programs.resolution.unwrap().index()).unwrap()];
    let quantity = *program
        .parameters
        .iter()
        .find(|p| p.value_type == vizier_rules::ValueType::Int)
        .unwrap();
    program.parameters.retain(|p| *p != quantity);
    program.operations.insert(
        0,
        vizier_rules::Operation::ConstInt {
            out: quantity,
            value: 7,
        },
    );
    vizier_rules::verify(program, &vizier_rules::NativeRegistry::default()).unwrap();
    assert!(
        !captures_event_amount(&catalog, ability),
        "constant production does not consume the damage amount"
    );
    for trigger in observed {
        let mana = trigger.source == ObjectReference::Live(sources[0]);
        let expected = if mana {
            vec![
                TypedValue::Player(PlayerId(2)),
                TypedValue::Integer(3.into()),
            ]
        } else {
            vec![TypedValue::Player(PlayerId(2))]
        };
        assert_eq!(trigger.captured, expected);
        assert!(super::super::trigger_capture_schema::valid(
            &trigger.ability,
            engine.pack.catalog(),
            &expected
        ));
        let wrong = if mana {
            vec![TypedValue::Player(PlayerId(2))]
        } else {
            vec![
                TypedValue::Player(PlayerId(2)),
                TypedValue::Integer(3.into()),
            ]
        };
        assert!(!super::super::trigger_capture_schema::valid(
            &trigger.ability,
            engine.pack.catalog(),
            &wrong
        ));
    }
}
