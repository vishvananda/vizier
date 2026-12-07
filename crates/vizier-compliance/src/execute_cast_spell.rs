use super::{
    ActionStatus, ComplianceError, Driver, MagicCommand, MagicEngine, MagicOutcome,
    ManaPaymentChoice, PlayerId, chosen_x, outcome_status, proto,
};
use vizier_core::CheckedI64;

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
        if let MagicOutcome::SuspendedObjectGroup(choice) = outcome {
            return self.defer_cast_group(choice, cast.hold, next);
        }
        if let MagicOutcome::SuspendedVariables(decision) = outcome {
            let value = chosen_x(cast.choices.as_ref())?;
            let Some(command) = decision.choose_x(CheckedI64::new(value)) else {
                return Ok(ActionStatus::Rejected(
                    "chosen X is not payable for this spell".to_owned(),
                ));
            };
            outcome = self.submit(engine, Self::meta(engine, actor, command_id), command)?;
        }
        if let MagicOutcome::Suspended(decision) = outcome {
            if decision.spell != object {
                return self.defer_trigger_target(decision, next);
            }
            let command = self.target_command(engine, &decision, cast.choices.as_ref())?;
            outcome = self.submit(engine, Self::meta(engine, actor, command_id), command)?;
        }
        if let MagicOutcome::SuspendedPayment(payment) = outcome {
            if self.hands_over(engine, &payment, false) {
                self.pending_payment = Some(payment);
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
                        choice: if payment.teamwork_available.is_available() {
                            ManaPaymentChoice::Teamwork
                        } else if payment.bargain_available.is_available() {
                            ManaPaymentChoice::Bargain
                        } else if payment.buyback_available {
                            ManaPaymentChoice::Buyback
                        } else {
                            ManaPaymentChoice::Kick
                        },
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
                let object = self.object(engine, alias)?;
                if !payment.sacrifices.contains(&object) {
                    return Ok(ActionStatus::Rejected(
                        "chosen object cannot pay the additional cost".to_owned(),
                    ));
                }
                sacrifices.push(object);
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
        if matches!(outcome, MagicOutcome::SuspendedModes(_)) {
            return self.finish_payment_action(engine, outcome, !cast.hold, next);
        }
        if matches!(outcome, MagicOutcome::Committed(_))
            && self.suspend_for_committed_target_choice(engine, next)?
        {
            return Ok(ActionStatus::Suspended);
        }
        if matches!(outcome, MagicOutcome::Committed(_))
            && self.suspend_for_committed_object_choice(engine, next)?
        {
            return Ok(ActionStatus::Suspended);
        }
        match outcome_status(&outcome)? {
            ActionStatus::Committed if !cast.hold => {
                self.settle_stack(engine)?;
                if Self::requires_trigger_order_action(engine, next)? {
                    return Ok(ActionStatus::Suspended);
                }
                if self.pending_variables.is_some() {
                    if !matches!(
                        next,
                        Some(
                            proto::action::Kind::ChooseVariables(_)
                                | proto::action::Kind::Choose(_)
                                | proto::action::Kind::Runner(_)
                        )
                    ) {
                        return Err(ComplianceError::invalid(
                            "cast settlement suspended for variables with no following variable action",
                        ));
                    }
                    return Ok(ActionStatus::Suspended);
                }
                if self.pending_payment.is_some() {
                    return Ok(ActionStatus::Suspended);
                }
                if self.pending_basic_land_type.is_some() || self.pending_text_word.is_some() {
                    if !matches!(next, Some(proto::action::Kind::Choose(_))) {
                        return Err(ComplianceError::invalid(
                            "cast settlement suspended for a word choice with no following choice action",
                        ));
                    }
                    return Ok(ActionStatus::Suspended);
                }
                if self.pending_modes.is_some() {
                    if !matches!(next, Some(proto::action::Kind::Choose(_))) {
                        return Err(ComplianceError::invalid(
                            "cast settlement suspended for a mode choice with no following choice action",
                        ));
                    }
                    return Ok(ActionStatus::Suspended);
                }
                if self.pending_replacement.is_some()
                    || self.pending_damage_order.is_some()
                    || self.pending_object_group.is_some()
                    || self.pending_venture.is_some()
                    || self.pending_proliferate.is_some()
                    || self.pending_component.is_some()
                    || self.pending_discard_placement.is_some()
                {
                    if !matches!(next, Some(proto::action::Kind::Choose(_))) {
                        return Err(ComplianceError::invalid(
                            "cast settlement suspended for a rules choice with no following choice action",
                        ));
                    }
                    return Ok(ActionStatus::Suspended);
                }
                self.settle_open_combat(engine)?;
                Ok(ActionStatus::Committed)
            }
            ActionStatus::Committed => self.defer_pending_trigger_target(engine, next),
            status => Ok(status),
        }
    }
}
