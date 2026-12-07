//! Render Alliance from the typed creature-entry condition and effect program.
use super::decode::ProgramDecoder;
use super::fragments::TokenBuilder;
use super::token::{RulesTextErrorKind, RulesTextToken, TermCase};
use crate::{
    AbilityDefinition, AbilitySource, AbilityZone, DefinitionCatalog, SourceTapCondition,
    TargetPredicate, TriggerControllerScope, TriggerEventKind, TriggerSubject,
};
use vizier_rules::ProposalKind;

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("other controlled creature entry");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .ok_or_else(invalid)?;
    if trigger.event != TriggerEventKind::ZoneChange
        || trigger.from_zone.is_some()
        || trigger.to_zone != Some(AbilityZone::Battlefield)
        || trigger.object_filter != Some(TargetPredicate::PermanentTypes(vec![creature]))
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != TriggerSubject::Any
        || !trigger.exclude_source
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Any
        || trigger.step.is_some()
        || !trigger.additional_events.is_empty()
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || !trigger.captures.is_empty()
        || trigger.observation_condition.is_some()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
    {
        return Err(invalid());
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let decoder = ProgramDecoder::new(program)?;
    let mut effect = if decoder.proposal(ProposalKind::Damage).is_ok() {
        super::numeric_render::render_damage(catalog, face, ability)?
    } else if program
        .required_capabilities
        .contains(&vizier_rules::Capability::DamageProposal)
    {
        super::each_opponent_damage_render::render(catalog, face, ability)?
    } else {
        super::source_trigger_effect_render::render(catalog, ability)?
    };
    match effect.first_mut().ok_or_else(invalid)? {
        RulesTextToken::Text(text) => text
            .get_mut(..1)
            .ok_or_else(invalid)?
            .make_ascii_lowercase(),
        RulesTextToken::PlayerReference(_, case) => *case = TermCase::Lowercase,
        RulesTextToken::CardName(_) | RulesTextToken::ShortCardName(_) => {}
        _ => return Err(invalid()),
    }
    let mut output = TokenBuilder::default();
    if catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .is_some_and(|entry| entry.external_id == "trigger.alliance")
    {
        output.text("Alliance — ");
    }
    output.text("Whenever another creature you control enters, ");
    output.extend(effect);
    Ok(output.finish())
}
