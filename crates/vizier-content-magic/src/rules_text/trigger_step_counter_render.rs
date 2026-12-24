//! Fixed positive source-counter changes on the controller's steps.
use super::{
    decode::DecodedCounterChange,
    fragments::{TokenBuilder, source_subject},
    token::{RulesTextErrorKind, RulesTextToken},
};
use crate::{
    AbilityDefinition, AbilitySource, AbilityTrait, DefinitionCatalog, NumberExpr,
    SourceTapCondition, TriggerControllerScope, TriggerEventKind, TriggerStep, TriggerSubject,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    change: &DecodedCounterChange,
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    let Some(trigger) = &ability.trigger else {
        return Ok(None);
    };
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.subject != TriggerSubject::Any
        || !(trigger.controller_scope == TriggerControllerScope::SourceController
            || (trigger.controller_scope == TriggerControllerScope::Any
                && trigger.step == Some(TriggerStep::Upkeep)
                && !ability.traits.contains(&AbilityTrait::OptionalResolution)))
        || !matches!(change.amount, Some(NumberExpr::Constant(n)) if n > 0)
    {
        return Ok(None);
    }
    let trigger_text = match trigger.step {
        Some(TriggerStep::Upkeep) if trigger.controller_scope == TriggerControllerScope::Any => {
            "At the beginning of each upkeep, "
        }
        Some(TriggerStep::Upkeep) => "At the beginning of your upkeep, ",
        Some(TriggerStep::Draw) => "At the beginning of your draw step, ",
        Some(TriggerStep::BeginningOfCombat) => "At the beginning of combat on your turn, ",
        Some(TriggerStep::End) => "At the beginning of your end step, ",
        Some(TriggerStep::FirstMainPhase) => "At the beginning of your first main phase, ",
        Some(
            TriggerStep::DeclareBlockers
            | TriggerStep::EndOfCombat
            | TriggerStep::SecondMainPhase
            | TriggerStep::PostcombatMainPhase
            | TriggerStep::MainPhase
            | TriggerStep::Cleanup,
        )
        | None => return Ok(None),
    };
    let mut output = TokenBuilder::default();
    output.text(trigger_text);
    match trigger.source_tap_condition {
        SourceTapCondition::Any => {}
        SourceTapCondition::Tapped | SourceTapCondition::Untapped => {
            output.text("if ");
            output.extend(source_subject(catalog, face, ability, false));
            output.text(
                if trigger.source_tap_condition == SourceTapCondition::Tapped {
                    " is tapped, "
                } else {
                    " is untapped, "
                },
            );
        }
    }
    if ability.traits.contains(&AbilityTrait::OptionalResolution) {
        output.text("you may ");
    }
    super::upkeep_counter_render::instruction(&mut output, change)?;
    if trigger.source_tap_condition == SourceTapCondition::Tapped {
        output.text(" on it");
    } else {
        output.text(" on ");
        output.extend(source_subject(catalog, face, ability, false));
    }
    output.text(".");
    Ok(Some(output.finish()))
}
