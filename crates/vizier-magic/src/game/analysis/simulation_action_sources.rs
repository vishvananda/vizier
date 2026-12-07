//! Permitted source identities for exact hypothetical actions.
//!
//! These are facts, not a grouping or value-equivalence claim. Policies remain
//! responsible for reporting any action omission and retaining exact handles.

use std::collections::{BTreeMap, BTreeSet};

use vizier_content_magic::CardDefId;
use vizier_core::PlayerId;

use super::simulation_actions::{Context, context_actions};
use super::{
    HypotheticalPosition, MAX_SIMULATION_ACTIONS, SimulationAction, SimulationActionKind,
    SimulationError, SimulationTarget,
};

/// A currently offered cast and its recipient-visible printed definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimulationCastSource {
    pub action: SimulationAction,
    pub definition: CardDefId,
}

/// An exact target choice and its directly targeted player or visible
/// battlefield/stack controller. This does not classify the choice's effect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimulationTargetPlayer {
    pub action: SimulationAction,
    pub player: PlayerId,
}

impl HypotheticalPosition {
    /// Returns visible source definitions for casts in the supplied action
    /// prefix, retaining its order and each exact action/analysis handle. Valid
    /// non-cast actions are checked but produce no source facts.
    ///
    /// One current actor projection owns both offered-action validation and
    /// visible identities. No hidden definition or physical lineage is read.
    /// This does not omit actions, group copies, or assert interchangeability.
    ///
    /// # Errors
    /// Rejects more than `MAX_SIMULATION_ACTIONS`, duplicates, and any action
    /// absent from the current bounded offers (including stale/foreign handles).
    /// Rejects a cast whose source has no permitted visible card identity.
    pub fn cast_source_facts(
        &self,
        candidates: &[SimulationAction],
    ) -> Result<Vec<SimulationCastSource>, SimulationError> {
        let context = validated_context(self, candidates)?;
        let visible = context
            .view
            .zones
            .iter()
            .flat_map(|zone| &zone.cards)
            .map(|card| Ok((context.handle(card.handle)?, card.definition)))
            .collect::<Result<BTreeMap<_, _>, SimulationError>>()?;
        candidates
            .iter()
            .filter_map(|action| match action.kind {
                SimulationActionKind::Cast(source) => Some((action, source)),
                _ => None,
            })
            .map(|(action, source)| {
                Ok(SimulationCastSource {
                    action: action.clone(),
                    definition: *visible.get(&source).ok_or(SimulationError::InvalidAction)?,
                })
            })
            .collect()
    }

    /// Returns direct player targets or the current visible controller of a
    /// battlefield/stack target, preserving input order and exact actions.
    /// Valid non-target actions are checked but produce no facts. Ownership,
    /// hidden card identities and the consequences of an effect are not inferred.
    ///
    /// # Errors
    /// Rejects more than `MAX_SIMULATION_ACTIONS`, duplicates, or any action
    /// absent from current bounded offers. A valid card target outside the
    /// permitted battlefield/stack projection returns `UnsupportedProfile`.
    pub fn target_player_facts(
        &self,
        candidates: &[SimulationAction],
    ) -> Result<Vec<SimulationTargetPlayer>, SimulationError> {
        let context = validated_context(self, candidates)?;
        let controllers = context
            .view
            .battlefield
            .iter()
            .map(|card| (card.handle, card.controller))
            .chain(
                context
                    .view
                    .stack
                    .iter()
                    .map(|card| (card.handle, card.controller)),
            )
            .map(|(handle, player)| Ok((context.handle(handle)?, player)))
            .collect::<Result<BTreeMap<_, _>, SimulationError>>()?;
        candidates
            .iter()
            .filter_map(|action| match &action.kind {
                SimulationActionKind::ChooseTarget(target) => Some((action, target)),
                _ => None,
            })
            .map(|(action, target)| {
                Ok(SimulationTargetPlayer {
                    action: action.clone(),
                    player: match target {
                        SimulationTarget::Player(player) => *player,
                        SimulationTarget::Card(handle) => *controllers
                            .get(handle)
                            .ok_or(SimulationError::UnsupportedProfile)?,
                    },
                })
            })
            .collect()
    }
}

fn validated_context(
    position: &HypotheticalPosition,
    candidates: &[SimulationAction],
) -> Result<std::sync::Arc<Context>, SimulationError> {
    if candidates.len() > MAX_SIMULATION_ACTIONS {
        return Err(SimulationError::InvalidAction);
    }
    let player = position.actor();
    let context = Context::new(position, player)?;
    let offered = context_actions(&context, player, MAX_SIMULATION_ACTIONS)?
        .actions
        .into_iter()
        .collect::<BTreeSet<_>>();
    let mut seen = BTreeSet::new();
    for action in candidates {
        if !seen.insert(action) || !offered.contains(action) {
            return Err(SimulationError::InvalidAction);
        }
    }
    Ok(context)
}
