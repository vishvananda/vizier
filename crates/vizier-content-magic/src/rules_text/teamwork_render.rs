//! Render the cost-history branch from its typed program and ordinary decoders.
use super::decode::ProgramDecoder;
use super::fragments::{
    TokenBuilder, append_power_toughness_modifier, number, source_subject, target_phrase,
};
use super::token::{NumberStyle, RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilitySource, AbilityZone, DefinitionCatalog, TargetPredicate};
use vizier_rules::{Operation, Program, ProposalKind, QueryKind};

fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("teamwork cast-history branch")
}

fn amount(program: &Program, kind: ProposalKind) -> Result<i64, RulesTextErrorKind> {
    let inputs = program
        .operations
        .iter()
        .find_map(|operation| match operation {
            Operation::ProposeEvent {
                kind: actual,
                inputs,
            } if *actual == kind => Some(inputs),
            _ => None,
        })
        .ok_or_else(invalid)?;
    if inputs.len() != 2 {
        return Err(invalid());
    }
    ProgramDecoder::new(program)?.integer(inputs[1])
}

fn cards(out: &mut TokenBuilder, count: i64) {
    if count == 1 {
        out.text("a card");
    } else {
        out.token(number(count, NumberStyle::Word));
        out.text(" cards");
    }
}

fn program_with_body(program: &Program, operations: &[Operation]) -> Program {
    let mut result = program.clone();
    result.operations = operations.to_vec();
    result.operations.push(Operation::Return);
    result
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let id = ability.programs.resolution.ok_or_else(invalid)?;
    let program = catalog.program(id).ok_or_else(invalid)?;
    let index = program
        .operations
        .iter()
        .position(|operation| {
            matches!(
                operation,
                Operation::Query {
                    kind: QueryKind::SpellUsedTeamwork,
                    ..
                }
            )
        })
        .ok_or_else(invalid)?;
    let [
        Operation::Query {
            out: condition,
            inputs,
            ..
        },
        Operation::If {
            condition: tested,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = &program.operations[index..]
    else {
        return Err(invalid());
    };
    if condition != tested || !inputs.is_empty() {
        return Err(invalid());
    }
    let paid = program_with_body(program, then_operations);
    let mut out = TokenBuilder::default();
    if index == 0 {
        let unpaid = program_with_body(program, else_operations);
        let (draw, discard, only_drawn) =
            ProgramDecoder::new(&unpaid)?.draw_then_discard_chosen()?;
        if only_drawn || amount(&paid, ProposalKind::Draw)? != draw {
            return Err(invalid());
        }
        out.text("Draw ");
        cards(&mut out, draw);
        out.text(". Then discard ");
        cards(&mut out, discard);
        out.text(" unless this spell was cast using teamwork.");
        return Ok(out.finish());
    }
    if !else_operations.is_empty() {
        return Err(invalid());
    }
    let base = program_with_body(program, &program.operations[..index]);
    if let Some(target) = ability.targets.first()
        && let TargetPredicate::TeamworkConditionalManaValue { types, .. } = &target.predicate
    {
        if ProgramDecoder::new(&base)?.zone_move_target()? != AbilityZone::Exile {
            return Err(invalid());
        }
        let gain = amount(&paid, ProposalKind::LifeChange)?;
        let mut unrestricted = target.clone();
        unrestricted.predicate = TargetPredicate::PermanentTypes(types.clone());
        out.text("Exile target ");
        out.extend(target_phrase(catalog, target)?);
        out.text(". If this spell was cast using teamwork, instead exile target ");
        out.extend(target_phrase(catalog, &unrestricted)?);
        out.text(" and you gain ");
        out.token(number(gain, NumberStyle::Digits));
        out.text(" life.");
    } else if amount(&base, ProposalKind::Damage).is_ok() {
        out.extend(source_subject(catalog, face, ability, true));
        out.text(" deals ");
        out.token(number(
            amount(&base, ProposalKind::Damage)?,
            NumberStyle::Digits,
        ));
        out.text(" damage to target ");
        out.extend(target_phrase(
            catalog,
            ability.targets.first().ok_or_else(invalid)?,
        )?);
        out.text(". If this spell was cast using teamwork, it also deals ");
        out.token(number(
            amount(&paid, ProposalKind::Damage)?,
            NumberStyle::Digits,
        ));
        out.text(" damage to that creature's controller.");
    } else {
        let mut ordinary_catalog = catalog.clone();
        let mut plain = base;
        if let Some(Operation::ForEach {
            item, operations, ..
        }) = plain
            .operations
            .iter()
            .find(|operation| matches!(operation, Operation::ForEach { .. }))
        {
            let target = *item;
            let body = operations.clone();
            plain = program_with_body(&plain, &body);
            plain.parameters.insert(0, target);
        }
        ordinary_catalog.programs[id.index() as usize] = plain;
        let pump = super::decode_pump(&ordinary_catalog, ability)?;
        if pump.duration != vizier_rules::DurationKind::UntilEndOfTurn {
            return Err(invalid());
        }
        let [target] = ability.targets.as_slice() else {
            return Err(invalid());
        };
        if target.minimum != 1 || target.maximum != 2 {
            return Err(invalid());
        }
        out.text("One or two target creatures each get ");
        append_power_toughness_modifier(&mut out, pump.power, pump.toughness);
        out.text(" until end of turn.");
        out.text(" If this spell was cast using teamwork, draw ");
        cards(&mut out, amount(&paid, ProposalKind::Draw)?);
        out.text(".");
    }
    Ok(out.finish())
}
