use super::payment_sacrifices::offered_in_order;
use super::{
    ActionStatus, ComplianceError, Driver, MagicCommand, MagicEngine, MagicOutcome,
    ManaPaymentChoice, OpenDecision, PlayerId, announced_variables, chosen_x, outcome_status,
    primitive_outcome, proto, require_answer, waiting,
};
use vizier_core::CheckedI64;

#[cfg(test)]
#[path = "execute_cast_target_tests.rs"]
mod cast_target_tests;

impl Driver {
    pub(super) fn cast(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        cast: &proto::CastAction,
        next: Option<&proto::action::Kind>,
    ) -> Result<ActionStatus, ComplianceError> {
        let alias = cast
            .source
            .as_ref()
            .and_then(|source| source.kind.as_ref())
            .and_then(|kind| match kind {
                proto::object_source_ref::Kind::Object(alias) => Some(alias),
                proto::object_source_ref::Kind::Definition(_) => None,
            })
            .ok_or_else(|| ComplianceError::invalid("cast source is not an object"))?;
        let Some((object, back)) = self.prepared_cast_source(engine, alias)? else {
            return Ok(ActionStatus::Rejected(
                "permanent has no prepared spell copy".to_owned(),
            ));
        };
        // The chosen modes determine whether a target decision exists.
        // Keep the position before an explicit target announcement. A free
        // cast can commit immediately, before the driver sees any payment.
        // A declaration of no target needs none: an announcement with no
        // possible target asks nothing (601.2c).
        let targeted = cast.choices.as_ref().is_some_and(|choices| {
            choices
                .target_groups
                .iter()
                .any(|group| !group.targets.is_empty())
        });
        let before_targets = targeted.then(|| engine.clone());
        let command_id = self.take_command_id();
        let mut outcome = self.submit(
            engine,
            Self::meta(engine, actor, command_id),
            if back {
                MagicCommand::PlayBackFace { object }
            } else {
                MagicCommand::CastSpell { object }
            },
        )?;
        let (next_outcome, teamwork_announced) =
            self.announce_teamwork(engine, actor, command_id, cast.choices.as_ref(), outcome)?;
        outcome = self.announce_gift(
            engine,
            actor,
            command_id,
            cast.choices.as_ref(),
            next_outcome,
        )?;
        outcome =
            match self.cast_modes(engine, actor, command_id, cast.choices.as_ref(), outcome)? {
                std::ops::ControlFlow::Continue(outcome) => outcome,
                std::ops::ControlFlow::Break(status) => return Ok(status),
            };
        if matches!(outcome, MagicOutcome::SuspendedObjectGroup(_)) {
            self.settle_after_payment = !cast.hold;
            require_answer(engine, next)?;
            return Ok(ActionStatus::Suspended);
        }
        let asked_for_variables = matches!(outcome, MagicOutcome::SuspendedVariables(_));
        if let MagicOutcome::SuspendedVariables(decision) = outcome {
            let command = if decision.variables.len() > 1 {
                announced_variables(&decision, cast.choices.as_ref())?
            } else {
                decision.choose_x(CheckedI64::new(chosen_x(cast.choices.as_ref())?))
            };
            let Some(command) = command else {
                return Ok(ActionStatus::Rejected(
                    "chosen X is not payable for this spell".to_owned(),
                ));
            };
            outcome = self.submit(engine, Self::meta(engine, actor, command_id), command)?;
        }
        if let MagicOutcome::Suspended(decision) = &outcome {
            if decision.spell != object {
                require_answer(engine, next)?;
                return Ok(ActionStatus::Suspended);
            }
            // An alternative cost can fix X at zero and commit on the target
            // answer alone. Cancel before that answer consumes the offer.
            if !asked_for_variables
                && nonzero_x(cast.choices.as_ref())
                && self
                    .player_views
                    .offered_cast_x(engine, decision.player, decision.authority)?
                    == Some(0)
            {
                return self.reject_unused_x(engine, actor, command_id, decision.cancel());
            }
            let command = self.target_command(engine, decision, cast.choices.as_ref())?;
            outcome = self.submit(engine, Self::meta(engine, actor, command_id), command)?;
        } else if let Some(before) = before_targets
            && matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedPayment(_)
            )
        {
            // This selected form never offered the declared targets (601.2c).
            // Restore the complete fixture, including the command history.
            *engine = before;
            return Ok(ActionStatus::Rejected(
                "spell did not offer the declared target choice".to_owned(),
            ));
        }
        if let MagicOutcome::SuspendedPayment(payment) = outcome {
            if nonzero_x(cast.choices.as_ref())
                && self
                    .player_views
                    .offered_cast_x(engine, payment.player, payment.authority)?
                    == Some(0)
            {
                let cancel = MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.expected_revision,
                    choice: ManaPaymentChoice::Cancel,
                };
                return self.reject_unused_x(engine, actor, command_id, cancel);
            }
            if self.hands_over(engine, &payment, false) {
                self.keep_named_sacrifices(engine, &payment, cast.choices.as_ref())?;
                self.settle_after_payment = !cast.hold;
                return Ok(ActionStatus::Suspended);
            }
            let mut payment = payment;
            let elections = super::execute_cast_kicker::elections(cast.choices.as_ref(), &payment)?;
            for _ in 0..if teamwork_announced { 0 } else { elections } {
                outcome = self.submit(
                    engine,
                    Self::meta(engine, actor, command_id),
                    MagicCommand::ChoosePayment {
                        decision_id: payment.id,
                        decision_revision: payment.expected_revision,
                        choice: super::execute_cast_kicker::election(&payment),
                    },
                )?;
                // "Kicker {X}" announces X with the election (rule 601.2b).
                // The cast names it, or the next action does.
                if let MagicOutcome::SuspendedVariables(decision) = &outcome {
                    if cast
                        .choices
                        .as_ref()
                        .is_none_or(|choices| choices.variables.is_empty())
                    {
                        require_answer(engine, next)?;
                        return Ok(ActionStatus::Suspended);
                    }
                    let value = chosen_x(cast.choices.as_ref())?;
                    let Some(command) = decision.choose_x(CheckedI64::new(value)) else {
                        return Ok(ActionStatus::Rejected(
                            "chosen X is not payable for this spell".to_owned(),
                        ));
                    };
                    outcome =
                        self.submit(engine, Self::meta(engine, actor, command_id), command)?;
                }
                let MagicOutcome::SuspendedPayment(next) = outcome else {
                    return outcome_status(&outcome);
                };
                payment = next;
            }
            if payment.second_kicker_available
                && super::execute_cast_kicker::second(cast.choices.as_ref())
            {
                outcome = self.submit(
                    engine,
                    Self::meta(engine, actor, command_id),
                    MagicCommand::ChoosePayment {
                        decision_id: payment.id,
                        decision_revision: payment.expected_revision,
                        choice: ManaPaymentChoice::KickSecond,
                    },
                )?;
                let MagicOutcome::SuspendedPayment(next) = outcome else {
                    return outcome_status(&outcome);
                };
                payment = next;
            }
            let mut sacrifices = Vec::new();
            outcome =
                self.elect_replicate(engine, actor, command_id, cast.choices.as_ref(), payment)?;
            let MagicOutcome::SuspendedPayment(next) = outcome else {
                return outcome_status(&outcome);
            };
            payment = next;
            for alias in cast
                .choices
                .as_ref()
                .and_then(|choices| choices.payment.as_ref())
                .map_or(&[][..], |payment| payment.sacrifices.as_slice())
            {
                sacrifices.push(self.object(engine, alias)?);
            }
            if !offered_in_order(engine, &payment, &sacrifices) {
                return Ok(ActionStatus::Rejected(
                    "chosen object cannot pay the additional cost".to_owned(),
                ));
            }
            outcome = self.submit(
                engine,
                Self::meta(engine, actor, command_id),
                MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.expected_revision,
                    choice: ManaPaymentChoice::AutoPay { sacrifices },
                },
            )?;
        }
        if let MagicOutcome::SuspendedModes(decision) = &outcome {
            if decision.player != actor {
                // The payment that follows the answer settles this spell.
                self.settle_after_payment = !cast.hold;
            }
            return self.finish_payment_action(engine, &outcome, !cast.hold, next);
        }
        if matches!(outcome, MagicOutcome::Committed(_))
            && matches!(
                engine.open_decision(),
                Some(OpenDecision::Targets(_) | OpenDecision::ObjectChoice(_))
            )
        {
            return waiting(engine, &outcome, next);
        }
        match primitive_outcome(&outcome)? {
            ActionStatus::Committed if !cast.hold => self.settle_cast(engine, next),
            ActionStatus::Committed => waiting(engine, &outcome, next),
            status @ ActionStatus::Suspended => {
                require_answer(engine, next)?;
                Ok(status)
            }
            status @ (ActionStatus::Cancelled | ActionStatus::Rejected(_)) => Ok(status),
        }
    }

    fn reject_unused_x(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        command_id: vizier_core::ClientCommandId,
        cancel: MagicCommand,
    ) -> Result<ActionStatus, ComplianceError> {
        let outcome = self.submit(engine, Self::meta(engine, actor, command_id), cancel)?;
        if !matches!(outcome, MagicOutcome::DecisionAborted) || engine.open_decision().is_some() {
            return Err(ComplianceError::fault("could not cancel invalid cast"));
        }
        Ok(ActionStatus::Rejected(
            "X was not announced by this cast".to_owned(),
        ))
    }

    /// Resolve the spell. A choice of the resolution itself leaves the cast
    /// committed; every other open choice suspends it.
    fn settle_cast(
        &mut self,
        engine: &mut MagicEngine,
        next: Option<&proto::action::Kind>,
    ) -> Result<ActionStatus, ComplianceError> {
        self.settle_stack(engine)?;
        match engine.open_decision() {
            None
            | Some(
                OpenDecision::Targets(_)
                | OpenDecision::ObjectChoice(_)
                | OpenDecision::Value(_)
                | OpenDecision::TapState(_)
                | OpenDecision::ManaAbility(_),
            ) => {
                self.settle_open_combat(engine)?;
                Ok(ActionStatus::Committed)
            }
            Some(OpenDecision::TriggerOrder(_)) => {
                Self::requires_trigger_order_action(engine, next)?;
                Ok(ActionStatus::Suspended)
            }
            Some(
                OpenDecision::Modes(_)
                | OpenDecision::Variables(_)
                | OpenDecision::ObjectGroup(_)
                | OpenDecision::Payment(_)
                | OpenDecision::BasicLandType(_)
                | OpenDecision::TextWord(_)
                | OpenDecision::DamageOrder(_)
                | OpenDecision::Replacement(_)
                | OpenDecision::Proliferate(_)
                | OpenDecision::Venture(_)
                | OpenDecision::Component(_)
                | OpenDecision::DiscardPlacement(_),
            ) => {
                require_answer(engine, next)?;
                Ok(ActionStatus::Suspended)
            }
        }
    }
}

fn nonzero_x(choices: Option<&proto::ChoiceSet>) -> bool {
    choices.is_some_and(|choices| {
        choices
            .variables
            .iter()
            .any(|choice| choice.variable.eq_ignore_ascii_case("x") && choice.value != 0)
    })
}
