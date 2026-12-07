//! Reconstruct the Case keyword from its typed trigger, designation and count guard.
use super::{RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, DefinitionCatalog, PermanentType, TriggerConditionDefinition,
    TriggerControllerScope, TriggerEventKind, TriggerStep,
};
pub(super) fn block(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<RulesTextBlock, RulesTextErrorKind> {
    let bad = || RulesTextErrorKind::InvalidProgramShape("Case solve trigger");
    let trigger = ability.trigger.as_ref().ok_or_else(bad)?;
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::End)
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.intervening_condition != Some(TriggerConditionDefinition::SourceNotSolved)
        || ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            != Some(&crate::case_program::solve())
    {
        return Err(bad());
    }
    let condition = ability
        .programs
        .condition
        .and_then(|id| catalog.program(id))
        .ok_or_else(bad)?;
    let (types, minimum) =
        crate::case_program::decode_count_condition(condition).ok_or_else(bad)?;
    let kinds = [
        PermanentType::Artifact,
        PermanentType::Creature,
        PermanentType::Enchantment,
        PermanentType::Land,
        PermanentType::Planeswalker,
    ];
    let subject = kinds
        .into_iter()
        .filter(|kind| types & kind.runtime_bit() != 0)
        .map(|kind| format!("{}s", kind.oracle_name().to_ascii_lowercase()))
        .collect::<Vec<_>>()
        .join(" or ");
    Ok(RulesTextBlock {
        source: RulesTextBlockSource::Ability(ability.id),
        tokens: vec![
            RulesTextToken::Text("To solve — You control ".to_owned()),
            super::fragments::number(i64::from(minimum), super::token::NumberStyle::Word),
            RulesTextToken::Text(format!(" or more {subject}.")),
        ],
    })
}
