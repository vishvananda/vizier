//! Recipient-local occurrence identity; not a trigger payload or root importer.
use super::{AnalysisHandle, SemanticDecisionKind, SimulationError, simulation_actions::Context};
use crate::state::{ObjectRole, StackAbilityKind, TriggerId};
use crate::{BoundedDecisionChoices, MagicCommand, MagicEngine};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SemanticTriggerHandle(pub u64);

/// Visible ordering candidates and stack occurrences in their current order.
/// Bindings are local to a recipient branch, not information-set equivalence.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SemanticTriggerOccurrences {
    pub order: Vec<SemanticTriggerHandle>,
    pub stack: Vec<(AnalysisHandle, SemanticTriggerHandle)>,
}

#[derive(Clone, Default)]
pub(super) struct Bindings {
    next: u64,
    handles: BTreeMap<TriggerId, SemanticTriggerHandle>,
    pub(super) visible: SemanticTriggerOccurrences,
}

impl Bindings {
    pub(super) fn refresh(
        &self,
        engine: &MagicEngine,
        context: &Context,
    ) -> Result<Self, SimulationError> {
        let mut order = Vec::new();
        if let Some(request) = &context.view.trigger_order {
            request
                .bounded_orders(0)
                .map_err(super::semantic_choices::error)?;
            let pending = engine
                .pending_trigger_order_decision()
                .ok_or(SimulationError::InvalidObservation)?;
            if request.authority != context.view.viewer
                || pending.authority != request.authority
                || pending.id != request.id
                || pending.expected_revision != request.revision
                || pending.candidates.len() != request.candidates.len()
            {
                return Err(SimulationError::InvalidObservation);
            }
            for candidate in &request.candidates {
                let index = candidate
                    .id
                    .checked_sub(1)
                    .ok_or(SimulationError::InvalidObservation)?;
                order.push(
                    *pending
                        .candidates
                        .get(index as usize)
                        .ok_or(SimulationError::InvalidObservation)?,
                );
            }
        }
        if context.view.stack.len() > super::MAX_SIMULATION_STACK_ENTRIES {
            return Err(SimulationError::WorkBudget);
        }
        let mut stack = Vec::new();
        for entry in &context.view.stack {
            let handle = context.handle(entry.handle)?;
            let object = engine
                .rules_query()
                .object(context.object(handle)?)
                .ok_or(SimulationError::InvalidObservation)?;
            if let ObjectRole::InherentAbility(ability) = &object.role {
                stack.push((handle, ability.trigger));
            } else if let ObjectRole::StackAbility(ability) = &object.role {
                match ability.kind {
                    StackAbilityKind::Triggered { trigger }
                    | StackAbilityKind::ReflexiveTriggered { trigger } => {
                        stack.push((handle, trigger));
                    }
                    StackAbilityKind::Activated => {}
                }
            }
        }
        let ids = order
            .iter()
            .copied()
            .chain(stack.iter().map(|(_, id)| *id))
            .collect::<Vec<_>>();
        if ids.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES {
            return Err(SimulationError::WorkBudget);
        }
        let unique = ids.iter().copied().collect::<BTreeSet<_>>();
        if unique.len() != ids.len() || unique.contains(&TriggerId(0)) {
            return Err(SimulationError::InvalidObservation);
        }
        // Already observed occurrences may remain queued while an earlier
        // trigger asks for targets. Retain those bindings without exposing or
        // allocating identities for any unobserved queue entries.
        let queued = &engine.rules_query().active_flow().pending_triggers;
        if queued.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES {
            return Err(SimulationError::WorkBudget);
        }
        let mut next = self.next;
        let mut handles = self
            .handles
            .iter()
            .filter(|(id, _)| queued.iter().any(|trigger| trigger.id == **id))
            .map(|(id, handle)| (*id, *handle))
            .collect::<BTreeMap<_, _>>();
        for id in ids {
            let handle = if let Some(handle) = self.handles.get(&id) {
                *handle
            } else {
                next = next.checked_add(1).ok_or(SimulationError::WorkBudget)?;
                SemanticTriggerHandle(next)
            };
            handles.insert(id, handle);
            if handles.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES {
                return Err(SimulationError::WorkBudget);
            }
        }
        let visible = SemanticTriggerOccurrences {
            order: order.into_iter().map(|id| handles[&id]).collect(),
            stack: stack
                .into_iter()
                .map(|(object, id)| (object, handles[&id]))
                .collect(),
        };
        Ok(Self {
            next,
            handles,
            visible,
        })
    }

    pub(super) fn answers(
        &self,
        context: &Context,
        limit: usize,
    ) -> Result<BoundedDecisionChoices<SemanticDecisionKind>, SimulationError> {
        let request = context
            .view
            .trigger_order
            .as_ref()
            .ok_or(SimulationError::InvalidAction)?;
        if request.authority != context.view.viewer {
            return Err(SimulationError::InvalidAction);
        }
        let domain = request
            .bounded_orders(limit)
            .map_err(super::semantic_choices::error)?;
        let choices = domain
            .choices
            .into_iter()
            .map(|order| {
                let handles = order
                    .into_iter()
                    .map(|id| {
                        request
                            .candidates
                            .iter()
                            .position(|candidate| candidate.id == id)
                            .and_then(|i| self.visible.order.get(i))
                            .copied()
                            .ok_or(SimulationError::InvalidAction)
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(SemanticDecisionKind::TriggerOrder(handles))
            })
            .collect::<Result<Vec<_>, SimulationError>>()?;
        Ok(BoundedDecisionChoices {
            choices,
            complete: domain.complete,
        })
    }

    pub(super) fn command(
        &self,
        context: &Context,
        order: &[SemanticTriggerHandle],
    ) -> Result<MagicCommand, SimulationError> {
        if order.len() > crate::MAX_ENUMERATED_OBJECT_POSITIONS {
            return Err(SimulationError::WorkBudget);
        }
        let request = context
            .view
            .trigger_order
            .as_ref()
            .ok_or(SimulationError::InvalidAction)?;
        request
            .bounded_orders(0)
            .map_err(super::semantic_choices::error)?;
        if request.authority != context.view.viewer
            || order.len() != self.visible.order.len()
            || order.iter().copied().collect::<BTreeSet<_>>()
                != self.visible.order.iter().copied().collect()
        {
            return Err(SimulationError::InvalidAction);
        }
        let order = order
            .iter()
            .map(|handle| {
                self.visible
                    .order
                    .iter()
                    .position(|candidate| candidate == handle)
                    .and_then(|i| request.candidates.get(i))
                    .map(|candidate| candidate.id)
                    .ok_or(SimulationError::InvalidAction)
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(MagicCommand::ChooseTriggerOrder {
            decision_id: request.id,
            decision_revision: request.revision,
            order,
        })
    }
}
