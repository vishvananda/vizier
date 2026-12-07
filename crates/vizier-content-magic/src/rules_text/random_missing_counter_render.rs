//! Render the checked trigger and whitelist from the compiled program.

use super::fragments::{TokenBuilder, source_subject};
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, SourceTapCondition,
    TriggerControllerScope, TriggerEventKind, TriggerStep, TriggerSubject,
};
use vizier_rules::CounterKind;

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("random missing source counter");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::BeginningOfCombat)
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != TriggerSubject::Any
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.intervening_condition.is_some()
        || trigger.condition_program.is_some()
        || trigger.object_filter.is_some()
        || !trigger.captures.is_empty()
        || !ability.targets.is_empty()
    {
        return Err(invalid());
    }
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let kinds = crate::random_missing_counter_placement::decode(program).ok_or_else(invalid)?;
    let mut kinds: Vec<_> = kinds.kinds().map(CounterKind::source_name).collect();
    let final_kind = kinds.pop().ok_or_else(invalid)?;
    let names = match kinds.as_slice() {
        [] => final_kind.to_owned(),
        [first] => format!("{first} and {final_kind}"),
        _ => format!("{}, and {final_kind}", kinds.join(", ")),
    };
    let mut output = TokenBuilder::default();
    output
        .text("At the beginning of combat on your turn, choose a kind of counter at random that ");
    output.extend(source_subject(catalog, face, ability, false));
    output.text(format!(
        " doesn't have on it from among {names}. Put a counter of that kind on "
    ));
    output.extend(source_subject(catalog, face, ability, false));
    output.text(".");
    Ok(output.finish())
}
