//! Preserve explicit optional mana-trigger choices in commands and continuations.
use super::{
    WireError, WireErrorKind, bounded, decode_ability_definition_id, decode_mana_activation,
    decode_object_id, encode_ability_definition_id, encode_object_id, private, required,
};
use vizier_magic::{
    MagicCommand, ManaAbilityActivation, SuspendedManaAbility, TriggeredManaSelection,
};

pub(super) fn encode_command(
    activation: ManaAbilityActivation,
    accepted: &[TriggeredManaSelection],
) -> private::StoredTriggeredManaCommand {
    private::StoredTriggeredManaCommand {
        activation: Some(super::encode_mana_activation(activation)),
        selections: Some(encode(accepted)),
    }
}

pub(super) fn decode_command(
    value: private::StoredTriggeredManaCommand,
) -> Result<MagicCommand, WireError> {
    Ok(MagicCommand::ActivateManaAbilityWithTriggeredMana {
        activation: decode_mana_activation(required(
            value.activation.as_ref(),
            "stored.triggered_mana.activation",
        )?)?,
        accepted: decode(required(
            value.selections,
            "stored.triggered_mana.selections",
        )?)?,
    })
}

pub(super) fn encode(values: &[TriggeredManaSelection]) -> private::StoredTriggeredManaSelections {
    private::StoredTriggeredManaSelections {
        accepted: values
            .iter()
            .map(|value| private::StoredTriggeredManaSelection {
                source: Some(encode_object_id(value.source)),
                ability: Some(encode_ability_definition_id(value.ability)),
                amount: value.amount.get(),
                produced_kind: value.produced_kind.map(super::encode_mana_kind),
            })
            .collect(),
    }
}

pub(super) fn decode(
    value: private::StoredTriggeredManaSelections,
) -> Result<Vec<TriggeredManaSelection>, WireError> {
    bounded(value.accepted.len(), "stored.triggered_mana.accepted")?;
    value
        .accepted
        .into_iter()
        .map(|value| {
            Ok(TriggeredManaSelection {
                source: decode_object_id(required(value.source, "stored.triggered_mana.source")?)?,
                ability: decode_ability_definition_id(
                    value.ability,
                    "stored.triggered_mana.ability",
                )?,
                amount: std::num::NonZeroU32::new(value.amount).ok_or_else(|| {
                    WireError::new(WireErrorKind::InvalidDomain, "stored.triggered_mana.amount")
                })?,
                produced_kind: value
                    .produced_kind
                    .map(super::decode_mana_kind)
                    .transpose()?,
            })
        })
        .collect()
}

pub(super) fn decode_pending(
    activation: Option<private::StoredManaAbilityCommand>,
    selections: Option<private::StoredTriggeredManaSelections>,
    next_mana_trigger: Option<u32>,
    payment_resume: Option<super::wire::StackChoices>,
) -> Result<Option<Box<SuspendedManaAbility>>, WireError> {
    let Some(activation) = activation else {
        if selections.is_some() || next_mana_trigger.is_some() || payment_resume.is_some() {
            return Err(WireError::new(
                WireErrorKind::MissingField,
                "in_flight.paid_mana_ability",
            ));
        }
        return Ok(None);
    };
    Ok(Some(Box::new(SuspendedManaAbility {
        activation: decode_mana_activation(&activation)?,
        triggered_mana: selections.map(decode).transpose()?,
        next_mana_trigger,
        payment_resume: payment_resume
            .map(super::super::object::decode_choices_for_execution)
            .transpose()?
            .map(Box::new),
    })))
}
