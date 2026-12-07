//! Bind enumerated assignments to the engine-provided decision fence. These
//! commands are local to this view, not portable identities across hypotheses.
use super::{
    BoundedDecisionChoices, DecisionEnumerationError, MAX_ENUMERATED_DECISION_CHOICES,
    MagicCommand, MagicView,
};

impl MagicView {
    /// Enumerates supported pending numeric/modal/trigger-order choices plus authorized
    /// cancellation. Other kinds fail explicitly; no default pass is fabricated.
    /// The result covers only this pending-choice domain, not all game actions.
    ///
    /// # Errors
    /// Rejects other decision kinds, conflicting requests, wrong authority and
    /// exceeded bounds. The caller must still submit through the real engine.
    pub fn bounded_choice_commands(
        &self,
        limit: usize,
    ) -> Result<BoundedDecisionChoices<MagicCommand>, DecisionEnumerationError> {
        if limit > MAX_ENUMERATED_DECISION_CHOICES {
            return Err(DecisionEnumerationError::Limit);
        }
        if self.decision.is_some()
            || self.object_choice.is_some()
            || self.tap_state.is_some()
            || self.basic_land_type.is_some()
            || self.text_word.is_some()
            || self.mana_ability.is_some()
            || self.damage_order.is_some()
            || self.replacement.is_some()
            || self.object_group.is_some()
            || self.component.is_some()
            || self.discard_placement.is_some()
            || self.payment.is_some()
        {
            return Err(DecisionEnumerationError::UnsupportedDecision);
        }
        if let Some(request) = &self.trigger_order {
            if self.variable.is_some() || self.mode.is_some() || request.authority != self.viewer {
                return Err(DecisionEnumerationError::InvalidRequest);
            }
            let domain = request.bounded_orders(limit)?;
            return Ok(BoundedDecisionChoices {
                choices: domain
                    .choices
                    .into_iter()
                    .map(|order| MagicCommand::ChooseTriggerOrder {
                        decision_id: request.id,
                        decision_revision: request.revision,
                        order,
                    })
                    .collect(),
                complete: domain.complete,
            });
        }
        let (cancelable, cancel, assignments) = match (&self.variable, &self.mode) {
            (Some(request), None) => {
                if request.authority != self.viewer {
                    return Err(DecisionEnumerationError::InvalidRequest);
                }
                let domain = request
                    .bounded_assignments(limit.saturating_sub(usize::from(request.cancelable)))?;
                let commands = domain
                    .choices
                    .into_iter()
                    .map(|variables| MagicCommand::ChooseVariables {
                        decision_id: request.id,
                        decision_revision: request.revision,
                        variables,
                    })
                    .collect();
                (
                    request.cancelable,
                    MagicCommand::DecisionCancellation {
                        decision_id: request.id,
                        decision_revision: request.revision,
                    },
                    BoundedDecisionChoices {
                        choices: commands,
                        complete: domain.complete,
                    },
                )
            }
            (None, Some(request)) => {
                if request.authority != self.viewer {
                    return Err(DecisionEnumerationError::InvalidRequest);
                }
                let domain = request
                    .bounded_selections(limit.saturating_sub(usize::from(request.cancelable)))?;
                let commands = domain
                    .choices
                    .into_iter()
                    .map(|modes| MagicCommand::ChooseModes {
                        decision_id: request.id,
                        decision_revision: request.revision,
                        modes,
                    })
                    .collect();
                (
                    request.cancelable,
                    MagicCommand::DecisionCancellation {
                        decision_id: request.id,
                        decision_revision: request.revision,
                    },
                    BoundedDecisionChoices {
                        choices: commands,
                        complete: domain.complete,
                    },
                )
            }
            (None, None) => return Err(DecisionEnumerationError::UnsupportedDecision),
            (Some(_), Some(_)) => return Err(DecisionEnumerationError::InvalidRequest),
        };
        let mut choices = Vec::new();
        if cancelable && limit > 0 {
            choices.push(cancel);
        }
        choices.extend(assignments.choices);
        Ok(BoundedDecisionChoices {
            choices,
            complete: assignments.complete && (!cancelable || limit > 0),
        })
    }
}
