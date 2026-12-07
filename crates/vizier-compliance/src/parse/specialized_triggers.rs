//! Dispatch for the case language's specialized triggered abilities.
use super::{
    ComplianceError, Statement, attachment_triggers, attack_pump, damage_triggers, mana_triggers,
    payment_triggers, permanent_tap_triggers, proto,
};

pub(super) fn parse_specialized_trigger(
    ability: &Statement,
    ordinal: usize,
) -> Result<Option<proto::AbilityDefinition>, ComplianceError> {
    if let Some(definition) = attack_pump::parse(ability, ordinal)? {
        return Ok(Some(definition));
    }
    if let Some(definition) = damage_triggers::parse(ability, ordinal)? {
        return Ok(Some(definition));
    }
    if let Some(definition) = permanent_tap_triggers::parse(ability, ordinal)? {
        return Ok(Some(definition));
    }
    if let Some(definition) = attachment_triggers::parse(ability, ordinal)
        .or_else(|| mana_triggers::parse(ability, ordinal))
    {
        return Ok(Some(definition));
    }
    payment_triggers::parse(ability, ordinal)
}
