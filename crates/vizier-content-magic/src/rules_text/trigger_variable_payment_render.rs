//! Both outcomes of an any-amount damage-prevention payment.
use super::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, ResolutionPaymentCost,
    ResolutionPaymentOutcome, RulesTextErrorKind, RulesTextToken, TokenBuilder, attached_subject,
    decoder, number, object_subject, trigger,
};
use vizier_rules::{Operation, Program, ProgramKind, ProposalKind, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let _trigger = trigger(ability)?;
    if ability.resolution_object_choice.is_some() {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "variable payment without an object choice",
        ));
    }
    let Some(payment) = &ability.resolution_payment else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "variable resolution payment",
        ));
    };
    if payment.cost != ResolutionPaymentCost::AnyAmount
        || payment.effect_on != ResolutionPaymentOutcome::Paid
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "any-amount payment reduces effect",
        ));
    }
    let amount = decoder(catalog, ability)?.damage_reduced_by_variable_payment()?;
    let alternate = payment
        .alternate_program
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "unpaid variable-payment damage",
        ))?;
    if payment.preparation_program.is_some() || unpaid_damage(alternate)? != amount {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "matching paid and unpaid damage",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("At the beginning of the upkeep of ");
    output.extend(attached_subject(catalog, face, false)?);
    output.text("'s controller, that player may pay any amount of mana. ");
    output.extend(object_subject(catalog, face, true));
    output.text(" deals ");
    output.token(number(amount));
    output.text(" damage to that player. Prevent X of that damage, where X is the amount of mana that player paid this way.");
    Ok(output.finish())
}

fn unpaid_damage(program: &Program) -> Result<i64, RulesTextErrorKind> {
    let [player] = program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "unpaid damage recipient",
        ));
    };
    let [
        Operation::ConstInt { out, value },
        Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "unconditional unpaid damage",
        ));
    };
    if program.kind != ProgramKind::TriggerResolution
        || player.value_type != ValueType::Player
        || inputs.as_slice() != [*player, *out]
        || !program.captures.is_empty()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "typed unpaid damage",
        ));
    }
    Ok(*value)
}
