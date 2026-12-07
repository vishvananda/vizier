//! Render independently decoded producers and uses of their movement results.
use super::{
    CountBindings, CountedSet, CountedZone, append_battlefield, decode_amount_proposal,
    invocation_bindings,
};
use crate::rules_text::{
    AbilitySource, RulesTextErrorKind, RulesTextToken,
    fragments::TokenBuilder,
    misc_render::{TokenQuantity, append_token_creation_with_entry, resolution_program},
    object_set_decode::{draw_count_selection, result_selection},
};
use crate::{AbilityDefinition, DefinitionCatalog};
use vizier_rules::{Operation, ProposalKind, QueryKind, Register, ValueType};

#[path = "movement_result_keyword_render.rs"]
mod keyword;
#[path = "movement_result_move_render.rs"]
mod movement;

#[derive(Clone, Copy)]
pub(super) struct Receipt {
    register: Register,
    verb: &'static str,
}

pub(in crate::rules_text) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = resolution_program(catalog, ability)?;
    let invalid = || RulesTextErrorKind::InvalidProgramShape("bound movement results");
    let grant = keyword::contribution(catalog, ability)?;
    if program.captures.iter().any(|capture| {
        !grant.is_some_and(|grant| grant.captures().contains(capture))
            && !program.operations.iter().any(|operation| {
                matches!(operation,
                Operation::ProposeEventWithResult { out, kind: ProposalKind::ZoneMove, .. }
                if vizier_rules::zone_move_arrivals_capture(*out).as_ref() == Some(capture))
            })
    }) {
        return Err(invalid());
    }
    let definition_count = program
        .parameters
        .iter()
        .take_while(|register| register.value_type == ValueType::Definition)
        .count();
    let (definitions, parameters) = program.parameters.split_at(definition_count);
    if definition_count != ability.token_definitions.len() {
        return Err(invalid());
    }
    let mut tokens = definitions.iter().zip(&ability.token_definitions);
    let (parameters, announced) = match parameters.split_last() {
        Some((ability, parameters)) if ability.value_type == ValueType::Ability => {
            (parameters, Some(*ability))
        }
        _ => (parameters, None),
    };
    let (bindings, mut operations) =
        invocation_bindings(program, None, parameters).ok_or_else(invalid)?;
    let targets = match (ability.targets.as_slice(), announced) {
        ([target], Some(announced)) => Some(
            movement::decode_announced_objects(&mut operations, announced, target.maximum)
                .ok_or_else(invalid)?,
        ),
        ([], None) if grant.is_none() => None,
        ([], Some(_)) if grant.is_some() => None,
        _ => return Err(invalid()),
    };
    let mut output = TokenBuilder::default();
    let mut receipts = Vec::new();
    let mut rendered_grant = false;
    while !matches!(operations, [Operation::Return]) {
        if let Some(register) = append_destroy(&mut output, catalog, &mut operations, bindings) {
            receipts.push(Receipt {
                register,
                verb: "destroyed",
            });
        } else if let Some(movement) =
            movement::decode(&mut operations, bindings.controller, targets, &receipts)
        {
            movement.append(&mut output, catalog, ability)?;
            receipts.push(Receipt {
                register: movement.result,
                verb: "moved",
            });
        } else if let Some((grant, announced)) = grant.zip(announced)
            && keyword::append(
                &mut output,
                catalog,
                &mut operations,
                &receipts,
                grant,
                announced,
            )?
        {
            rendered_grant = true;
        } else {
            append_consumer(
                &mut output,
                catalog,
                face,
                &mut operations,
                CountBindings {
                    receipts: &receipts,
                    ..bindings
                },
                &mut tokens,
            )?;
        }
        if !matches!(operations, [Operation::Return]) {
            output.text(" ");
        }
    }
    if receipts.is_empty() || tokens.next().is_some() || rendered_grant != grant.is_some() {
        return Err(invalid());
    }
    Ok(output.finish())
}

fn append_destroy(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    operations: &mut &[Operation],
    bindings: CountBindings<'_>,
) -> Option<Register> {
    let mut input = *operations;
    let (selection, objects) =
        draw_count_selection(&mut input, bindings.controller, bindings.source)?;
    let [
        Operation::ConstBool {
            out: regeneration,
            value,
        },
        Operation::ProposeEventWithResult {
            out,
            kind: ProposalKind::DestroyObjects,
            inputs,
        },
        rest @ ..,
    ] = input
    else {
        return None;
    };
    if inputs != &[objects, *regeneration] || out.value_type != ValueType::ObjectSet {
        return None;
    }
    output.text("Destroy all ");
    append_battlefield(output, catalog, &selection, None, None, true, false);
    output.text(".");
    if !*value {
        output.text(" They can't be regenerated.");
    }
    *operations = rest;
    Some(*out)
}

fn append_consumer<'a>(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    operations: &mut &[Operation],
    bindings: CountBindings<'_>,
    tokens: &mut impl Iterator<Item = (&'a Register, &'a crate::TokenDefId)>,
) -> Result<(), RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("counted movement result consumer");
    if let [
        Operation::ConstInt { out, value },
        Operation::ProposeEvent {
            kind: ProposalKind::Draw,
            inputs,
        },
        rest @ ..,
    ] = *operations
        && inputs.as_slice() == [bindings.controller, *out]
    {
        let count = u32::try_from(*value).map_err(|_| invalid())?;
        if count == 1 {
            output.text("Draw a card.");
        } else {
            output.text(format!("Draw {count} cards."));
        }
        *operations = rest;
        return Ok(());
    }
    let tapped = if let [Operation::ConstBool { out, value: true }, rest @ ..] = *operations {
        *operations = rest;
        Some(*out)
    } else {
        None
    };
    let kind = operations
        .iter()
        .find_map(|operation| match operation {
            Operation::ProposeEvent { kind, .. } => Some(*kind),
            _ => None,
        })
        .ok_or_else(invalid)?;
    if kind == ProposalKind::CreateToken {
        let (definition, token) = tokens.next().ok_or_else(invalid)?;
        let amount =
            decode_amount_proposal(catalog, operations, bindings, kind, |count, inputs| {
                let prefix = [*definition, bindings.controller, count];
                let trailing = tapped.as_slice();
                inputs.len() == prefix.len() + trailing.len()
                    && inputs[..prefix.len()] == prefix
                    && inputs[prefix.len()..] == *trailing
            })
            .ok_or_else(invalid)?;
        let token = catalog.token(*token).ok_or_else(invalid)?;
        if !append_token_creation_with_entry(
            output,
            catalog,
            face,
            TokenQuantity::AnnouncedX,
            token,
            tapped.is_some(),
            true,
        )? {
            return Err(invalid());
        }
        output.text(", where X is ");
        amount.append_total(output, catalog);
        output.text(".");
        return Ok(());
    }
    if tapped.is_some() {
        return Err(invalid());
    }
    let amount = decode_amount_proposal(catalog, operations, bindings, kind, |count, inputs| {
        inputs == [bindings.controller, count]
    })
    .ok_or_else(invalid)?;
    match kind {
        ProposalKind::Draw => {
            amount.append_draw(output, catalog, false);
            output.text(".");
        }
        ProposalKind::LifeChange => {
            output.text("You gain ");
            amount.append_life(output, catalog);
        }
        _ => return Err(invalid()),
    }
    Ok(())
}

pub(super) fn decode_count(
    operations: &mut &[Operation],
    bindings: CountBindings<'_>,
) -> Option<(CountedSet, Register)> {
    bindings
        .receipts
        .iter()
        .enumerate()
        .rev()
        .find_map(|(index, receipt)| {
            let earlier = (index + 1 < bindings.receipts.len()).then_some(index + 1);
            decode_receipt_count(operations, bindings, *receipt, earlier)
        })
}

fn decode_receipt_count(
    operations: &mut &[Operation],
    bindings: CountBindings<'_>,
    receipt: Receipt,
    earlier_instruction: Option<usize>,
) -> Option<(CountedSet, Register)> {
    let mut input = *operations;
    let (selection, objects) = result_selection(
        &mut input,
        receipt.register,
        bindings.controller,
        bindings.source,
    )?;
    let [
        Operation::Query {
            out,
            kind: QueryKind::ObjectSetSize,
            inputs,
        },
        rest @ ..,
    ] = input
    else {
        return None;
    };
    if inputs.as_slice() != [objects] || out.value_type != ValueType::Int {
        return None;
    }
    *operations = rest;
    Some((
        CountedSet {
            zone: CountedZone::Moved {
                selection,
                verb: receipt.verb,
                earlier_instruction,
            },
            names: None,
        },
        *out,
    ))
}
