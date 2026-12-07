use vizier_rules::{ActionKind, Operation, ProposalKind, ValueType};

use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, ResolutionPaymentCost,
    ResolutionPaymentOutcome, TargetPredicate, TriggerPlayer,
};

use super::decode::ProgramDecoder;
use super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, object_subject, target_phrase,
};
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};

pub(super) fn render_target_and_source_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one target-and-source damage target",
        ));
    };
    let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
    let [source, parameter] = decoder.program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "target-and-source damage parameters",
        ));
    };
    if source.value_type != ValueType::Object || parameter.value_type != ValueType::Target {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "target-and-source damage parameter types",
        ));
    }
    decoder.require_validated_target(*parameter)?;
    let source_target = decoder
        .program
        .operations
        .iter()
        .find_map(|operation| match operation {
            Operation::AsTarget { out, input } if input == source => Some(*out),
            _ => None,
        })
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "source damage target conversion",
        ))?;
    let proposals = decoder
        .program
        .operations
        .iter()
        .filter_map(|operation| match operation {
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs,
            } => Some(inputs.as_slice()),
            _ => None,
        })
        .collect::<Vec<_>>();
    let [
        [target_recipient, target_amount],
        [source_recipient, source_amount],
    ] = proposals.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "target-and-source damage proposals",
        ));
    };
    if *target_recipient != *parameter || *source_recipient != source_target {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "target-and-source damage recipients",
        ));
    }
    let target_amount = decoder.number(*target_amount)?;
    let source_amount = decoder.number(*source_amount)?;
    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    append_damage_source(&mut output, catalog, face, ability);
    output.text(" deals ");
    output.token(number(target_amount));
    output.text(" damage to ");
    if !matches!(target.predicate, TargetPredicate::Any) {
        output.text("target ");
    }
    output.extend(target_phrase(catalog, target)?);
    output.text(" and ");
    output.token(number(source_amount));
    output.text(" damage to itself.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_target_pay_life_or_random_hand_exchange(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "random-hand exchange target",
        ));
    };
    if target.predicate != TargetPredicate::OpponentPlayer
        || target.minimum != 1
        || target.maximum != 1
        || !target.distinct
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one target opponent",
        ));
    }
    let activation = ability
        .activation
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "random-hand exchange activation",
        ))?;
    if !activation.taps_source || !activation.source_disposition.is_sacrifice() {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "random-hand exchange sacrifice activation",
        ));
    }
    let payment =
        ability
            .resolution_payment
            .as_ref()
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "random-hand exchange life payment",
            ))?;
    if payment.cost != (ResolutionPaymentCost::Life { amount: 10 })
        || payment.payer != (TriggerPlayer::TargetPlayer { target_group: 1 })
        || payment.effect_on != ResolutionPaymentOutcome::Paid
        || payment.preparation_program.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "random-hand exchange payment stage",
        ));
    }
    let alternate = payment
        .alternate_program
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "random-hand exchange alternate program",
        ))?;
    let decoder = ProgramDecoder::new(alternate)?;
    let [player_value, mode_value] = decoder.unique_action(ActionKind::RandomHandProcedure)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "random-hand exchange action",
        ));
    };
    let [player_parameter] = alternate.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "random-hand exchange parameters",
        ));
    };
    if player_parameter.value_type != ValueType::Player
        || player_value != player_parameter
        || vizier_rules::RandomHandProcedureKind::from_operand(decoder.integer(*mode_value)?)
            != Some(vizier_rules::RandomHandProcedureKind::RevealRandomCardAndExchangeOwnership)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "random-hand exchange mode",
        ));
    }
    decoder.require_validated_target(*player_parameter)?;
    let mut output = TokenBuilder::default();
    output.text("Remove this card from your deck before playing if you're not playing for ante.\n");
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Target opponent may pay ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: crate::NumberExpr::Constant(10),
        style: NumberStyle::Digits,
    }));
    output.text(" life. If that player doesn't, they reveal a card at random from their hand. Exchange ownership of the revealed card and ");
    output.token(RulesTextToken::CardName(face.card_name));
    output.text(". Put the revealed card into your hand and ");
    output.token(RulesTextToken::CardName(face.card_name));
    output.text(
        " from anywhere into that player's graveyard. This change in ownership is permanent.",
    );
    Ok(output.finish())
}

fn append_damage_source(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) {
    if ability.kind == crate::AbilityKind::Spell {
        output.token(RulesTextToken::CardName(face.card_name));
    } else if ability.activation.as_ref().is_some_and(|activation| {
        activation.source_counter_cost.is_some() || activation.source_disposition.is_sacrifice()
    }) {
        output.text("It");
    } else {
        output.extend(object_subject(catalog, face, true));
    }
}

fn number(expression: crate::NumberExpr) -> RulesTextToken {
    RulesTextToken::Number(NumberToken {
        expression,
        style: NumberStyle::Digits,
    })
}

fn resolution_program<'a>(
    catalog: &'a DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<&'a vizier_rules::Program, RulesTextErrorKind> {
    ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "registered resolution program",
        ))
}
