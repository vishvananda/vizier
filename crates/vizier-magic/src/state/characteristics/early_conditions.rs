//! The conditions of the changes of layers 1 to 5 (rules 613.1 and 613.8).
//!
//! Such a condition can read what another change of those layers writes, and
//! its answer decides whether its own change applies. The engine answers all
//! of them together, once for a state. Each is evaluated with the changes of
//! its own ability absent and with each change whose condition holds so far,
//! in time stamp order, until a pass changes no answer. A change then waits
//! for the change that its condition depends on (rule 613.8a), and two that
//! depend on each other are decided in time stamp order (rule 613.8b).
//!
//! While the answers are open, nothing that is derived is remembered.
//!
//! Work: for k such contributions, a pass evaluates each once. The second
//! pass ends the search when no answer depends on another, and at most k + 1
//! passes run.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::Arc;

use vizier_content_magic::{
    AbilityKind, AbilityZone, DefinitionCatalog, PermanentSetCondition, PermanentSetQuantifier,
    StaticOperation,
};
use vizier_core::ObjectId;

use super::{
    CharacteristicError, CharacteristicQuery, CharacteristicRules, MatchingStaticContribution,
    condition_text, derive_before_power_toughness_without_static, memo, static_matching,
};
use crate::state::{GameInstanceId, MagicState, Timestamp};

/// A source, the ordinal of its ability and that of the contribution.
type Key = (ObjectId, u32, usize);
type Answers = BTreeMap<Key, bool>;

/// The states whose answers are kept.
const REMEMBERED: usize = 8;

thread_local! {
    /// The answers so far, while a search runs on this thread.
    static OPEN: RefCell<Option<Answers>> = const { RefCell::new(None) };
    static SETTLED: RefCell<Vec<(u64, GameInstanceId, Arc<Answers>)>> =
        const { RefCell::new(Vec::new()) };
}

/// Whether a search runs, so that a derivation on this thread reads answers
/// that can still change.
pub(super) fn searching() -> bool {
    OPEN.with_borrow(Option::is_some)
}

struct Candidate {
    key: Key,
    timestamp: Timestamp,
    condition: PermanentSetCondition,
}

/// Whether layers 1 to 5 make this change.
fn is_early(operation: &StaticOperation) -> bool {
    super::static_contribution::is_type_operation(operation)
        || matches!(
            operation,
            StaticOperation::SetColorSet(_)
                | StaticOperation::AddColorSet(_)
                | StaticOperation::SetToSourceChosenColor
                | StaticOperation::AddSourceChosenColor
        )
}

/// Whether the condition can read what layers 3 to 5 set.
fn reads_layers(catalog: &DefinitionCatalog, condition: &PermanentSetCondition) -> bool {
    !matches!(
        condition.quantifier,
        PermanentSetQuantifier::Program(program)
            if catalog
                .program(program)
                .is_some_and(vizier_content_magic::reads_before_type_layer)
    )
}

/// The answer for the condition of `contribution`, when the search owns it.
pub(super) fn answer(
    query: &CharacteristicQuery<'_>,
    contribution: &MatchingStaticContribution<'_>,
    condition: &PermanentSetCondition,
) -> Result<Option<bool>, CharacteristicError> {
    if !is_early(&contribution.operation) || !reads_layers(query.catalog, condition) {
        return Ok(None);
    }
    let key = (
        contribution.source,
        contribution.source_position.0,
        contribution.source_position.1,
    );
    if let Some(value) = OPEN.with_borrow(|open| {
        open.as_ref()
            .map(|answers| answers.get(&key).copied().unwrap_or(false))
    }) {
        return Ok(Some(value));
    }
    memo::note_board_read();
    let game = query
        .state
        .objects()
        .get(contribution.source)
        .ok_or(CharacteristicError::UnknownObject)?
        .game;
    let answers = answers(query.state, query.catalog, query.rules, game)?;
    Ok(answers.get(&key).copied())
}

fn answers(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    game: GameInstanceId,
) -> Result<Arc<Answers>, CharacteristicError> {
    let epoch = state.memo_epoch.derived();
    let remember = !memo::verifying();
    if remember
        && let Some(found) = SETTLED.with_borrow(|settled| {
            settled
                .iter()
                .find(|(of, within, _)| *of == epoch && *within == game)
                .map(|(_, _, answers)| Arc::clone(answers))
        })
    {
        return Ok(found);
    }
    let found = Arc::new(search(state, catalog, rules, game)?);
    if remember {
        SETTLED.with_borrow_mut(|settled| {
            if settled.len() == REMEMBERED {
                settled.remove(0);
            }
            settled.push((epoch, game, Arc::clone(&found)));
        });
    }
    Ok(found)
}

/// Ends the search however it returns.
struct Search;

impl Drop for Search {
    fn drop(&mut self) {
        OPEN.with_borrow_mut(|open| *open = None);
    }
}

fn search(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    game: GameInstanceId,
) -> Result<Answers, CharacteristicError> {
    let candidates = candidates(state, catalog, rules, game)?;
    let mut answers = candidates
        .iter()
        .map(|candidate| (candidate.key, false))
        .collect::<Answers>();
    let _search = Search;
    for _ in 0..=candidates.len() {
        let mut changed = false;
        for candidate in &candidates {
            let (source, ability, _) = candidate.key;
            let mut open = answers.clone();
            for (_, value) in open.range_mut((source, ability, 0)..=(source, ability, usize::MAX)) {
                *value = false;
            }
            OPEN.with_borrow_mut(|held| *held = Some(open));
            let value = CharacteristicQuery::reference(state, catalog, rules)
                .condition_holds(source, &candidate.condition)?;
            changed |= answers.insert(candidate.key, value) != Some(value);
        }
        if !changed {
            break;
        }
    }
    Ok(answers)
}

/// The contributions of the early layers of one game that have a condition,
/// in time stamp order.
fn candidates(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    game: GameInstanceId,
) -> Result<Vec<Candidate>, CharacteristicError> {
    let mut candidates = Vec::new();
    for source in state.static_contribution_sources_in_game(catalog, rules, game)? {
        let Some(object) = state.objects().get(source) else {
            continue;
        };
        let Some((zone, timestamp)) = static_matching::source_scope(state, object) else {
            continue;
        };
        if object.game != game {
            continue;
        }
        let current = derive_before_power_toughness_without_static(state, catalog, rules, source)?;
        for id in &current.abilities {
            let ability = catalog
                .ability(*id)
                .ok_or(CharacteristicError::UnknownAbility)?;
            if ability.kind != AbilityKind::Static
                || !ability
                    .active_zones
                    .zones
                    .iter()
                    .any(|active| *active == zone || *active == AbilityZone::Any)
            {
                continue;
            }
            for (ordinal, contribution) in ability.static_contributions.iter().enumerate() {
                let Some(condition) = &contribution.condition else {
                    continue;
                };
                let early = catalog
                    .static_operations(contribution.program)
                    .map_err(|_| CharacteristicError::UnknownEffectOperation)?
                    .iter()
                    .any(is_early);
                if !early {
                    continue;
                }
                let condition = condition_text::substitute_permanent_condition(
                    catalog,
                    condition,
                    &current.text_substitutions,
                )?
                .into_owned();
                if reads_layers(catalog, &condition) {
                    candidates.push(Candidate {
                        key: (source, ability.ordinal, ordinal),
                        timestamp,
                        condition,
                    });
                }
            }
        }
    }
    candidates.sort_by_key(|candidate| (candidate.timestamp, candidate.key));
    Ok(candidates)
}
