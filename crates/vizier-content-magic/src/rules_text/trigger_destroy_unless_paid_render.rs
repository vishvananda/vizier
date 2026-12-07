use vizier_rules::{ActionKind, Operation, ProgramKind, ValueType};

use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityTrait, DefinitionCatalog,
    TriggerControllerScope, TriggerEventKind, TriggerStep,
};

use super::fragments::TokenBuilder;
use super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render_attached_land_destroy_unless_paid(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "land upkeep trigger",
        ))?;
    if ability.kind != AbilityKind::Triggered
        || trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.controller_scope != TriggerControllerScope::Any
        || !ability.traits.contains(&AbilityTrait::UsesAttachedObject)
        || !ability.targets.is_empty()
        || ability.activation.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached-land upkeep trigger",
        ));
    }
    let id = ability
        .programs
        .resolution
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "resolution program",
        ))?;
    let program = catalog
        .program(id)
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "resolution program",
        ))?;
    let [subject] = program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached-land upkeep parameter",
        ));
    };
    let [
        Operation::AsObjectSet {
            out: objects,
            input,
        },
        Operation::ConstBool {
            out: regeneration,
            value: true,
        },
        Operation::ConstInt {
            out: payer,
            value: 1,
        },
        Operation::ConstInt {
            out: mana,
            value: mana_amount,
        },
        Operation::ConstInt {
            out: life,
            value: life_amount,
        },
        Operation::ApplyAction {
            kind: ActionKind::DestructionPayment,
            inputs,
            continuation_slot: Some(0),
            item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached-land upkeep resolution",
        ));
    };
    if program.kind != ProgramKind::TriggerResolution
        || subject.value_type != ValueType::Object
        || *input != *subject
        || inputs.as_slice() != [*objects, *regeneration, *payer, *mana, *life]
        || *mana_amount <= 0
        || *life_amount <= 0
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached-land upkeep payment operands",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text(format!(
        "At the beginning of the upkeep of enchanted land's controller, destroy that land unless that player pays {{{mana_amount}}} or {life_amount} life."
    ));
    Ok(output.finish())
}
