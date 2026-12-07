pub(super) fn render_controller_damage_unless_payment(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "damage payment trigger",
        ))?;
    let payment = ability
        .resolution_payment
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape("damage payment"))?;
    let ResolutionPaymentCost::Fixed(cost) = payment.cost else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "fixed damage payment",
        ));
    };
    if payment.payer != TriggerPlayer::SubjectController
        || payment.effect_on != ResolutionPaymentOutcome::Declined
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "subject-controller damage payment",
        ));
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "damage payment resolution program",
        ))?;
    let decoder = ProgramDecoder::new(program)?;
    let [recipient, amount] = decoder.proposal(ProposalKind::Damage)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "subject-controller damage proposal",
        ));
    };
    if recipient.value_type != ValueType::Player {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "subject-controller damage recipient",
        ));
    }
    let mut output = TokenBuilder::default();
    let attached = match trigger.event {
        TriggerEventKind::PermanentTapped => {
            let context =
                append_simple_trigger_prefix(&mut output, catalog, face, ability, trigger)?;
            if !matches!(context, SimpleTriggerContext::AttachedTapped(_)) {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "attached damage payment prefix",
                ));
            }
            true
        }
        TriggerEventKind::SpellCast => {
            append_spell_cast_prefix(&mut output, catalog, trigger)?;
            false
        }
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "damage payment trigger event",
            ));
        }
    };
    output.text(", ");
    output.extend(object_subject(catalog, face, false));
    output.text(" deals ");
    output.token(number(decoder.number(*amount)?));
    output.text(" damage to ");
    if attached {
        output.text("that creature's controller unless that player pays ");
    } else {
        output.text("that player unless they pay ");
    }
    output.extend(mana_cost_tokens(catalog, cost)?);
    output.text(".");
    Ok(output.finish())
}

pub(super) fn render_each_player_damage_unless_payment(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "each-player damage trigger",
        ))?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "each-player damage resolution program",
        ))?;
    let decoder = ProgramDecoder::new(program)?;
    let [players, amount, colored_kind, generic_amount] =
        decoder.unique_action(ActionKind::DamageEachPlayerUnlessPlayerPays)?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "each-player damage action inputs",
        ));
    };
    decoder.require_selection(*players, SelectorKind::PlayersInTurnOrder)?;
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.controller_scope != TriggerControllerScope::SourceController
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "each-player upkeep selection",
        ));
    }
    let amount = decoder.integer(*amount)?;
    let generic = decoder.integer(*generic_amount)?;
    let kind = decoder.mana_kind(*colored_kind)?;
    if amount <= 0 || generic <= 0 || kind == ManaKind::Colorless {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "each-player damage cost values",
        ));
    }
    let generic = u32::try_from(generic)
        .map_err(|_| RulesTextErrorKind::InvalidProgramShape("each-player damage generic cost"))?;
    let mut output = TokenBuilder::default();
    let context = append_simple_trigger_prefix(&mut output, catalog, face, ability, trigger)?;
    if context != SimpleTriggerContext::ControllerUpkeep {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "each-player upkeep prefix",
        ));
    }
    output.text(", for each player, ");
    output.extend(object_subject(catalog, face, false));
    output.text(" deals ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Constant(amount),
        style: NumberStyle::Digits,
    }));
    output.text(" damage to that player unless they pay ");
    output.token(RulesTextToken::ManaSymbol(ManaSymbol::Kind(kind)));
    output.text(" or ");
    output.token(RulesTextToken::ManaSymbol(ManaSymbol::Generic(generic)));
    output.text(".");
    Ok(output.finish())
}
