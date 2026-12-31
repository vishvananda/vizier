use super::*;
use crate::game::{
    MagicEngine,
    test_support::{CARDS, setup_battlefield},
};
use crate::state::{
    HistoryFact, HistoryFactKind, HistoryRecipient, HistorySpan, TeamId, TeamParticipation,
    TeamState,
};
use vizier_core::MatchId;
const SUBJECT: &str = "00000000-0000-4000-8000-00000000b701";

fn scene() -> (
    MagicEngine,
    crate::game::test_support::Driver,
    vizier_core::ObjectId,
) {
    let cards = format!(
        "{CARDS}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000b701","name":"Generic Bloodthirst Subject","layout":"normal","type_line":"Creature","oracle_text":"Bloodthirst 2\nBloodthirst X","power":"2","toughness":"2","keywords":["Bloodthirst"]}"#
    );
    let (engine, _, driver, first, _) =
        setup_battlefield(MatchId([71; 16]), &cards, &[SUBJECT], &[]);
    (engine, driver, first[0])
}
fn record(engine: &mut MagicEngine, recipient: PlayerId, amount: i64) {
    let flow = engine.rules_query().address().flow;
    let turn = engine.active_flow().turn.turn;
    let game = engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .unwrap();
    game.rules_history.facts.push(HistoryFact {
        flow,
        turn,
        span: HistorySpan::Turn,
        kind: HistoryFactKind::Damage {
            source: None,
            source_types: 0,
            recipient_types: 0,
            recipient: HistoryRecipient::Player(recipient),
            amount: amount.into(),
        },
    });
}
fn counters(engine: &MagicEngine, controller: PlayerId) -> i64 {
    let id = engine.pack.id_for_oracle(SUBJECT).unwrap();
    let abilities = engine
        .pack
        .abilities(id)
        .iter()
        .map(|a| a.id)
        .collect::<Vec<_>>();
    engine
        .rules_query()
        .entry_counters_for_abilities(&abilities, None, None, controller, None)
        .unwrap()
        .values()
        .map(|v| v.get())
        .sum()
}

fn committed_damage(
    engine: &mut MagicEngine,
    driver: &mut crate::game::test_support::Driver,
    source: vizier_core::ObjectId,
    player: PlayerId,
    amount: i64,
) {
    use crate::state::{
        DamageEvent, DamageRecipient, DamageSourceAssignment, MagicEventKind, ObjectReference,
        RuleTag, RulesSource,
    };
    committed(&engine.commit(
        driver.meta(engine, PlayerId(1)),
        RulesSource::Rule(RuleTag(998)),
        vec![MagicEventKind::DamageDealt(DamageEvent {
            results: Vec::new(),
            assignments: vec![DamageSourceAssignment {
                source: ObjectReference::Live(source),
                combat: false,
                deathtouch: false,
                infect: None,
                recipients: vec![DamageRecipient::Player {
                    game: engine.state.root_game,
                    player,
                    amount: amount.into(),
                }],
                exceptions: crate::state::DamageExceptions::default(),
            }],
            prevention: Vec::new(),
        })],
    ));
    driver.next_command += 1;
}

pub(crate) fn entry_counts_damage_not_life_and_survives_snapshot_without_journal() {
    let (mut engine, mut driver, source) = scene();
    assert_eq!(counters(&engine, PlayerId(1)), 0);
    let game = engine.state.root_game;
    committed(&engine.commit(
        driver.meta(&engine, PlayerId(1)),
        crate::state::RulesSource::Rule(crate::state::RuleTag(997)),
        vec![crate::state::MagicEventKind::LifeChanged {
            game,
            player: PlayerId(2),
            before: 20.into(),
            after: 7.into(),
        }],
    ));
    driver.next_command += 1;
    assert_eq!(
        counters(&engine, PlayerId(1)),
        0,
        "life loss has no damage fact"
    );
    committed_damage(&mut engine, &mut driver, source, PlayerId(1), 5);
    assert_eq!(
        counters(&engine, PlayerId(1)),
        0,
        "controller damage does not qualify"
    );
    committed_damage(&mut engine, &mut driver, source, PlayerId(2), 3);
    committed_damage(&mut engine, &mut driver, source, PlayerId(2), 4);
    assert_eq!(
        counters(&engine, PlayerId(1)),
        9,
        "fixed and X instances apply separately"
    );
    assert_eq!(
        counters(&engine, PlayerId(2)),
        7,
        "prospective controller defines opponents"
    );
    let mut restored = MagicEngine::from_serialization_record(
        engine.card_pack().clone(),
        engine.serialization_record(),
    )
    .unwrap();
    restored.batches.clear();
    assert_eq!(counters(&restored, PlayerId(1)), 9);
    let game = engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .unwrap();
    let mut updated: Vec<_> = game.rules_history.facts.iter().cloned().collect();
    for fact in &mut updated {
        fact.span = HistorySpan::Game;
    }
    game.rules_history.facts = crate::state::HistoryFacts::from(updated);
    assert_eq!(
        counters(&engine, PlayerId(1)),
        0,
        "retained game damage is not turn damage"
    );
}

pub(crate) fn damage_query_sums_opponents_excludes_teammates_and_refuses_overflow() {
    let mut engine = scene().0;
    // The query reads the full player ring rather than selecting one opponent.
    let game = engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .unwrap();
    let mut third = game.players[&PlayerId(2)].clone();
    third.id = PlayerId(3);
    game.players.insert(third.id, third);
    record(&mut engine, PlayerId(2), 3);
    record(&mut engine, PlayerId(3), 4);
    assert_eq!(
        opponents_damage(engine.rules_query(), PlayerId(1)).unwrap(),
        7
    );
    let game = engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .unwrap();
    let team = TeamId(1);
    game.teams.insert(
        team,
        TeamState {
            id: team,
            members: vec![PlayerId(1), PlayerId(3)],
            participation: TeamParticipation::Playing,
            starting_shared_life: None,
            shared_life: None,
            counters: std::collections::BTreeMap::default(),
            designations: Vec::new(),
        },
    );
    assert_eq!(
        opponents_damage(engine.rules_query(), PlayerId(1)).unwrap(),
        3
    );
    record(&mut engine, PlayerId(2), i64::MAX);
    assert!(opponents_damage(engine.rules_query(), PlayerId(1)).is_err());
}

fn committed(outcome: &crate::game::MagicOutcome) {
    assert!(
        matches!(outcome, crate::game::MagicOutcome::Committed(_)),
        "{outcome:?}"
    );
}
