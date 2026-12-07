//! Decode the shared creation-and-source-attachment action for Equipment keywords.
use super::{decode::ProgramDecoder, token::RulesTextErrorKind};
use crate::{
    AbilityDefinition, AbilityKind, AbilityZone, DefinitionCatalog, TokenDefinition,
    TriggerEventKind, TriggerSubject,
};
use vizier_rules::{ActionKind, ValueType};

pub(super) fn token<'a>(
    catalog: &'a DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<&'a TokenDefinition, RulesTextErrorKind> {
    let invalid =
        || RulesTextErrorKind::InvalidProgramShape("token creation and source attachment");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || !ability.targets.is_empty()
        || trigger.event != TriggerEventKind::ZoneChange
        || trigger.subject != TriggerSubject::Source
        || trigger.from_zone.is_some()
        || trigger.to_zone != Some(AbilityZone::Battlefield)
    {
        return Err(invalid());
    }
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let decoder = ProgramDecoder::new(program)?;
    let [definition, controller] =
        decoder.unique_action(ActionKind::TokenCreationWithSourceAttachment)?
    else {
        return Err(invalid());
    };
    if definition.value_type != ValueType::Definition || controller.value_type != ValueType::Player
    {
        return Err(invalid());
    }
    let [id] = ability.token_definitions.as_slice() else {
        return Err(invalid());
    };
    catalog.token(*id).ok_or_else(invalid)
}
