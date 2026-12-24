//! Render chapter symbols and their effect from the chapter trigger and program.
use super::decode::ProgramDecoder;
use super::fragments::{TokenBuilder, number};
use super::token::{NumberStyle, RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, TriggerEventKind};
use vizier_rules::{ActionKind, Operation, ProposalKind, Register, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("Saga chapter");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let mut output = TokenBuilder::default();
    for (index, event) in std::iter::once(&trigger.event)
        .chain(&trigger.additional_events)
        .enumerate()
    {
        let TriggerEventKind::SagaChapter(chapter) = event else {
            return Err(invalid());
        };
        let symbol = chapter
            .checked_sub(1)
            .and_then(|index| {
                ["I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X"]
                    .get(index as usize)
                    .copied()
            })
            .ok_or_else(invalid)?;
        if index > 0 {
            output.text(", ");
        }
        output.text(symbol);
    }
    output.text(" — ");
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    if program.kind != vizier_rules::ProgramKind::TriggerResolution {
        return Err(invalid());
    }
    if program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::DrawThenDiscardChosen,
                ..
            }
        )
    }) {
        output.extend(super::numeric_render::render_draw_then_discard_chosen(
            catalog, face, ability,
        )?);
    } else if let Some(sentence) = transformed_return(program) {
        output.text(sentence);
    } else {
        let decoder = ProgramDecoder::new(program)?;
        if !program.operations.iter().all(|operation| {
            matches!(
                operation,
                Operation::ConstInt { .. }
                    | Operation::ProposeEvent {
                        kind: ProposalKind::Draw,
                        ..
                    }
                    | Operation::Return
            )
        }) {
            return Err(invalid());
        }
        let [player, count] = decoder.proposal(ProposalKind::Draw)? else {
            return Err(invalid());
        };
        if *player != Register::new(0, ValueType::Player) || program.parameters != [*player] {
            return Err(invalid());
        }
        let crate::NumberExpr::Constant(count) = decoder.number(*count)? else {
            return Err(invalid());
        };
        output.text("Draw ");
        if count == 1 {
            output.text("a card.");
        } else {
            output.token(number(count, NumberStyle::Word));
            output.text(" cards.");
        }
    }
    Ok(output.finish())
}

/// The whole source return, with the control the procedure tag states.
fn transformed_return(program: &vizier_rules::Program) -> Option<&'static str> {
    let source = Register::new(0, ValueType::Target);
    let procedure = Register::new(1, ValueType::Int);
    let [
        Operation::ConstInt { out, value },
        Operation::ApplyAction {
            kind: ActionKind::ManageLinkedExile,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    if *out != procedure || *inputs != [source, procedure] || program.parameters != [source] {
        return None;
    }
    match vizier_rules::LinkedExileProcedureKind::from_operand(*value)? {
        vizier_rules::LinkedExileProcedureKind::ExileAndReturnTransformed => Some(
            "Exile this Saga, then return it to the battlefield transformed under your control.",
        ),
        vizier_rules::LinkedExileProcedureKind::ExileAndReturnTransformedUnderOwner => Some(
            "Exile this Saga, then return it to the battlefield transformed under its owner's control.",
        ),
        vizier_rules::LinkedExileProcedureKind::RetainTarget
        | vizier_rules::LinkedExileProcedureKind::RetainTargetAndAurasUntilSourceLeavesOrUntaps
        | vizier_rules::LinkedExileProcedureKind::SacrificeSourceAndReturn
        | vizier_rules::LinkedExileProcedureKind::UntilSourceLeaves
        | vizier_rules::LinkedExileProcedureKind::ImprintTarget
        | vizier_rules::LinkedExileProcedureKind::WhileSourceRemains
        | vizier_rules::LinkedExileProcedureKind::ReturnChampion
        | vizier_rules::LinkedExileProcedureKind::ExileLinkedTarget
        | vizier_rules::LinkedExileProcedureKind::ReturnAtNextEndStep
        | vizier_rules::LinkedExileProcedureKind::ReturnDelayedGroup => None,
    }
}

pub(super) fn read_ahead(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<super::RulesTextBlock, RulesTextErrorKind> {
    let program = ability
        .programs
        .replacement
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "read ahead entry choice",
        ))?;
    let choice = crate::read_ahead::decode(program)
        .map_err(|_| RulesTextErrorKind::InvalidProgramShape("read ahead entry choice"))?
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "read ahead entry choice",
        ))?;
    if crate::read_ahead::choice(u32::try_from(choice.maximum).unwrap_or(0)) != Some(choice) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "bounded chapter choice",
        ));
    }
    Ok(super::RulesTextBlock {
        source: super::RulesTextBlockSource::Ability(ability.id),
        tokens: vec![RulesTextToken::Text("Read ahead".to_owned())],
    })
}

pub(super) fn roman(mut number: u32) -> String {
    let mut text = String::new();
    for (value, symbol) in [(10, "X"), (9, "IX"), (5, "V"), (4, "IV"), (1, "I")] {
        while number >= value {
            text.push_str(symbol);
            number -= value;
        }
    }
    text
}
