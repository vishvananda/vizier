use vizier_rules::{
    CaptureKind, CaptureSpec, Operation, Program, ProgramKind, ProposalKind, QueryKind, Register,
    ValueType,
};

use crate::{AbilityDefinition, AbilitySource, AbilityTrait, DefinitionCatalog};

use super::fragments::{TokenBuilder, effect_recipient};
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
            "attached-creature death toughness life and draw trigger",
        ))?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "attached-creature death toughness life and draw resolution",
        ))?;
    if trigger.event != crate::TriggerEventKind::ZoneChange
        || trigger.from_zone != Some(crate::AbilityZone::Battlefield)
        || trigger.to_zone != Some(crate::AbilityZone::Graveyard)
        || trigger.subject != crate::TriggerSubject::AttachedObject
        || !ability.traits.contains(&AbilityTrait::UsesAttachedObject)
        || !is_toughness_life_draw_program(program)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached-creature death toughness life and draw trigger",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("When ");
    output.extend(effect_recipient(catalog, face, ability, false)?);
    output.text(" dies, you gain X life and draw X cards, where X is its toughness.");
    Ok(output.finish())
}

fn is_toughness_life_draw_program(program: &Program) -> bool {
    let controller = Register::new(0, ValueType::Player);
    let subject = Register::new(1, ValueType::Object);
    let toughness = Register::new(2, ValueType::Int);
    let zero = Register::new(3, ValueType::Int);
    let amount = Register::new(4, ValueType::Int);
    if program.kind != ProgramKind::TriggerResolution
        || program.parameters != [controller, subject]
        || program.captures
            != [CaptureSpec {
                tag: 0,
                kind: CaptureKind::ControllerAtCreation,
                value_type: ValueType::Player,
            }]
    {
        return false;
    }
    matches!(
        program.operations.as_slice(),
        [
            Operation::Capture { capture_tag: 0, value: captured_controller },
            Operation::Query {
                out: query_out,
                kind: QueryKind::ObjectToughness,
                inputs: query_inputs,
            },
            Operation::ConstInt {
                out: zero_out,
                value: 0,
            },
            Operation::CheckedSubtractFloorZero {
                out: amount_out,
                left,
                right,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: life_inputs,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                inputs: draw_inputs,
            },
            Operation::Return,
        ] if *captured_controller == controller
            && *query_out == toughness
            && query_inputs == &[subject]
            && *zero_out == zero
            && *amount_out == amount
            && *left == toughness
            && *right == zero
            && life_inputs == &[controller, amount]
            && draw_inputs == &[controller, amount]
    )
}
