use super::damage_toxic::counter_events;
use super::test_support::{
    BEARS, CARDS, FOREST, declare_attack, resolve_unblocked_combat, setup_two_creatures,
    supported_source,
};
use crate::state::{
    DamageEvent, DamageRecipient, DamageSourceAssignment, MagicEventKind, ObjectReference,
};
use vizier_core::{MatchId, PlayerId};

const TOXIC: &str = "00000000-0000-4000-8000-00000000a703";
const SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-00000000a703","name":"Generic Toxic Tester","layout":"normal","mana_cost":"{0}","type_line":"Creature — Scout","oracle_text":"Toxic 1\nToxic 2","power":"4","toughness":"4","keywords":["Toxic"]}"#;

pub(super) fn only_positive_combat_damage_to_players_gives_total_toxic_value() {
    let cards = format!("{CARDS}\n{SOURCE}");
    let (engine, _, _, source, other) =
        setup_two_creatures(MatchId(*b"toxic-damage-001"), &cards, TOXIC, BEARS);
    for (combat, amount, player, expected) in [
        (true, 1, true, 3),
        (true, 7, true, 3),
        (false, 7, true, 0),
        (true, 0, true, 0),
        (true, 2, false, 0),
    ] {
        let damage = DamageEvent {
            results: Vec::new(),
            assignments: vec![DamageSourceAssignment {
                source: ObjectReference::Live(source),
                combat,
                deathtouch: false,
                infect: None,
                recipients: vec![if player {
                    DamageRecipient::Player {
                        game: engine.state.active_game_id(),
                        player: PlayerId(2),
                        amount: amount.into(),
                    }
                } else {
                    DamageRecipient::Object {
                        object: other,
                        amount: amount.into(),
                    }
                }],
                exceptions: crate::state::DamageExceptions::default(),
            }],
            prevention: Vec::new(),
        };
        let events = counter_events(
            &engine.state,
            &engine.pack,
            &engine.characteristic_rules,
            &damage,
        )
        .unwrap();
        if expected == 0 {
            assert!(events.is_empty());
        } else {
            assert!(
                matches!(events.as_slice(), [MagicEventKind::PlayerCounterChanged {
                player: PlayerId(2), kind, before, after, ..
            }] if *kind == super::counter_kind::POISON_COUNTER && before.get() == 0 && after.get() == expected)
            );
        }
    }
    let ordinary = DamageEvent {
        results: Vec::new(),
        assignments: vec![DamageSourceAssignment {
            source: ObjectReference::Live(other),
            combat: true,
            deathtouch: false,
            infect: None,
            recipients: vec![DamageRecipient::Player {
                game: engine.state.active_game_id(),
                player: PlayerId(1),
                amount: 2.into(),
            }],
            exceptions: crate::state::DamageExceptions::default(),
        }],
        prevention: Vec::new(),
    };
    assert!(
        counter_events(
            &engine.state,
            &engine.pack,
            &engine.characteristic_rules,
            &ordinary
        )
        .unwrap()
        .is_empty()
    );
}

pub(super) fn combat_adds_poison_without_a_trigger_and_replays() {
    let cards = format!("{CARDS}\n{SOURCE}");
    let (mut engine, initial, mut driver, source, _) =
        setup_two_creatures(MatchId(*b"toxic-combat-001"), &cards, TOXIC, BEARS);
    declare_attack(&mut engine, &mut driver, source);
    resolve_unblocked_combat(&mut engine, &mut driver);
    let defender = engine.player(PlayerId(2)).unwrap();
    assert_eq!(defender.life.get(), 16);
    assert_eq!(
        defender.counters[&super::counter_kind::POISON_COUNTER].get(),
        3
    );
    assert!(
        engine
            .batches()
            .iter()
            .flat_map(|batch| &batch.events)
            .any(|event| matches!(event.kind, MagicEventKind::PlayerCounterChanged { .. }))
    );
    assert_eq!(
        super::MagicEngine::production_replay(initial, engine.batches()).unwrap(),
        engine.state
    );
}

/// A pack with no toxic card still applies a counter doubler to the poison
/// counters of infect damage (rules 120.3b and 702.90b).
#[test]
fn a_pack_without_toxic_doubles_infect_poison() {
    const ELF: &str = "9d95d173-5c7f-4e0c-bcdc-9b90fcd7339b";
    const VORINCLEX: &str = "5a3fdf5a-bff8-4896-b288-3f43f9a72d9b";
    let rows = supported_source()
        .lines()
        .filter(|line| {
            [ELF, VORINCLEX, FOREST]
                .iter()
                .any(|id| line.contains(&format!("\"oracle_id\":\"{id}\"")))
        })
        .collect::<Vec<_>>()
        .join("\n");
    let pack = super::test_support::oracle_fixture_pack(&rows);
    assert!(!pack.has_toxic());
    let (mut engine, _, mut driver, creatures, _) =
        super::test_support::setup_battlefield_with_pack(
            MatchId(*b"infect-doubled-1"),
            pack,
            &[ELF, VORINCLEX],
            &[],
        );
    declare_attack(&mut engine, &mut driver, creatures[0]);
    resolve_unblocked_combat(&mut engine, &mut driver);
    let defender = engine.player(PlayerId(2)).expect("defender");
    assert_eq!(
        defender.counters[&super::counter_kind::POISON_COUNTER].get(),
        2
    );
}

#[test]
fn concurrent_toxic_sources_use_exact_live_and_last_known_incarnations() {
    let cards = format!("{CARDS}\n{SOURCE}");
    let (mut engine, _, _, subjects, _) =
        super::test_support::setup_battlefield(MatchId([172; 16]), &cards, &[TOXIC, TOXIC], &[]);
    let first = subjects[0];
    let second = subjects[1];
    super::test_support::move_to_zone(
        &mut engine,
        first,
        crate::state::ZoneKind::Graveyard,
        Some(PlayerId(1)),
        crate::state::ObjectRole::ZoneCard,
        701,
    );
    let known = engine
        .state
        .last_known
        .iter()
        .find(|(_, value)| value.object.id == first)
        .unwrap()
        .0;
    let recipient = DamageRecipient::Player {
        game: engine.state.active_game_id(),
        player: PlayerId(2),
        amount: 1.into(),
    };
    let assignment = |source| DamageSourceAssignment {
        source,
        combat: true,
        deathtouch: false,
        infect: None,
        recipients: vec![recipient],
        exceptions: crate::state::DamageExceptions::default(),
    };
    let damage = DamageEvent {
        results: Vec::new(),
        assignments: vec![
            assignment(ObjectReference::LastKnown(known)),
            assignment(ObjectReference::Live(second)),
        ],
        prevention: Vec::new(),
    };
    let events = counter_events(
        &engine.state,
        &engine.pack,
        &engine.characteristic_rules,
        &damage,
    )
    .unwrap();
    assert!(
        matches!(events.as_slice(), [MagicEventKind::PlayerCounterChanged { before, after, .. }] if before.get() == 0 && after.get() == 6)
    );
    assert!(engine.state.objects().get(first).is_none());
    let stale = DamageEvent {
        results: Vec::new(),
        assignments: vec![assignment(ObjectReference::Live(first))],
        prevention: Vec::new(),
    };
    assert!(
        counter_events(
            &engine.state,
            &engine.pack,
            &engine.characteristic_rules,
            &stale
        )
        .is_err()
    );
}
