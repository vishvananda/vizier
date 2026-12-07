use super::test_support::{CARDS, setup_battlefield};
use vizier_content_magic::{CounterKind, OpponentCounterThreshold};
use vizier_core::{CheckedI64, MatchId, PlayerId};

const SUBJECT: &str = "00000000-0000-4000-8000-000000004799";
fn scene() -> (super::MagicEngine, vizier_core::ObjectId) {
    let cards = format!(
        "{CARDS}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000004799","name":"Generic Live Poison Subject","layout":"normal","type_line":"Creature","oracle_text":"Flying\nCorrupted — As long as an opponent has three or more poison counters, this creature has double strike.","power":"2","toughness":"3","keywords":["Flying","Corrupted"]}"#
    );
    let (engine, _, _, sources, _) =
        setup_battlefield(MatchId(*b"corrupted-tests1"), &cards, &[SUBJECT], &[]);
    (engine, sources[0])
}

pub(super) fn live_threshold_excludes_controller_teammates_and_departed_opponents() {
    let (engine, _) = scene();
    let mut game = engine.active_game().clone();
    let controller = PlayerId(1);
    let opponent = PlayerId(2);
    let counter = super::source_counter::kind_id(CounterKind::Poison);
    let condition = OpponentCounterThreshold {
        counter: CounterKind::Poison,
        count: 3,
    };
    game.players
        .get_mut(&controller)
        .unwrap()
        .counters
        .insert(counter, CheckedI64::new(3));
    game.players
        .get_mut(&opponent)
        .unwrap()
        .counters
        .insert(counter, CheckedI64::new(2));
    assert!(!crate::state::opponent_counter_condition::holds(
        &game, controller, condition
    ));
    game.players
        .get_mut(&opponent)
        .unwrap()
        .counters
        .insert(counter, CheckedI64::new(3));
    assert!(crate::state::opponent_counter_condition::holds(
        &game, controller, condition
    ));
    game.players.get_mut(&opponent).unwrap().participation =
        crate::state::PlayerParticipation::Left {
            event: vizier_core::EventSeq(1),
        };
    assert!(!crate::state::opponent_counter_condition::holds(
        &game, controller, condition
    ));
    game.players.get_mut(&opponent).unwrap().participation =
        crate::state::PlayerParticipation::Playing;
    let team = crate::state::TeamId(1);
    game.teams.insert(
        team,
        crate::state::TeamState {
            id: team,
            members: vec![controller, opponent],
            participation: crate::state::TeamParticipation::Playing,
            starting_shared_life: None,
            shared_life: None,
            counters: std::collections::BTreeMap::default(),
            designations: Vec::new(),
        },
    );
    assert!(!crate::state::opponent_counter_condition::holds(
        &game, controller, condition
    ));
}

pub(super) fn continuous_keyword_grant_tracks_counter_changes() {
    let (mut engine, source) = scene();
    let double = engine
        .pack
        .catalog()
        .registries
        .keywords
        .id_for("Double strike")
        .unwrap();
    let flying = engine
        .pack
        .catalog()
        .registries
        .keywords
        .id_for("Flying")
        .unwrap();
    let counter = super::source_counter::kind_id(CounterKind::Poison);
    for (count, enabled) in [(2, false), (3, true), (4, true), (2, false)] {
        use crate::state::{
            CauseRef, CommittedEvent, EventProvenance, MagicEventKind, RuleTag, RulesSource,
            VisibilityScope,
        };
        let before = engine.active_game().players[&PlayerId(2)]
            .counters
            .get(&counter)
            .copied()
            .unwrap_or(CheckedI64::ZERO);
        let event = CommittedEvent {
            sequence: engine.state.next_event,
            provenance: EventProvenance {
                source: RulesSource::Rule(RuleTag(731)),
                cause: CauseRef::Rule(RuleTag(731)),
                parent: None,
                transaction: engine.state.next_transaction,
            },
            visibility: VisibilityScope::Public,
            kind: MagicEventKind::PlayerCounterChanged {
                game: engine.state.root_game,
                player: PlayerId(2),
                kind: counter,
                before,
                after: CheckedI64::new(count),
            },
        };
        crate::state::apply_committed_event(&mut engine.state, &event).unwrap();
        let current = engine.current_characteristics_shared(source).unwrap();
        assert!(current.keywords.contains(&flying));
        assert_eq!(current.keywords.contains(&double), enabled);
    }
}
