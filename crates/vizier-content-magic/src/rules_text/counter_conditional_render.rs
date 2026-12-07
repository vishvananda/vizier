use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, ManaColor, TargetPredicate};
use vizier_rules::{ActionKind, Operation, QueryKind, ValueType};

use super::decode::ProgramDecoder;
use super::fragments::{TokenBuilder, target_phrase};
use super::token::{RulesTextBlock, RulesTextErrorKind, RulesTextToken, TermCase};

pub(super) fn append_draw(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    mut block: RulesTextBlock,
) -> Result<RulesTextBlock, RulesTextErrorKind> {
    super::schedule_draw_render::append_to_rendered(catalog, ability, &mut block.tokens)?;
    Ok(block)
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target_group] = ability.targets.as_slice() else {
        return Err(invalid("one conditional counter target"));
    };
    if !matches!(target_group.predicate, TargetPredicate::SpellTypes(_)) {
        return Err(invalid("instant or other typed spell target"));
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(invalid("conditional counter resolution"))?;
    ProgramDecoder::new(program)?;
    let [target, ability_parameter] = program.parameters.as_slice() else {
        return Err(invalid("conditional counter parameter"));
    };
    let [
        Operation::ValidateTarget {
            target: validated,
            target_spec: 1,
        },
        Operation::ConstInt {
            out: mask_register,
            value: color_mask,
        },
        Operation::Query {
            out: matched,
            kind: QueryKind::TargetHasColors,
            inputs: query_inputs,
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
        ..,
    ] = program.operations.as_slice()
    else {
        return Err(invalid("conditional counter operations"));
    };
    let [
        Operation::ApplyAction {
            kind: ActionKind::CounterStackObject,
            inputs: counter_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
    ] = then_operations.as_slice()
    else {
        return Err(invalid("conditional counter action"));
    };
    if target.value_type != ValueType::Target
        || ability_parameter.value_type != ValueType::Ability
        || validated != target
        || query_inputs.as_slice() != [*target, *mask_register]
        || condition != matched
        || counter_inputs.as_slice() != [*target]
        || !else_operations.is_empty()
    {
        return Err(invalid("conditional counter operands"));
    }
    let color = [
        ManaColor::White,
        ManaColor::Blue,
        ManaColor::Black,
        ManaColor::Red,
        ManaColor::Green,
    ]
    .into_iter()
    .find(|color| i64::from(color.runtime_bit()) == *color_mask)
    .ok_or(invalid("conditional counter color"))?;
    let mut output = TokenBuilder::default();
    output.text("Counter target ");
    output.extend(target_phrase(catalog, target_group)?);
    output.text(" if it's ");
    output.token(RulesTextToken::Color(color, TermCase::Lowercase));
    output.text(".");
    Ok(output.finish())
}

fn invalid(shape: &'static str) -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape(shape)
}
