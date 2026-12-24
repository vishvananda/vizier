//! Native activation identities shared by commands and payment continuations.
use super::{WireError, decode_object_id, encode_object_id, private, required};
use crate::wire::{decode_mana_pick, encode_pick_combination, encode_pick_kind};

pub(super) fn encode_mana_activation(
    value: crate::ManaAbilityActivation,
) -> private::StoredManaAbilityCommand {
    let crate::ManaAbilityActivation {
        source,
        ability_ordinal,
        mana_kind,
        counters_removed,
        sacrifice,
    } = value;
    private::StoredManaAbilityCommand {
        source: Some(encode_object_id(source)),
        ability_ordinal,
        mana_kind: encode_pick_kind(mana_kind),
        mana_combination: encode_pick_combination(mana_kind),
        triggered_mana: None,
        counters_removed,
        sacrifice: sacrifice.map(encode_object_id),
    }
}

pub(super) fn decode_mana_activation(
    value: &private::StoredManaAbilityCommand,
) -> Result<crate::ManaAbilityActivation, WireError> {
    if value.triggered_mana.is_some() {
        return Err(WireError::new(
            super::WireErrorKind::InvalidDomain,
            "stored.mana.triggered",
        ));
    }
    Ok(crate::ManaAbilityActivation {
        source: decode_object_id(required(value.source, "stored.mana.source")?)?,
        ability_ordinal: value.ability_ordinal,
        mana_kind: decode_mana_pick(value.mana_kind, value.mana_combination)?,
        sacrifice: value.sacrifice.map(decode_object_id).transpose()?,
        counters_removed: value.counters_removed,
    })
}

pub(super) fn encode_payment_sources(
    sources: &[crate::ManaAbilityActivation],
    rewards: &crate::PaymentTriggeredMana,
) -> Vec<private::StoredManaAbilityCommand> {
    sources
        .iter()
        .copied()
        .map(|activation| {
            let mut result = encode_mana_activation(activation);
            result.triggered_mana = rewards
                .get(&activation.source)
                .map(|accepted| super::triggered_mana::encode(accepted));
            result
        })
        .collect()
}

pub(super) fn decode_payment_sources(
    values: Vec<private::StoredManaAbilityCommand>,
) -> Result<
    (
        Vec<crate::ManaAbilityActivation>,
        crate::PaymentTriggeredMana,
    ),
    WireError,
> {
    super::bounded(values.len(), "stored.payment.sources")?;
    let mut rewards = crate::PaymentTriggeredMana::new();
    let sources = values
        .into_iter()
        .map(|mut value| {
            let accepted = value
                .triggered_mana
                .take()
                .map(super::triggered_mana::decode)
                .transpose()?;
            let activation = decode_mana_activation(&value)?;
            if let Some(accepted) = accepted {
                if rewards
                    .get(&activation.source)
                    .is_some_and(|current| current != &accepted)
                {
                    return Err(WireError::new(
                        super::WireErrorKind::InvalidDomain,
                        "stored.mana.triggered",
                    ));
                }
                rewards.insert(activation.source, accepted);
            }
            Ok(activation)
        })
        .collect::<Result<_, _>>()?;
    Ok((sources, rewards))
}

pub(crate) fn encode_ability_activation(
    value: crate::AbilityActivation,
) -> private::StoredAbilityCommand {
    let crate::AbilityActivation {
        source,
        ability_ordinal,
    } = value;
    private::StoredAbilityCommand {
        source: Some(encode_object_id(source)),
        ability_ordinal,
    }
}

pub(crate) fn decode_ability_activation(
    value: private::StoredAbilityCommand,
) -> Result<crate::AbilityActivation, WireError> {
    Ok(crate::AbilityActivation {
        source: decode_object_id(required(value.source, "stored.ability.source")?)?,
        ability_ordinal: value.ability_ordinal,
    })
}
