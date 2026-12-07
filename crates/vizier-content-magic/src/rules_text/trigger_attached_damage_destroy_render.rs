use vizier_rules::ActionKind;

use crate::{
    AbilityDefinition, AbilitySource, AbilityTrait, DefinitionCatalog, TriggerControllerScope,
    TriggerEventKind, TriggerSubject,
};

use super::decode::ProgramDecoder;
use super::fragments::{TokenBuilder, attached_subject};
use super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "attached damage destroy trigger",
        ))?;
    if trigger.event != TriggerEventKind::Damage
        || trigger.subject != TriggerSubject::DamageRecipientAttachedObject
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.object_filter.is_some()
        || !trigger.additional_events.is_empty()
        || trigger.step.is_some()
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.activation_cost_filter != crate::TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != crate::TriggerActivationKindFilter::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.exclude_source
        || !trigger.captures.is_empty()
        || trigger.observation_condition.is_some()
        || !ability.traits.contains(&AbilityTrait::UsesAttachedObject)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached damage destroy trigger axes",
        ));
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "attached damage destroy resolution",
        ))?;
    let decoder = ProgramDecoder::new(program)?;
    let [subject, regeneration_allowed] = decoder.action(ActionKind::DestroyObject)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached destruction operands",
        ));
    };
    if program.kind != vizier_rules::ProgramKind::Resolution
        || !program.captures.is_empty()
        || program.parameters.as_slice() != [*subject]
        || !matches!(program.operations.as_slice(), [
            vizier_rules::Operation::ConstBool { out, value: true },
            vizier_rules::Operation::ApplyAction { kind: ActionKind::DestroyObject, inputs, continuation_slot: None, item_bound: 1 },
            vizier_rules::Operation::Return,
        ] if out == regeneration_allowed && inputs.as_slice() == [*subject, *regeneration_allowed])
        || !decoder.boolean(*regeneration_allowed)?
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached destruction regeneration policy",
        ));
    }

    let mut output = TokenBuilder::default();
    output.text("When ");
    output.extend(attached_subject(catalog, face, false)?);
    output.text(" is dealt damage, destroy it.");
    Ok(output.finish())
}
