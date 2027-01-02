use vizier_core::PlayerId;
use vizier_magic::state::ObjectRole;
use vizier_magic::{
    MagicCommand, MagicEngine, MagicOutcome, ManaAbilityActivation, ManaPaymentChoice,
    PendingManaPaymentDecision,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::{
    ActionStatus, ComplianceError, Driver, acts_for, answered, primitive_outcome, require_answer,
    taken_over,
};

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
            .then(|| super::named_mana_pick(action.choices.as_ref()))
            .transpose()?
            .flatten();
        let direct_mana_ability = is_direct_mana_ability(engine, source, ordinal)
            && !is_hidden_behind_tapped_mana(engine, source, ordinal);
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
        if let Some(payment) = engine.pending_payment().filter(|pending| {
            acts_for(engine, pending.authority, actor)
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
            return Ok(Some(taken_over(engine, &outcome)?));
        }
        let payment_sacrifices = action
            .choices
            .as_ref()
            .and_then(|choices| choices.payment.as_ref())
            .map_or(&[][..], |payment| payment.sacrifices.as_slice());
        let variables = action
            .choices
            .as_ref()
            .map_or(&[][..], |choices| choices.variables.as_slice());
        let status =
            if (payment_sacrifices.is_empty() && variables.is_empty()) || direct_mana_ability {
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
                self.activate_mana_ability_with_payment(
                    engine,
                    actor,
                    (variables, &sacrifices),
                    activation,
                    next,
                )?
            };
        if matches!(status, ActionStatus::Committed) && self.rule_choice_waits(engine) {
            require_answer(engine, next)?;
            return Ok(Some(ActionStatus::Suspended));
        }
        Ok(Some(status))
    }

    fn activate_mana_ability_with_payment(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        (variables, sacrifices): (&[proto::VariableChoice], &[vizier_core::ObjectId]),
        selected: ManaAbilityActivation,
        next: Option<&proto::action::Kind>,
    ) -> Result<ActionStatus, ComplianceError> {
        let mut outcome = self.submit_new(
            engine,
            actor,
            MagicCommand::ActivateManaAbility {
                activation: selected,
            },
        )?;
        // X comes before the payment (rules 601.2b and 602.2b).
        if matches!(outcome, MagicOutcome::SuspendedVariables(_)) && !variables.is_empty() {
            let named = proto::ChooseVariablesAction {
                variables: variables.to_vec(),
            };
            let status = self.choose_variables(engine, actor, &named, next)?;
            let Some(payment) = engine.pending_payment() else {
                return Ok(status);
            };
            outcome = MagicOutcome::SuspendedPayment(payment);
        }
        let MagicOutcome::SuspendedPayment(payment) = outcome else {
            return primitive_outcome(&outcome);
        };
        let outcome = self.payment_choice(
            engine,
            actor,
            &payment,
            ManaPaymentChoice::AutoPay {
                sacrifices: sacrifices.to_vec(),
            },
        )?;
        primitive_outcome(&outcome)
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

    pub(super) fn choose_mana_ability(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        action: &proto::GeneralChoiceAction,
        next: Option<&proto::action::Kind>,
        pending: &vizier_magic::PendingManaAbilityDecision,
    ) -> Result<ActionStatus, ComplianceError> {
        if !acts_for(engine, pending.authority, actor) {
            return Ok(ActionStatus::Rejected(
                "choice actor is not the decision authority".to_owned(),
            ));
        }
        let Some(ability_ordinal) = action.occurrence.checked_sub(1) else {
            return Err(ComplianceError::invalid(
                "mana ability choice requires a positive printed ability ordinal",
            ));
        };
        let source = self.object(engine, &action.source)?;
        let mana_kind = chosen_mana_kind(action)?.map(Into::into);
        let requested = ManaAbilityActivation {
            source,
            ability_ordinal,
            mana_kind,
            sacrifice: None,
            counters_removed: None,
        };
        if !pending.sources.contains(&requested) {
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
        answered(engine, &outcome, next)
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
/// A face-down permanent can have a mana ability and a turn-face-up action
/// with the same ordinal (rule 702.37e). Once the permanent is tapped, the
/// printed ordinal names the action.
fn is_hidden_behind_tapped_mana(
    engine: &vizier_magic::MagicEngine,
    source: vizier_core::ObjectId,
    ordinal: u32,
) -> bool {
    let tapped = engine.state().objects().get(source).is_some_and(
        |object| matches!(&object.role, ObjectRole::Permanent(permanent) if permanent.tapped),
    );
    tapped
        && engine
            .effective_activated_ability_definition(source, ordinal)
            .is_some_and(|ability| {
                ability
                    .activation
                    .as_ref()
                    .is_some_and(|activation| !activation.is_mana_ability)
            })
}

fn is_direct_mana_ability(
    engine: &vizier_magic::MagicEngine,
    source: vizier_core::ObjectId,
    ordinal: u32,
) -> bool {
    engine
        .effective_mana_ability_definition(source, ordinal)
        .is_some_and(|ability| {
            !vizier_magic::mana_ability_needs_activation(engine.card_pack().catalog(), ability)
                && ability
                    .activation
                    .as_ref()
                    .is_some_and(|activation| activation.is_mana_ability)
        })
}
