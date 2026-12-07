use vizier_core::PlayerId;
use vizier_magic::{
    MagicCommand, MagicEngine, MagicOutcome, ManaAbilityActivation, ManaPaymentChoice,
    PendingManaPaymentDecision,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::{ActionStatus, ComplianceError, Driver, outcome_status};

impl Driver {
    pub(super) fn activates_resolution_mana(
        &self,
        engine: &MagicEngine,
        payment: &PendingManaPaymentDecision,
        action: &proto::Action,
    ) -> bool {
        if !matches!(
            payment.subject,
            vizier_magic::PaymentSubject::ResolutionAbility(_)
        ) || action
            .actor
            .as_deref()
            .and_then(|actor| self.players.get(actor))
            != Some(&payment.authority)
        {
            return false;
        }
        let Some(proto::action::Kind::Activate(activation)) = &action.kind else {
            return false;
        };
        let Some(proto::ability_reference::Kind::Printed(printed)) = activation
            .ability
            .as_ref()
            .and_then(|ability| ability.kind.as_ref())
        else {
            return false;
        };
        let Some(ordinal) = printed.ordinal.checked_sub(1) else {
            return false;
        };
        printed.face.is_none()
            && self.object(engine, &activation.source).is_ok_and(|source| {
                payment
                    .sources
                    .iter()
                    .any(|offer| offer.source == source && offer.ability_ordinal == ordinal)
            })
    }

    pub(super) fn activate_mana(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        source: vizier_core::ObjectId,
        ordinal: u32,
        action: &proto::ActivateAction,
        next: Option<&proto::action::Kind>,
    ) -> Result<Option<ActionStatus>, ComplianceError> {
        let has_mana_kind_choice = action
            .choices
            .as_ref()
            .and_then(|choices| choices.choices.first())
            .and_then(|choice| choice.value.as_ref())
            .and_then(|value| value.kind.as_ref())
            .is_some_and(|kind| matches!(kind, proto::value::Kind::ManaKind(_)));
        let mana_kind = has_mana_kind_choice
            .then(|| super::first_mana_kind(action.choices.as_ref()))
            .transpose()?
            .flatten();
        let direct_mana_ability = is_direct_mana_ability(engine, source, ordinal);
        if mana_kind.is_none() && !direct_mana_ability {
            return Ok(None);
        }
        if super::first_target(action.choices.as_ref()).is_some() || action.hold {
            return Err(ComplianceError::invalid(
                "mana ability activation cannot target or remain on the stack",
            ));
        }
        let activation = ManaAbilityActivation {
            source,
            ability_ordinal: ordinal,
            mana_kind,
            sacrifice: None,
            counters_removed: None,
        };
        if let Some(payment) = self.pending_payment.as_ref().filter(|pending| {
            pending.authority == actor
                && matches!(
                    pending.subject,
                    vizier_magic::PaymentSubject::ResolutionAbility(_)
                )
        }) {
            let command_id = engine.pending_command_id().ok_or_else(|| {
                ComplianceError::fault("resolving payment lost its pending command")
            })?;
            let outcome = self.submit(
                engine,
                Self::decision_meta(engine, actor, payment.player, command_id),
                MagicCommand::ChooseManaAbility {
                    decision_id: payment.id,
                    decision_revision: payment.expected_revision,
                    activation,
                },
            )?;
            self.pending_payment = engine.pending_payment();
            let status = self.primitive_outcome(outcome)?;
            return Ok(Some(
                if matches!(status, ActionStatus::Committed) && self.pending_payment.is_some() {
                    ActionStatus::Suspended
                } else {
                    status
                },
            ));
        }
        let payment_sacrifices = action
            .choices
            .as_ref()
            .and_then(|choices| choices.payment.as_ref())
            .map_or(&[][..], |payment| payment.sacrifices.as_slice());
        let status = if payment_sacrifices.is_empty() || direct_mana_ability {
            self.one(
                engine,
                actor,
                MagicCommand::ActivateManaAbility { activation },
            )?
        } else {
            let sacrifices = payment_sacrifices
                .iter()
                .map(|alias| self.object(engine, alias))
                .collect::<Result<Vec<_>, _>>()?;
            self.activate_mana_ability_with_payment(engine, actor, &sacrifices, activation)?
        };
        if matches!(status, ActionStatus::Committed) && self.capture_pending_rule_choice(engine) {
            if !matches!(next, Some(proto::action::Kind::Choose(_))) {
                return Err(ComplianceError::invalid(
                    "mana ability suspended for a rule choice with no following choice action",
                ));
            }
            return Ok(Some(ActionStatus::Suspended));
        }
        Ok(Some(status))
    }

    fn activate_mana_ability_with_payment(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        sacrifices: &[vizier_core::ObjectId],
        selected: ManaAbilityActivation,
    ) -> Result<ActionStatus, ComplianceError> {
        let outcome = self.submit_new(
            engine,
            actor,
            MagicCommand::ActivateManaAbility {
                activation: selected,
            },
        )?;
        let MagicOutcome::SuspendedPayment(payment) = outcome else {
            return self.primitive_outcome(outcome);
        };
        let outcome = self.payment_choice(
            engine,
            actor,
            &payment,
            ManaPaymentChoice::AutoPay {
                sacrifices: sacrifices.to_vec(),
            },
        )?;
        self.primitive_outcome(outcome)
    }

    fn payment_choice(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        payment: &PendingManaPaymentDecision,
        choice: ManaPaymentChoice,
    ) -> Result<MagicOutcome, ComplianceError> {
        let command_id = engine
            .pending_command_id()
            .ok_or_else(|| ComplianceError::fault("mana activation lost its pending payment"))?;
        self.submit(
            engine,
            Self::decision_meta(engine, actor, payment.player, command_id),
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice,
            },
        )
    }

    pub(super) fn await_mana_ability(
        &mut self,
        pending: vizier_magic::PendingManaAbilityDecision,
        next: Option<&proto::action::Kind>,
    ) -> Result<ActionStatus, ComplianceError> {
        if !matches!(next, Some(proto::action::Kind::Choose(_))) {
            return Err(ComplianceError::invalid(
                "mana ability decision has no following choice action",
            ));
        }
        self.pending_mana_ability = Some(pending);
        Ok(ActionStatus::Suspended)
    }

    pub(super) fn choose_mana_ability(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        action: &proto::GeneralChoiceAction,
        next: Option<&proto::action::Kind>,
    ) -> Result<ActionStatus, ComplianceError> {
        let pending = self.pending_mana_ability.take().ok_or_else(|| {
            ComplianceError::invalid("mana ability choice has no pending decision")
        })?;
        if pending.authority != actor {
            self.pending_mana_ability = Some(pending);
            return Ok(ActionStatus::Rejected(
                "choice actor is not the decision authority".to_owned(),
            ));
        }
        let Some(ability_ordinal) = action.occurrence.checked_sub(1) else {
            self.pending_mana_ability = Some(pending);
            return Err(ComplianceError::invalid(
                "mana ability choice requires a positive printed ability ordinal",
            ));
        };
        let source = self.object(engine, &action.source)?;
        let mana_kind = chosen_mana_kind(action)?;
        let requested = ManaAbilityActivation {
            source,
            ability_ordinal,
            mana_kind,
            sacrifice: None,
            counters_removed: None,
        };
        if !pending.sources.contains(&requested) {
            self.pending_mana_ability = Some(pending);
            return Ok(ActionStatus::Rejected(
                "chosen mana ability is not available".to_owned(),
            ));
        }
        let command_id = engine.pending_command_id().ok_or_else(|| {
            ComplianceError::fault("mana ability choice lost its suspended command")
        })?;
        let outcome = self.submit(
            engine,
            Self::decision_meta(engine, actor, pending.player, command_id),
            MagicCommand::ChooseManaAbility {
                decision_id: pending.id,
                decision_revision: pending.expected_revision,
                activation: requested,
            },
        )?;
        if let MagicOutcome::SuspendedManaAbility(pending) = outcome {
            return self.await_mana_ability(pending, next);
        }
        outcome_status(&outcome)
    }
}

fn chosen_mana_kind(
    action: &proto::GeneralChoiceAction,
) -> Result<Option<vizier_magic::state::ManaKind>, ComplianceError> {
    let value = action.value.as_ref().and_then(|value| value.kind.as_ref());
    match value {
        Some(proto::value::Kind::RuleKey(value)) if value == "activate" => Ok(None),
        Some(proto::value::Kind::RuleKey(value)) if value == "white" => {
            Ok(Some(vizier_magic::state::ManaKind::White))
        }
        Some(proto::value::Kind::RuleKey(value)) if value == "blue" => {
            Ok(Some(vizier_magic::state::ManaKind::Blue))
        }
        Some(proto::value::Kind::RuleKey(value)) if value == "black" => {
            Ok(Some(vizier_magic::state::ManaKind::Black))
        }
        Some(proto::value::Kind::RuleKey(value)) if value == "red" => {
            Ok(Some(vizier_magic::state::ManaKind::Red))
        }
        Some(proto::value::Kind::RuleKey(value)) if value == "green" => {
            Ok(Some(vizier_magic::state::ManaKind::Green))
        }
        Some(proto::value::Kind::RuleKey(value)) if value == "colorless" => {
            Ok(Some(vizier_magic::state::ManaKind::Colorless))
        }
        _ => Err(ComplianceError::invalid(
            "mana ability choice requires activate or a producible mana kind",
        )),
    }
}
fn is_direct_mana_ability(
    engine: &vizier_magic::MagicEngine,
    source: vizier_core::ObjectId,
    ordinal: u32,
) -> bool {
    engine
        .effective_mana_ability_definition(source, ordinal)
        .is_some_and(|ability| {
            !vizier_magic::mana_ability_needs_activation(ability)
                && ability
                    .activation
                    .as_ref()
                    .is_some_and(|activation| activation.is_mana_ability)
        })
}
