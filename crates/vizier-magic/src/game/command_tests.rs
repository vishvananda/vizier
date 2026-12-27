use vizier_core::{CheckedI64, MatchId};

use super::*;
use crate::CardPack;
use crate::game::ExecutionMode;
use crate::state::RuleTag;

const CARDS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/vertical-slice.jsonl"
));

pub(super) fn buffer_engine() -> MagicEngine {
    MagicEngine::new(
        MatchId(*b"buffer-stage-001"),
        [3; 32],
        CardPack::from_json_lines(CARDS).expect("pack"),
        [(PlayerId(1), Vec::new()), (PlayerId(2), Vec::new())],
    )
    .expect("engine")
}

fn life_change(game: crate::state::GameInstanceId, before: i64, after: i64) -> MagicEventKind {
    MagicEventKind::LifeChanged {
        game,
        player: PlayerId(1),
        before: CheckedI64::new(before),
        after: CheckedI64::new(after),
    }
}

#[test]
fn reused_event_buffer_preserves_history_and_initial_batch_provenance() {
    let engine = buffer_engine();
    let queries = engine.query_environment();
    let game = engine.state.root_game;
    for (mode, width) in [
        ExecutionMode::Checked,
        ExecutionMode::Production,
        ExecutionMode::Search,
    ]
    .into_iter()
    .flat_map(|mode| [1_i64, 64].map(|width| (mode, width)))
    {
        let mut state = engine.state.clone();
        let mut transaction = boundary_work::transaction(&mut state, 1_000, mode);
        let mut observed = Vec::new();
        let mut context = BoundaryContext {
            opened_draw_step: None,
            creations: created_together::Creations::default(),
            pack: queries.pack,
            rules: queries.rules,
            queries,
            observed_triggers: &mut observed,
            source: RulesSource::Rule(RuleTag(1)),
            deferred_life_losses: None,
            control_changes: None,
            lifelink: Vec::new(),
            tap_payers: Vec::new(),
        };
        let mut events: Vec<CommittedEvent> = Vec::with_capacity(16);
        let buffer = events.as_ptr();
        let batches = [
            vec![life_change(game, 20, 21)],
            (0..width)
                .map(|index| life_change(game, 21 + index, 22 + index))
                .collect(),
        ];
        for batch in batches.clone() {
            let parent = events.last().map(|event| event.sequence);
            let cause = parent.map_or(CauseRef::Command(ClientCommandId(1)), CauseRef::Event);
            events = stage_boundary_events_with_buffer(
                &mut transaction,
                &mut context,
                cause,
                parent,
                batch,
                events,
                None,
            )
            .expect("staged life gain");
            if width == 1 {
                assert_eq!(events.as_ptr(), buffer, "reuse the available capacity");
            }
        }
        assert!(events.iter().any(|event| matches!(
            event.kind,
            MagicEventKind::RulesHistoryChanged { .. }
                | MagicEventKind::RulesHistoryAppended { .. }
        )));
        for pair in events.windows(2) {
            assert_eq!(pair[1].provenance.parent, Some(pair[0].sequence));
            assert_eq!(pair[1].provenance.cause, CauseRef::Event(pair[0].sequence));
        }
        assert_eq!(
            transaction.state().instances.get(game).unwrap().players[&PlayerId(1)].life,
            CheckedI64::new(21 + width)
        );
        transaction.commit().expect("commit");

        let mut initial_state = engine.state.clone();
        let mut transaction = boundary_work::transaction(&mut initial_state, 1_000, mode);
        let staged = stage_initial_mutations(
            &mut transaction,
            queries,
            &mut Vec::new(),
            RulesSource::Rule(RuleTag(1)),
            CauseRef::Command(ClientCommandId(1)),
            batches.into_iter().map(InitialMutation::Events).collect(),
            &[],
        )
        .expect("initial batches");
        transaction.commit().expect("commit initial batches");
        assert_eq!(staged.events, events);
        assert_eq!(initial_state, state);
        assert_eq!(initial_state.canonical_hash(), state.canonical_hash());
    }
}

#[test]
fn reused_event_buffer_rejects_empty_or_stale_batches_and_rolls_back() {
    let engine = buffer_engine();
    let queries = engine.query_environment();
    let game = engine.state.root_game;
    for mode in [ExecutionMode::Checked, ExecutionMode::Production] {
        for empty in [true, false] {
            let mut state = engine.state.clone();
            let mut transaction = boundary_work::transaction(&mut state, 1_000, mode);
            let mut observed = Vec::new();
            let mut context = BoundaryContext {
                opened_draw_step: None,
                creations: created_together::Creations::default(),
                pack: queries.pack,
                rules: queries.rules,
                queries,
                observed_triggers: &mut observed,
                source: RulesSource::Rule(RuleTag(1)),
                deferred_life_losses: None,
                control_changes: None,
                lifelink: Vec::new(),
                tap_payers: Vec::new(),
            };
            let events = stage_boundary_events(
                &mut transaction,
                &mut context,
                CauseRef::Command(ClientCommandId(1)),
                None,
                vec![life_change(game, 20, 21)],
            )
            .expect("valid prefix");
            let parent = events.last().unwrap().sequence;
            let kinds = if empty {
                Vec::new()
            } else {
                vec![life_change(game, 20, 30)]
            };
            let result = stage_boundary_events_with_buffer(
                &mut transaction,
                &mut context,
                CauseRef::Event(parent),
                Some(parent),
                kinds,
                events,
                None,
            );
            assert!(result.is_err());
            if empty {
                assert!(matches!(result, Err(EngineFault::EmptyEventTransaction)));
            }
            drop(transaction);
            assert_eq!(state, engine.state);
            assert_eq!(state.canonical_hash(), engine.state.canonical_hash());
        }
    }
}

#[test]
fn long_state_based_work_resumes_without_changing_events() {
    let (chunked_state, chunked_events, yields, completed) = synthetic_state_based_transaction(16);
    let (single_state, single_events, single_yields, single_completed) =
        synthetic_state_based_transaction(128);

    assert_eq!(completed, 70);
    assert_eq!(single_completed, completed);
    assert_eq!(yields, 4);
    assert_eq!(single_yields, 0);
    assert_eq!(chunked_events, single_events);
    assert_eq!(chunked_state, single_state);
    assert_eq!(
        chunked_state.canonical_hash(),
        single_state.canonical_hash()
    );
}

fn synthetic_state_based_transaction(
    work_budget: usize,
) -> (MagicState, Vec<CommittedEvent>, usize, u64) {
    let pack = CardPack::from_json_lines(CARDS).expect("pack");
    let engine = MagicEngine::new(
        MatchId(*b"long-sba-work-01"),
        [3; 32],
        pack.clone(),
        [(PlayerId(1), Vec::new()), (PlayerId(2), Vec::new())],
    )
    .expect("engine");
    let mut state = engine.state;
    let game = state.root_game;
    let player = PlayerId(1);
    let mut transaction = EventTransaction::new(&mut state, 1_000);
    let mut observed = Vec::new();
    let rules = CharacteristicRules::default();
    let mut context = BoundaryContext {
        opened_draw_step: None,
        creations: created_together::Creations::default(),
        pack: &pack,
        rules: &rules,
        queries: crate::game::query_environment::RulesEnvironment::new(&pack, &rules, None),
        observed_triggers: &mut observed,
        source: RulesSource::Rule(RuleTag(1)),
        deferred_life_losses: None,
        control_changes: None,
        lifelink: Vec::new(),
        tap_payers: Vec::new(),
    };
    let mut events = stage_boundary_events(
        &mut transaction,
        &mut context,
        CauseRef::Command(ClientCommandId(1)),
        None,
        vec![MagicEventKind::LifeChanged {
            game,
            player,
            before: CheckedI64::new(20),
            after: CheckedI64::new(19),
        }],
    )
    .expect("initial event");
    let mut continuation = StateBasedContinuation {
        observed_through: None,
        parent: events[0].sequence,
        completed_iterations: 0,
    };
    context.source = RulesSource::Rule(super::super::state_based::STATE_BASED_RULE);
    let mut yields = 0;
    loop {
        let progress = advance_state_based_slice(
            &mut transaction,
            &mut context,
            &mut events,
            continuation,
            work_budget,
            |transaction| synthetic_life_mutation(transaction.state(), game, player),
        )
        .expect("state-based slice");
        match progress {
            StateBasedProgress::Complete(value) => {
                continuation = value;
                break;
            }
            StateBasedProgress::Yielded(value) => {
                continuation = value;
                yields += 1;
            }
        }
    }
    transaction.commit().expect("transaction");
    (state, events, yields, continuation.completed_iterations)
}

fn synthetic_life_mutation(
    state: &MagicState,
    game: crate::state::GameInstanceId,
    player: PlayerId,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let before = state
        .instances
        .get(game)
        .and_then(|instance| instance.players.get(&player))
        .map(|state| state.life)
        .ok_or(EngineFault::CreatureOwner)?;
    if before.get() <= -51 {
        return Ok(Vec::new());
    }
    let after = before
        .checked_sub(CheckedI64::new(1))
        .map_err(|_| EngineFault::LifeOverflow)?;
    Ok(vec![MagicEventKind::LifeChanged {
        game,
        player,
        before,
        after,
    }])
}
