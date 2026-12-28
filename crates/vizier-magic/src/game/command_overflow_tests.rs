use super::*;
use crate::CardPack;
use crate::game::ExecutionMode;
use crate::state::RuleTag;
use vizier_core::{CheckedI64, MatchId};

fn engine() -> MagicEngine {
    let pack = CardPack::from_json_lines("").expect("empty pack");
    assert!(!pack.watches_land_plays());
    assert!(!pack.has_life_change_triggers());
    let engine = MagicEngine::new(
        MatchId(*b"overflow-test-01"),
        [7; 32],
        pack,
        [(PlayerId(1), Vec::new()), (PlayerId(2), Vec::new())],
    )
    .expect("engine");
    assert!(engine.state.effects().is_empty());
    engine
}

fn set_lands(state: &mut MagicState, lands: i64) {
    let game = state.root_game;
    let before = state.instances.get(game).unwrap().players[&PlayerId(1)]
        .turn_usage
        .clone();
    let mut after = before.clone();
    after.lands_played = CheckedI64::new(lands);
    let event = boundary_event(
        state,
        RulesSource::Rule(RuleTag(1)),
        CauseRef::Command(ClientCommandId(1)),
        None,
        MagicEventKind::TurnUsageChanged {
            game,
            player: PlayerId(1),
            before,
            after,
        },
    );
    let mut transaction = EventTransaction::new(state, 1_000);
    transaction.stage(&event).expect("set up land count");
    transaction.commit().expect("valid state");
}

fn usage_change(state: &MagicState) -> MagicEventKind {
    let game = state.root_game;
    let before = state.instances.get(game).unwrap().players[&PlayerId(1)]
        .turn_usage
        .clone();
    let mut after = before.clone();
    after.spells_cast = CheckedI64::new(1);
    MagicEventKind::TurnUsageChanged {
        game,
        player: PlayerId(1),
        before,
        after,
    }
}

fn stage_case(
    engine: &MagicEngine,
    state: &mut MagicState,
    mode: ExecutionMode,
    kind: MagicEventKind,
    isolated: bool,
) -> Result<(), EngineFault> {
    let queries = engine.query_environment();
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
    let mut transaction = boundary_work::transaction(state, 1_000, mode);
    let result = if isolated {
        let event = boundary_event(
            transaction.state(),
            context.source.clone(),
            CauseRef::Command(ClientCommandId(1)),
            None,
            kind,
        );
        boundary_work::stage_isolated_update(
            &mut transaction,
            &mut context,
            &event,
            &mut std::collections::VecDeque::new(),
            &[],
        )
        .map(|used| assert!(used, "expected isolated update"))
    } else {
        stage_boundary_events(
            &mut transaction,
            &mut context,
            CauseRef::Command(ClientCommandId(1)),
            None,
            vec![kind],
        )
        .map(|_| ())
    };
    if result.is_ok() {
        transaction.commit().expect("commit control");
    }
    result
}

#[test]
fn land_count_overflow_faults_and_rolls_back_without_watchers() {
    let engine = engine();
    for mode in [
        ExecutionMode::Checked,
        ExecutionMode::Production,
        ExecutionMode::Search,
    ] {
        for lands in [0, i64::MAX] {
            let mut state = engine.state.clone();
            set_lands(&mut state, lands);
            let original = state.clone();
            let kind = usage_change(&state);
            let result = stage_case(&engine, &mut state, mode, kind, false);
            if lands == i64::MAX {
                assert!(
                    matches!(result, Err(EngineFault::LandCountOverflow)),
                    "{mode:?}: {result:?}"
                );
                if mode != ExecutionMode::Search {
                    assert_eq!(state, original);
                    assert_eq!(state.canonical_hash(), original.canonical_hash());
                }
            } else {
                result.expect("ordinary usage change");
                assert_eq!(
                    state.instances.get(state.root_game).unwrap().players[&PlayerId(1)]
                        .turn_usage
                        .spells_cast,
                    CheckedI64::new(1)
                );
            }
        }
    }
}

#[test]
fn isolated_land_count_overflow_faults_and_rolls_back() {
    let engine = engine();
    for mode in [ExecutionMode::Production, ExecutionMode::Search] {
        for lands in [0, i64::MAX] {
            let mut state = engine.state.clone();
            set_lands(&mut state, lands);
            let original = state.clone();
            let kind = usage_change(&state);
            let result = stage_case(&engine, &mut state, mode, kind, true);
            if lands == i64::MAX {
                assert!(
                    matches!(result, Err(EngineFault::LandCountOverflow)),
                    "{mode:?}: {result:?}"
                );
                if mode == ExecutionMode::Production {
                    assert_eq!(state, original);
                    assert_eq!(state.canonical_hash(), original.canonical_hash());
                }
            } else {
                result.expect("isolated ordinary usage change");
            }
        }
    }
}

#[test]
fn life_magnitude_overflow_faults_and_rolls_back_without_watchers() {
    let engine = engine();
    for mode in [
        ExecutionMode::Checked,
        ExecutionMode::Production,
        ExecutionMode::Search,
    ] {
        for after in [19, i64::MIN] {
            let mut state = engine.state.clone();
            let original = state.clone();
            let kind = MagicEventKind::LifeChanged {
                game: state.root_game,
                player: PlayerId(1),
                before: CheckedI64::new(20),
                after: CheckedI64::new(after),
            };
            let result = stage_case(&engine, &mut state, mode, kind, false);
            if after == i64::MIN {
                assert!(
                    matches!(result, Err(EngineFault::LifeOverflow)),
                    "{mode:?}: {result:?}"
                );
                if mode != ExecutionMode::Search {
                    assert_eq!(state, original);
                    assert_eq!(state.canonical_hash(), original.canonical_hash());
                }
            } else {
                result.expect("ordinary life loss");
                assert_eq!(
                    state.instances.get(state.root_game).unwrap().players[&PlayerId(1)].life,
                    CheckedI64::new(19)
                );
            }
        }
    }
}
