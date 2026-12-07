//! Decode the targeting condition and the existing source-sacrifice program.

use super::decode::ProgramDecoder;
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, SourceTapCondition,
    TriggerControllerScope, TriggerEventKind, TriggerSubject,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("targeting source sacrifice");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || trigger.event != TriggerEventKind::BecomesTarget
        || !trigger.additional_events.is_empty()
        || trigger.step.is_some()
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.subject != TriggerSubject::Source
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.object_filter.is_some()
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || !ability.targets.is_empty()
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
    if program.kind != vizier_rules::ProgramKind::TriggerResolution {
        return Err(invalid());
    }
    ProgramDecoder::new(program)?.sacrificed_target()?;
    Ok(vec![RulesTextToken::Text(
        "When this creature becomes the target of a spell or ability, sacrifice it.".to_owned(),
    )])
}
