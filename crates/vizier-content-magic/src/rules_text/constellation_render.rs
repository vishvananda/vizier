//! Derive the constellation clause from the typed entry trigger and resolution.
use super::{
    decode::ProgramDecoder,
    fragments::{TokenBuilder, object_subject},
    token::{RulesTextErrorKind, RulesTextToken, TermCase},
};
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
    let invalid = || RulesTextErrorKind::InvalidProgramShape("enchantment-entry trigger");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let enchantment = catalog
        .registries
        .card_types
        .id_for("Enchantment")
        .ok_or_else(invalid)?;
    if trigger.event != TriggerEventKind::ZoneChange
        || trigger.from_zone.is_some()
        || trigger.to_zone != Some(AbilityZone::Battlefield)
        || trigger.object_filter != Some(TargetPredicate::PermanentTypes(vec![enchantment]))
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || !matches!(
            trigger.subject,
            TriggerSubject::Any | TriggerSubject::SourceOrMatching
        )
        || trigger.exclude_source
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
    let mut effect = if let Some(body) =
        super::contract_render::inspected_library_body(catalog, ability, program, false)?
    {
        body
    } else if decoder.proposal(ProposalKind::LifeChange).is_ok() {
        super::numeric_render::render_life_gain(
            catalog,
            face,
            ability,
            !ability.targets.is_empty(),
        )?
    } else if decoder.proposal(ProposalKind::Draw).is_ok() {
        super::numeric_render::render_draw(catalog, face, ability, !ability.targets.is_empty())?
    } else if super::zone_render::decode_mill_target_player(program).is_ok() {
        super::zone_render::render_mill_target_player(catalog, face, ability)?
    } else {
        super::action_render::render_set_tapped(catalog, face, ability)?
    };
    match effect.first_mut().ok_or_else(invalid)? {
        RulesTextToken::Text(text) => text
            .get_mut(..1)
            .ok_or_else(invalid)?
            .make_ascii_lowercase(),
        RulesTextToken::PlayerReference(_, case) => *case = TermCase::Lowercase,
        _ => return Err(invalid()),
    }
    let mut output = TokenBuilder::default();
    if super::artifact_animation_render::mechanic_name(catalog, ability)
        == Some("trigger.constellation")
    {
        output.text("Constellation — ");
    }
    output.text("Whenever ");
    if trigger.subject == TriggerSubject::SourceOrMatching {
        output.extend(object_subject(catalog, face, false));
        output.text(" or another enchantment you control enters, ");
    } else {
        output.text("an enchantment you control enters, ");
    }
    output.extend(effect);
    Ok(output.finish())
}
