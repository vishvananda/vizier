//! Retain a printed ability word within the existing mechanic identity.

use crate::{AbilitySpec, ActivationConditionValue, ActivationObjectCount};

const THRESHOLD: &str = "threshold.activation.";
const METALCRAFT: &str = "metalcraft.activation.";

pub(super) fn is_count_word(word: &str, mechanic: &str) -> bool {
    match word {
        "Threshold" => mechanic.starts_with(THRESHOLD),
        "Metalcraft" => mechanic.starts_with(METALCRAFT),
        _ => false,
    }
}

pub(super) fn mechanic(source: &str, spec: &AbilitySpec, body: &str) -> String {
    let count = spec.activation.as_ref().and_then(|activation| {
        activation
            .conditions
            .iter()
            .find_map(|condition| match condition.value {
                ActivationConditionValue::ActivatorObjectCount(selector) => Some(selector),
                _ => None,
            })
    });
    match count {
        Some(ActivationObjectCount::GraveyardCards) if source.starts_with("Threshold — ") => {
            format!("{THRESHOLD}{body}")
        }
        Some(ActivationObjectCount::ControlledCardType(crate::PermanentType::Artifact))
            if source.starts_with("Metalcraft — ") =>
        {
            format!("{METALCRAFT}{body}")
        }
        _ => crate::compiler_hellbent::activation_mechanic(source, spec, body),
    }
}
