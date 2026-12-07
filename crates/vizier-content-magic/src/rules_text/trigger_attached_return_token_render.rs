//! Reconstruct an attached-creature death trigger that returns its Aura and creates a token.
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, TriggerEventKind};

use super::decode::ProgramDecoder;
use super::fragments::TokenBuilder;
use super::misc_render::{TokenQuantity, append_token_creation};
use super::token::RulesTextErrorKind;

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<super::RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "attached return-token trigger",
        ))?;
    if trigger.event != TriggerEventKind::ZoneChange
        || !super::trigger_attached_damage_token_render::unqualified(trigger)
        || trigger.subject != crate::TriggerSubject::AttachedObject
        || trigger.from_zone != Some(crate::AbilityZone::Battlefield)
        || trigger.to_zone != Some(crate::AbilityZone::Graveyard)
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::DiesOrExiled
        || trigger.object_filter
            != Some(crate::TargetPredicate::PermanentTypes(vec![
                catalog
                    .registries
                    .card_types
                    .id_for("Creature")
                    .ok_or(RulesTextErrorKind::InvalidProgramShape("creature registry"))?,
            ]))
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached death return-token event",
        ));
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "return-token program",
        ))?;
    ProgramDecoder::new(program)?;
    if ability.kind != crate::AbilityKind::Triggered
        || ability.activation.is_some()
        || ability.active_zones.zones != [crate::AbilityZone::Battlefield]
        || !ability.targets.is_empty()
        || trigger.controller_scope != crate::TriggerControllerScope::Any
        || !crate::attached_source_return::valid_capture(ability, catalog)
        || !crate::attached_source_return::is_token_program(program)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "return and create-token contract",
        ));
    }
    let [token_id] = ability.token_definitions.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one attached-death token definition",
        ));
    };
    let token = catalog
        .token(*token_id)
        .ok_or(RulesTextErrorKind::InvalidProgramShape("registered token"))?;

    let mut output = TokenBuilder::default();
    output.text("When enchanted creature dies, return this card to its owner's hand and you ");
    append_token_creation(
        &mut output,
        catalog,
        face,
        TokenQuantity::Fixed(1),
        token,
        true,
        false,
    )?;
    output.text(".");
    Ok(output.finish())
}
