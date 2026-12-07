//! Decode fixed counter proposals on a single target, without Oracle text.
use super::decode::ProgramDecoder;
use super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, counter_indefinite_article,
    effect_recipient, number,
};
use super::misc_render::resolution_program;
use super::token::{NumberStyle, RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilitySource, CounterKind, DefinitionCatalog};
use vizier_rules::{Operation, ProposalKind};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("fixed counter bundle on one target");
    let program = resolution_program(catalog, ability)?;
    let [target] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        Operation::ValidateTarget {
            target: validated,
            target_spec: 1,
        },
        rest @ ..,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    if target != validated || ability.targets.len() != 1 {
        return Err(invalid());
    }
    let Some((Operation::Return, proposals)) = rest.split_last() else {
        return Err(invalid());
    };
    if proposals.is_empty() || proposals.len() % 3 != 0 {
        return Err(invalid());
    }
    let decoder = ProgramDecoder::new(program)?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Put ");
    for (index, chunk) in proposals.as_chunks::<3>().0.iter().enumerate() {
        let [
            Operation::ConstInt { out: kind, .. },
            Operation::ConstInt { out: amount, .. },
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs,
            },
        ] = chunk
        else {
            return Err(invalid());
        };
        if inputs.as_slice() != [*target, *kind, *amount] {
            return Err(invalid());
        }
        let counter = CounterKind::from_runtime_tag(decoder.integer(*kind)?).ok_or_else(invalid)?;
        let count = decoder.integer(*amount)?;
        if count <= 0 {
            return Err(invalid());
        }
        if index != 0 {
            output.text(" and ");
        }
        if count == 1 {
            output.text(counter_indefinite_article(counter));
        } else {
            output.token(number(count, NumberStyle::Word));
            output.text(" ");
        }
        output.token(RulesTextToken::Counter(counter));
        if count != 1 {
            output.text("s");
        }
    }
    output.text(" on ");
    output.extend(effect_recipient(catalog, face, ability, false)?);
    output.text(".");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}
