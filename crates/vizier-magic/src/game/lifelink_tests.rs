use crate::game::MagicEngine;
use crate::game::damage_life_gain::gain_events;
use crate::game::test_support::{
    BEARS, CARDS, declare_attack, resolve_unblocked_combat, setup_two_creatures,
};
use crate::state::{
    DamageEvent, DamageRecipient, DamageSourceAssignment, MagicEventKind, ObjectReference,
};
use vizier_core::{MatchId, PlayerId};

const LIFELINK: &str = "00000000-0000-4000-8000-00000000a515";

pub(super) fn assert_lifelink_behavior() {
    let cards = format!(
        "{CARDS}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000a515","name":"Generic Lifelink Tester","layout":"normal","mana_cost":"{1}{W}","type_line":"Creature — Knight","oracle_text":"Lifelink","power":"2","toughness":"2","keywords":["Lifelink"]}"#,
    );
    let (mut engine, initial, mut driver, source, other) =
        setup_two_creatures(MatchId(*b"lifelink-tests01"), &cards, LIFELINK, BEARS);
    let damage = DamageEvent {
        results: Vec::new(),
        assignments: vec![DamageSourceAssignment {
            source: ObjectReference::Live(source),
            combat: false,
            deathtouch: false,
            infect: None,
            recipients: vec![
                DamageRecipient::Player {
                    game: engine.state.active_flow_address().game,
                    player: PlayerId(2),
                    amount: 3.into(),
                },
                DamageRecipient::Object {
                    object: other,
                    amount: 2.into(),
                },
            ],
            exceptions: crate::state::DamageExceptions::default(),
        }],
        prevention: Vec::new(),
    };
    let gains =
        gain_events(&engine.state, engine.query_environment(), &damage).expect("lifelink gains");
    assert!(matches!(gains.as_slice(), [MagicEventKind::LifeChanged {
        player: PlayerId(1), before, after, ..
    }] if before.get() == 20 && after.get() == 25));
    let other_damage = DamageEvent {
        results: Vec::new(),
        assignments: vec![DamageSourceAssignment {
            source: ObjectReference::Live(other),
            combat: true,
            deathtouch: false,
            infect: None,
            recipients: vec![DamageRecipient::Player {
                game: engine.state.active_flow_address().game,
                player: PlayerId(1),
                amount: 2.into(),
            }],
            exceptions: crate::state::DamageExceptions::default(),
        }],
        prevention: Vec::new(),
    };
    assert!(
        gain_events(&engine.state, engine.query_environment(), &other_damage,)
            .expect("ordinary damage")
            .is_empty()
    );

    declare_attack(&mut engine, &mut driver, source);
    resolve_unblocked_combat(&mut engine, &mut driver);
    assert_eq!(
        engine.player(PlayerId(1)).expect("controller").life.get(),
        22
    );
    assert_eq!(engine.player(PlayerId(2)).expect("defender").life.get(), 18);
    assert!(
        engine
            .batches()
            .iter()
            .flat_map(|batch| &batch.events)
            .any(|event| {
                matches!(&event.kind, MagicEventKind::LifeChanged {
            player: PlayerId(1), before, after, ..
        } if before.get() == 20 && after.get() == 22)
            })
    );
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}
