use vizier_rules::{
    ActionKind, CapturedRuleKind, DurationKind, IterationAuthority, Operation, ProgramKind,
    SelectorKind, ValueType,
};

use crate::{AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog};

use super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, attached_subject,
};
use super::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid =
        || RulesTextErrorKind::InvalidProgramShape("attached creature attack-if-able effect");
    if ability.kind != AbilityKind::Activated || !ability.targets.is_empty() {
        return Err(invalid());
    }
    let activation =
        ability
            .activation
            .as_deref()
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "attached attack activation",
            ))?;
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let [source, ability_parameter] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        Operation::ConstInt {
            out: relation,
            value: relation_value,
        },
        Operation::Select {
            out: objects,
            selector: SelectorKind::RelatedObjectsOfObject,
            inputs: select_inputs,
            maximum: select_maximum,
        },
        Operation::ConstDuration {
            out: duration,
            value: DurationKind::UntilEndOfTurn,
        },
        Operation::ConstCapturedRule {
            out: rule,
            value: CapturedRuleKind::AttackIfAble,
        },
        Operation::ForEach {
            collection,
            item,
            maximum,
            authority: IterationAuthority::FiniteCollection,
            operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    let [
        Operation::AsTarget {
            out: target,
            input: selected_object,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateRuleEffect,
            inputs: action_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
    ] = operations.as_slice()
    else {
        return Err(invalid());
    };
    if program.kind != ProgramKind::Resolution
        || !program.captures.is_empty()
        || source.value_type != ValueType::Object
        || ability_parameter.value_type != ValueType::Ability
        || relation.value_type != ValueType::Int
        || *relation_value != vizier_rules::ObjectRelationKind::Attachment.runtime_tag()
        || select_inputs.as_slice() != [*source, *relation]
        || *select_maximum != vizier_rules::MAXIMUM_BOUNDED_ITEMS
        || objects.value_type != ValueType::ObjectSet
        || duration.value_type != ValueType::Duration
        || rule.value_type != ValueType::CapturedRule
        || collection != objects
        || item.value_type != ValueType::Object
        || *maximum != vizier_rules::MAXIMUM_BOUNDED_ITEMS
        || selected_object != item
        || target.value_type != ValueType::Target
        || action_inputs.as_slice() != [*rule, *target, *duration]
    {
        return Err(invalid());
    }

    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.extend(attached_subject(catalog, face, true)?);
    output.text(" attacks this turn if able.");
    output.extend(activation_suffix(catalog, face, activation));
    Ok(output.finish())
}
