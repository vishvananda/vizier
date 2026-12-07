//! Decode a permanent-existence guard and delegate its destruction to the ordinary renderer.
use super::{RulesTextErrorKind, RulesTextToken, TermCase};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};
use vizier_rules::{IntegerComparison, Operation, QueryKind, ValueType};

fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("permanent-control guarded destruction")
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let id = ability.programs.resolution.ok_or_else(invalid)?;
    let program = catalog.program(id).ok_or_else(invalid)?;
    let player = program
        .parameters
        .iter()
        .find(|p| p.value_type == ValueType::Player)
        .copied()
        .ok_or_else(invalid)?;
    let mut operations = program.operations.as_slice();
    let (selection, selected) =
        super::object_set_decode::selection(&mut operations, player).ok_or_else(invalid)?;
    let [
        Operation::Query {
            out: count,
            kind: QueryKind::ObjectSetSize,
            inputs,
        },
        Operation::ConstInt {
            out: zero,
            value: 0,
        },
        Operation::CompareInt {
            out: holds,
            left,
            right,
            comparison: IntegerComparison::GreaterThan,
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = operations
    else {
        return Err(invalid());
    };
    if inputs.as_slice() != [selected]
        || left != count
        || right != zero
        || condition != holds
        || !else_operations.is_empty()
        || !selection.controlled()
        || selection.nontoken
        || selection.tapped.is_some()
        || selection.expansion.is_some()
    {
        return Err(invalid());
    }
    let mut output = vec![RulesTextToken::Text("If you control a ".into())];
    match (selection.types.as_slice(), selection.subtypes.as_slice()) {
        ([] | [crate::PermanentType::Land], [(name, true)]) => {
            output.push(RulesTextToken::Subtype(
                catalog
                    .registries
                    .subtypes
                    .id_for(name)
                    .ok_or_else(invalid)?,
                TermCase::Canonical,
            ));
        }
        ([kind], []) => output.push(RulesTextToken::CardType(
            catalog
                .registries
                .card_types
                .id_for(kind.oracle_name())
                .ok_or_else(invalid)?,
            TermCase::Lowercase,
        )),
        ([], []) => output.push(RulesTextToken::Text("permanent".into())),
        _ => return Err(invalid()),
    }
    output.push(RulesTextToken::Text(", ".into()));
    let mut copied = catalog.clone();
    copied.programs[id.index() as usize].operations = then_operations
        .iter()
        .cloned()
        .chain([Operation::Return])
        .collect();
    let decoder = super::decode::ProgramDecoder::new(&copied.programs[id.index() as usize])?;
    let regeneration = decoder.destroy_target()?;
    let mut body = super::action_render::render_destroy_with_decoder(
        &copied,
        face,
        ability,
        regeneration,
        &decoder,
    )?;
    if let Some(RulesTextToken::Text(text)) = body.first_mut()
        && let Some(first) = text.get_mut(..1)
    {
        first.make_ascii_lowercase();
    }
    output.extend(body);
    Ok(output)
}
