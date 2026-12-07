//! Native continuation with persistent recipient identity. Rules execution stays
//! in `HypotheticalPosition`. This is not a new public-root importer or V8 codec.
use super::simulation_actions::Context;
use super::{
    HypotheticalPosition, SemanticDecisionAnswer, SimulationAction, SimulationActions,
    SimulationError, SimulationHorizonCost, SimulationTransition,
};
use crate::{BoundedDecisionChoices, MagicCommand, MagicView, VisibleTerminal};
use std::{collections::BTreeMap, sync::Arc};
use vizier_core::PlayerId;

#[derive(Clone)]
struct Recipient {
    context: Arc<Context>,
    next_handle: u64,
    triggers: Arc<super::semantic_triggers::Bindings>,
}

/// An independently owned hypothesis with recipient-local, non-reused handles.
/// Forks share immutable projections until a production transition. Equal
/// handles in sibling worlds still require common information-set bindings;
/// this type does not supply a generic information key or a planning certificate.
#[derive(Clone)]
pub struct SemanticPosition {
    position: HypotheticalPosition,
    recipients: BTreeMap<PlayerId, Recipient>,
}

pub enum SemanticTransition {
    Complete {
        position: Box<SemanticPosition>,
        work_used: u32,
        horizon_cost: SimulationHorizonCost,
    },
    WorkLimit {
        work_used: u32,
    },
}

impl HypotheticalPosition {
    /// Enable persistent semantic bindings on this independently owned engine.
    /// The frozen V8 path keeps its existing projection and identity contract.
    ///
    /// # Errors
    /// Rejects recipient facts outside the current typed card projection.
    pub fn into_semantic_position(self) -> Result<SemanticPosition, SimulationError> {
        let recipients = self
            .engine
            .participating_players()
            .into_iter()
            .map(|viewer| {
                let (context, next_handle) =
                    Context::semantic_seed(&self.engine, &self.root_bindings, viewer)?;
                Ok((
                    viewer,
                    Recipient {
                        triggers: Arc::new(
                            super::semantic_triggers::Bindings::default()
                                .refresh(&self.engine, &context)?,
                        ),
                        context: Arc::new(context),
                        next_handle,
                    },
                ))
            })
            .collect::<Result<_, SimulationError>>()?;
        Ok(SemanticPosition {
            position: self,
            recipients,
        })
    }
}

impl SemanticPosition {
    /// Source and target relationships using this recipient's retained bindings.
    /// This is one native graph component, not a complete executable root.
    ///
    /// # Errors
    /// Rejects unavailable reference visibility or excessive closure size.
    pub fn references(
        &self,
        viewer: PlayerId,
    ) -> Result<super::SemanticReferenceGraph, SimulationError> {
        super::semantic_references::export(&self.position.engine, self.context(viewer)?)
    }

    /// Recipient-local visible trigger occurrences, without private allocator IDs.
    /// This is identity only; captures and executable root construction are separate.
    ///
    /// # Errors
    /// Rejects a recipient outside this independently initialized session.
    pub fn trigger_occurrences(
        &self,
        viewer: PlayerId,
    ) -> Result<&super::SemanticTriggerOccurrences, SimulationError> {
        Ok(&self
            .recipients
            .get(&viewer)
            .ok_or(SimulationError::InvalidAction)?
            .triggers
            .visible)
    }

    /// Read separately retained public starting resources of the active game.
    ///
    /// # Errors
    /// Rejects a viewer outside that game.
    pub fn starting_life(
        &self,
        viewer: PlayerId,
    ) -> Result<Vec<(PlayerId, crate::state::GameInt)>, SimulationError> {
        self.position.engine.simulation_starting_life(viewer)
    }

    #[must_use]
    pub fn actor(&self) -> PlayerId {
        self.position.actor()
    }

    #[must_use]
    pub fn terminal(&self) -> Option<VisibleTerminal> {
        self.position.terminal()
    }

    /// The production recipient view. Presentation handles remain distinct from
    /// semantic action handles; neither is an authoritative object identity.
    ///
    /// # Errors
    /// Rejects a viewer outside this session's initialized recipients.
    pub fn observe(&self, viewer: PlayerId) -> Result<&MagicView, SimulationError> {
        Ok(&self.context(viewer)?.view)
    }

    /// Uses the existing selected action domain and its completeness flags.
    ///
    /// # Errors
    /// Rejects unsupported decisions or excessive enumeration limits.
    pub fn legal_actions(&self, limit: usize) -> Result<SimulationActions, SimulationError> {
        super::simulation_actions::context_actions(self.context(self.actor())?, self.actor(), limit)
    }

    /// # Errors
    /// Rejects unsupported pending requests or excessive enumeration limits.
    pub fn pending_answers(
        &self,
        limit: usize,
    ) -> Result<BoundedDecisionChoices<SemanticDecisionAnswer>, SimulationError> {
        let context = self.context(self.actor())?;
        if context.view.trigger_order.is_some() {
            let domain = self.recipients[&self.actor()]
                .triggers
                .answers(context, limit)?;
            return Ok(BoundedDecisionChoices {
                choices: domain
                    .choices
                    .into_iter()
                    .map(|kind| SemanticDecisionAnswer {
                        player: self.actor(),
                        kind,
                    })
                    .collect(),
                complete: domain.complete,
            });
        }
        super::semantic_choices::answers(context, limit)
    }

    /// # Errors
    /// Rejects stale object bindings, wrong authority, illegal actions or faults.
    pub fn fork_after(
        &self,
        action: &SimulationAction,
        work_budget: u32,
    ) -> Result<SemanticTransition, SimulationError> {
        if work_budget == 0 {
            return Ok(SemanticTransition::WorkLimit { work_used: 0 });
        }
        if action.player != self.actor() {
            return Err(SimulationError::InvalidAction);
        }
        let command =
            super::simulation_actions::context_command(self.context(action.player)?, action)?;
        self.advance(action.player, command, work_budget)
    }

    /// # Errors
    /// Rejects stale object bindings, wrong authority, illegal answers or faults.
    pub fn fork_after_answer(
        &self,
        answer: &SemanticDecisionAnswer,
        work_budget: u32,
    ) -> Result<SemanticTransition, SimulationError> {
        if work_budget == 0 {
            return Ok(SemanticTransition::WorkLimit { work_used: 0 });
        }
        if answer.player != self.actor() {
            return Err(SimulationError::InvalidAction);
        }
        let context = self.context(answer.player)?;
        let command = if let super::SemanticDecisionKind::TriggerOrder(order) = &answer.kind {
            self.recipients[&answer.player]
                .triggers
                .command(context, order)?
        } else {
            super::semantic_choices::command(context, answer)?
        };
        self.advance(answer.player, command, work_budget)
    }

    fn context(&self, viewer: PlayerId) -> Result<&Context, SimulationError> {
        self.recipients
            .get(&viewer)
            .map(|recipient| &*recipient.context)
            .ok_or(SimulationError::InvalidAction)
    }

    fn advance(
        &self,
        player: PlayerId,
        command: MagicCommand,
        work_budget: u32,
    ) -> Result<SemanticTransition, SimulationError> {
        match self
            .position
            .fork()
            .advance_command(player, command, work_budget)?
        {
            SimulationTransition::WorkLimit { work_used } => {
                Ok(SemanticTransition::WorkLimit { work_used })
            }
            // An answer comes from a caller, not from this engine's own
            // enumeration, so a refusal is that caller being wrong and stays
            // an error.
            SimulationTransition::Illegal { .. } => Err(SimulationError::InvalidAction),
            SimulationTransition::Complete {
                position,
                work_used,
                horizon_cost,
            } => {
                let mut recipients = self.recipients.clone();
                // Refresh every initialized recipient after every transition,
                // including players who did not make this choice. Reusing only
                // the next actor's view would miss concealment between turns.
                for recipient in recipients.values_mut() {
                    recipient.context = Arc::new(
                        recipient
                            .context
                            .refreshed(&position.engine, &mut recipient.next_handle)?,
                    );
                    recipient.triggers = Arc::new(
                        recipient
                            .triggers
                            .refresh(&position.engine, &recipient.context)?,
                    );
                }
                Ok(SemanticTransition::Complete {
                    position: Box::new(Self {
                        position,
                        recipients,
                    }),
                    work_used,
                    horizon_cost,
                })
            }
        }
    }
}

#[cfg(test)]
#[path = "semantic_position_tests.rs"]
mod tests;
