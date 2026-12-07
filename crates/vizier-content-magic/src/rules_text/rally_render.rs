//! Decode the source-or-subtype entry union and reuse each effect's decoder.
use super::fragments::{TokenBuilder, source_subject};
use super::token::{RulesTextErrorKind, RulesTextToken, TermCase};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityZone, DefinitionCatalog,
    SourceTapCondition, TargetPredicate, TriggerControllerScope, TriggerEventKind, TriggerSubject,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("source-or-subtype entry trigger");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let Some(TargetPredicate::PermanentSubtypes(subtypes)) = &trigger.object_filter else {
        return Err(invalid());
    };
    let [subtype] = subtypes.as_slice() else {
        return Err(invalid());
    };
    if ability.kind != AbilityKind::Triggered
        || trigger.event != TriggerEventKind::ZoneChange
        || trigger.from_zone.is_some()
        || trigger.to_zone != Some(AbilityZone::Battlefield)
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != TriggerSubject::SourceOrMatching
        || trigger.exclude_source
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Any
        || trigger.activation_cost_filter != crate::TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != crate::TriggerActivationKindFilter::Any
        || trigger.step.is_some()
        || !trigger.additional_events.is_empty()
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || !trigger.captures.is_empty()
        || trigger.observation_condition.is_some()
        || ability.activation.is_some()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
    {
        return Err(invalid());
    }
    let mut effect = if !ability.programs.continuous.is_empty() {
        super::action_render::render_object_set_pump(catalog, face, ability)?
    } else if let Ok(tokens) = super::group_life_loss_render::render(catalog, face, ability) {
        tokens
    } else {
        super::action_render::render_set_tapped(catalog, face, ability)
            .or_else(|_| super::source_trigger_effect_render::render(catalog, ability))?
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
        == Some("trigger.subtype_entry_ability_word")
    {
        output.text("Rally — ");
    }
    output.text("Whenever ");
    output.extend(source_subject(catalog, face, ability, false));
    output.text(" or another ");
    output.token(RulesTextToken::Subtype(*subtype, TermCase::Capitalized));
    output.text(" you control enters, ");
    output.extend(effect);
    Ok(output.finish())
}
