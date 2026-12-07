//! Rules text of a successful top-exile permission and its trigger guard.
use super::{
    fragments::{TokenBuilder, source_subject},
    token::{NumberStyle, RulesTextErrorKind, RulesTextToken},
};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, TriggerControllerScope,
    TriggerEventKind, TriggerStep,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    program: &vizier_rules::Program,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = RulesTextErrorKind::InvalidProgramShape("replaceable top-exile permission");
    if !vizier_rules::is_top_exile_grant(program)
        || !ability.targets.is_empty()
        || ability.kind != AbilityKind::Triggered
    {
        return Err(invalid);
    }
    let trigger = ability.trigger.as_ref().ok_or_else(|| invalid.clone())?;
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::End)
        || trigger.controller_scope != TriggerControllerScope::SourceController
    {
        return Err(invalid);
    }
    let threshold = trigger
        .condition_program
        .and_then(|condition| catalog.program(condition))
        .and_then(crate::controller_creature_power_condition::threshold)
        .ok_or(invalid)?;
    let mut output = TokenBuilder::default();
    output.text("At the beginning of your end step, if you control a creature with power ");
    output.token(super::misc_render::number(
        crate::NumberExpr::Constant(threshold),
        NumberStyle::Digits,
    ));
    output.text(" or greater, exile the top card of your library. You may play that card until you exile another card with ");
    output.extend(source_subject(catalog, face, ability, false));
    output.text(".");
    Ok(output.finish())
}
