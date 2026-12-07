pub(super) fn render_optional_life_payment_trigger(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if ability.resolution_object_choice.is_some() {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "optional life payment without an object choice",
        ));
    }
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "trigger definition",
        ))?;
    let payment =
        ability
            .resolution_payment
            .as_ref()
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "resolution life payment",
            ))?;
    let crate::ResolutionPaymentCost::Life { amount } = payment.cost else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "life optional payment",
        ));
    };
    if payment.payer != TriggerPlayer::AbilityController
        || payment.effect_on != ResolutionPaymentOutcome::Declined
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "controller life payment",
        ));
    }
    let effect = decode_effect(catalog, ability)?;
    let mut output = TokenBuilder::default();
    output.extend(trigger_prefix(catalog, face, ability, trigger)?);
    output.text(", ");
    append_effect(&mut output, catalog, face, ability, effect, false, false)?;
    output.text(" unless you pay ");
    output.token(number(NumberExpr::Constant(i64::from(amount))));
    output.text(" life.");
    Ok(output.finish())
}

