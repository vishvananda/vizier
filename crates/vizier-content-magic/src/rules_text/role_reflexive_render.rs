//! Decode a paid entry instruction and its separately queued Role creation.
use super::fragments::{TokenBuilder, mana_cost_tokens, object_subject};
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, ResolutionPaymentCost,
    ResolutionPaymentOutcome, TriggerEventKind, TriggerSubject,
};
use vizier_rules::Operation;

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("entry reflexive mana payment");
    let trigger = ability.trigger.as_deref().ok_or_else(invalid)?;
    let payment = ability.resolution_payment.as_ref().ok_or_else(invalid)?;
    let ResolutionPaymentCost::FixedReflexive {
        cost,
        reflexive_ordinal,
    } = payment.cost
    else {
        return Err(invalid());
    };
    let program = super::misc_render::resolution_program(catalog, ability)?;
    if ability.kind != AbilityKind::Triggered
        || !ability.targets.is_empty()
        || trigger.event != TriggerEventKind::ZoneChange
        || trigger.subject != TriggerSubject::Source
        || trigger.from_zone.is_some()
        || trigger.to_zone != Some(crate::AbilityZone::Battlefield)
        || payment.effect_on != ResolutionPaymentOutcome::Paid
        || payment.payer != crate::TriggerPlayer::AbilityController
        || payment.preparation_program.is_some()
        || payment.alternate_program.is_some()
        || program.operations.as_slice() != [Operation::Return]
    {
        return Err(invalid());
    }
    let mut companion = catalog
        .ability_on_owner(ability.owner, reflexive_ordinal)
        .and_then(|id| catalog.ability(id))
        .cloned()
        .ok_or_else(invalid)?;
    if companion.kind != AbilityKind::Triggered || companion.resolution_payment.is_some() {
        return Err(invalid());
    }
    companion.kind = AbilityKind::Spell;
    companion.trigger = None;
    let mut instruction = super::role_token_render::render(catalog, face, &companion)?;
    let Some(RulesTextToken::Text(first)) = instruction.first_mut() else {
        return Err(invalid());
    };
    first
        .get_mut(..1)
        .ok_or_else(invalid)?
        .make_ascii_lowercase();
    let mut output = TokenBuilder::default();
    output.text("When ");
    output.extend(object_subject(catalog, face, false));
    output.text(" enters, you may pay ");
    output.extend(mana_cost_tokens(catalog, cost)?);
    output.text(". When you do, ");
    output.extend(instruction);
    Ok(output.finish())
}
