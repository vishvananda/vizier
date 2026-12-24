pub(super) fn render_observed_spell_copy(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("observed spell copy");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let program = resolution_program(catalog, ability)?;
    if trigger.event != TriggerEventKind::SpellCast
        || !trigger.captures.is_empty()
        || !(crate::casualty::is_copy_program(program)
            || crate::casualty::is_same_targets_copy_program(program))
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    append_spell_cast_prefix(&mut output, catalog, trigger)?;
    output.text(
        if crate::casualty::is_optional_observed_copy(ability, program) {
            ", you may copy it."
        } else {
            ", copy it."
        },
    );
    if crate::casualty::is_copy_program(program) {
        output.text(" You may choose new targets for the copy.");
    }
    Ok(output.finish())
}

pub(super) fn render_counter_observed_spell(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("counter observed spell");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let program = resolution_program(catalog, ability)?;
    if trigger.event != TriggerEventKind::SpellCast
        || !trigger.captures.is_empty()
        || !ability.targets.is_empty()
        || !matches!(
            (program.parameters.as_slice(), program.operations.as_slice()),
            ([observed], [
                Operation::AsTarget { out, input },
                Operation::ApplyAction { kind: ActionKind::CounterStackObject, inputs, .. },
                Operation::Return,
            ]) if observed.value_type == ValueType::Object && input == observed && inputs.as_slice() == [*out]
        )
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    append_spell_cast_prefix(&mut output, catalog, trigger)?;
    output.text(", counter that spell.");
    Ok(output.finish())
}

pub(super) fn render_spell_cast_optional_chosen_discard(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "chosen-discard trigger definition",
        ))?;
    if trigger.event != TriggerEventKind::SpellCast
        || trigger.controller_scope != TriggerControllerScope::OpponentOfSourceController
        || trigger.subject != TriggerSubject::Any
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.object_filter.is_none()
        || ability.resolution_sacrifice.is_some()
        || ability.resolution_object_choice.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "opponent spell chosen-discard trigger",
        ));
    }
    let payment =
        ability
            .resolution_payment
            .as_ref()
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "chosen-discard payment",
            ))?;
    let ResolutionPaymentCost::Fixed(cost) = payment.cost else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "chosen-discard fixed payment",
        ));
    };
    if payment.payer != TriggerPlayer::AbilityController
        || payment.effect_on != ResolutionPaymentOutcome::Paid
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "chosen-discard payment outcome",
        ));
    }
    let program = resolution_program(catalog, ability)?;
    let [observed, chooser] = program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "chosen-discard parameters",
        ));
    };
    let [
        Operation::Query {
            out: player,
            kind: QueryKind::Controller,
            inputs,
        },
        Operation::ApplyAction {
            kind: ActionKind::DiscardChosen,
            inputs: action_inputs,
            continuation_slot: Some(0),
            ..
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "chosen-discard operations",
        ));
    };
    if observed.value_type != ValueType::Object
        || chooser.value_type != ValueType::Player
        || inputs.as_slice() != [*observed]
        || action_inputs.as_slice() != [*player, *chooser]
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "chosen-discard operands",
        ));
    }
    let mut output = TokenBuilder::default();
    append_spell_cast_prefix(&mut output, catalog, trigger)?;
    output.text(", you may pay ");
    output.extend(mana_cost_tokens(catalog, cost)?);
    output.text(". If you do, look at that player's hand and choose a card from it. The player discards that card.");
    Ok(output.finish())
}

pub(super) fn render_spell_cast_optional_draw(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "draw trigger definition",
        ))?;
    if trigger.event != TriggerEventKind::SpellCast
        || !matches!(
            trigger.controller_scope,
            TriggerControllerScope::SourceController
                | TriggerControllerScope::OpponentOfSourceController
        )
        || trigger.subject != TriggerSubject::Any
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.object_filter.is_none()
        || ability.resolution_sacrifice.is_some()
        || ability.resolution_object_choice.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "controller or opponent spell draw trigger",
        ));
    }
    let payment = ability
        .resolution_payment
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape("draw payment"))?;
    let ResolutionPaymentCost::Fixed(cost) = payment.cost else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "draw fixed payment",
        ));
    };
    if payment.payer != TriggerPlayer::AbilityController
        || payment.effect_on != ResolutionPaymentOutcome::Paid
        || decode_effect(catalog, ability)? != ResolutionEffect::Draw(NumberExpr::Constant(1))
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "draw payment outcome",
        ));
    }
    let mut output = TokenBuilder::default();
    append_spell_cast_prefix(&mut output, catalog, trigger)?;
    output.text(", you may pay ");
    output.extend(mana_cost_tokens(catalog, cost)?);
    output.text(
        if trigger.controller_scope == TriggerControllerScope::SourceController {
            ". If you do, draw a card."
        } else {
            ". If you do, you draw a card."
        },
    );
    Ok(output.finish())
}

fn append_effect(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    effect: ResolutionEffect,
    include_period: bool,
    source_was_just_named: bool,
) -> Result<(), RulesTextErrorKind> {
    match effect {
        ResolutionEffect::GainLife(amount) => {
            output.text("you gain ");
            output.token(number(amount));
            output.text(" life");
        }
        ResolutionEffect::Damage(amount) => {
            if source_was_just_named {
                output.text("it");
            } else {
                output.extend(object_subject(catalog, face, false));
            }
            output.text(" deals ");
            output.token(number(amount));
            output.text(" damage to you");
        }
        ResolutionEffect::Draw(amount) => {
            output.text("draw ");
            if amount == NumberExpr::Constant(1) {
                output.text("a card");
            } else {
                output.token(number(amount));
                output.text(" cards");
            }
        }
        ResolutionEffect::SacrificeSource => {
            output.text("sacrifice ");
            output.extend(object_subject(catalog, face, false));
        }
        ResolutionEffect::Untap => {
            output.text("untap ");
            if ability.traits.contains(&AbilityTrait::UsesAttachedObject) {
                output.text("the creature");
            } else {
                output.extend(object_subject(catalog, face, false));
            }
        }
        ResolutionEffect::UntapTarget => {
            output.text("untap ");
            output.extend(effect_recipient(catalog, face, ability, false)?);
        }
    }
    if include_period {
        output.text(".");
    }
    Ok(())
}

fn decode_effect(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<ResolutionEffect, RulesTextErrorKind> {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "optional-payment resolution program",
        ))?;
    let decoder = ProgramDecoder::new(program)?;
    if program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                ..
            }
        )
    }) {
        let [_, amount] = decoder.proposal(ProposalKind::LifeChange)? else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "life-gain proposal",
            ));
        };
        return Ok(ResolutionEffect::GainLife(decoder.number(*amount)?));
    }
    if program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                ..
            }
        )
    }) {
        let [_, amount] = decoder.proposal(ProposalKind::Damage)? else {
            return Err(RulesTextErrorKind::InvalidProgramShape("damage proposal"));
        };
        return Ok(ResolutionEffect::Damage(decoder.number(*amount)?));
    }
    if program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                ..
            }
        )
    }) {
        let [_, amount] = decoder.proposal(ProposalKind::Draw)? else {
            return Err(RulesTextErrorKind::InvalidProgramShape("draw proposal"));
        };
        return Ok(ResolutionEffect::Draw(decoder.number(*amount)?));
    }
    if decoder.sacrificed_target().is_ok() {
        return Ok(ResolutionEffect::SacrificeSource);
    }
    if decoder.set_object_tapped()? {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "untap optional-payment effect",
        ));
    }
    Ok(if ability.targets.is_empty() {
        ResolutionEffect::Untap
    } else {
        ResolutionEffect::UntapTarget
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ResolutionEffect {
    GainLife(NumberExpr),
    Damage(NumberExpr),
    Draw(NumberExpr),
    SacrificeSource,
    Untap,
    UntapTarget,
}

pub(super) fn render_spell_cast_may_draw_unless_paid(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("opponent cast unless-paid draw");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let qualified = matches!(
        trigger.observation_condition,
        Some(crate::TriggerObservationCondition::QualifiedSpellCastOrdinal { .. })
    );
    if trigger.event != TriggerEventKind::SpellCast
        || trigger.controller_scope != TriggerControllerScope::OpponentOfSourceController
        || trigger.subject != TriggerSubject::Any
        || trigger.source_tap_condition != SourceTapCondition::Any
        || (!qualified
            && !matches!(
                trigger.object_filter,
                Some(TargetPredicate::Spell | TargetPredicate::SpellNoncreature)
            ))
        || ability.resolution_sacrifice.is_some()
        || ability.resolution_object_choice.is_some()
    {
        return Err(invalid());
    }
    let payment = ability.resolution_payment.as_ref().ok_or_else(invalid)?;
    if payment.payer != TriggerPlayer::SubjectController
        || payment.effect_on != ResolutionPaymentOutcome::Declined
    {
        return Err(invalid());
    }
    let program = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
    let optional = program.optional_draw() == Ok(1);
    if !optional
        && decode_effect(catalog, ability)? != ResolutionEffect::Draw(NumberExpr::Constant(1))
    {
        return Err(invalid());
    }

    let mut output = TokenBuilder::default();
    append_spell_cast_prefix(&mut output, catalog, trigger)?;
    output.text(if optional {
        ", you may draw a card unless that player pays "
    } else {
        ", draw a card unless that player pays "
    });
    match payment.cost {
        ResolutionPaymentCost::Fixed(cost) => {
            output.extend(mana_cost_tokens(catalog, cost)?);
            output.text(".");
        }
        ResolutionPaymentCost::DynamicGeneric(crate::ResolutionNumberExpression::SourcePower) => {
            output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Variable));
            output.text(", where X is this creature's power.");
        }
        _ => return Err(invalid()),
    }
    Ok(output.finish())
}
