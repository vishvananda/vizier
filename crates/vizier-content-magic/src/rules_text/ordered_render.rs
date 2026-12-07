use vizier_rules::{
    ActionKind, ActionSuspension, Operation, ProgramKind, ProposalKind, ScheduleBoundaryKind,
    SelectorKind, ValueType,
};

use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, ManaSymbol, NumberExpr,
    NumberVariable, StaticOperation, TargetPredicate, decode_static_operation,
};

use super::decode::ProgramDecoder;
use super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, effect_recipient,
};
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken, TermCase};

#[path = "ordered_render_cast_flash.rs"]
mod cast_flash;

pub(super) fn render_cast_flash(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if ability.kind != AbilityKind::Spell
        || !ability.targets.is_empty()
        || ability.activation.is_some()
        || ability.trigger.is_some()
        || !ability.additional_costs.is_empty()
        || !ability.programs.continuous.is_empty()
        || ability.mode_choice.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "spell-wide EOT Flash and draw",
        ));
    }
    cast_flash::render(ability, &resolution_decoder(catalog, ability)?)
}

pub(super) fn render_ordered(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let decoder = resolution_decoder(catalog, ability)?;
    if ability.kind == AbilityKind::Spell
        && ability.targets.is_empty()
        && ability.activation.is_none()
        && ability.trigger.is_none()
        && ability.programs.continuous.is_empty()
        && ability.mode_choice.is_none()
        && let Ok(tokens) = cast_flash::render(ability, &decoder)
    {
        return Ok(tokens);
    }
    // Embedded activated abilities can use the generic ordered-effect label.
    // Recognize only the complete canonical controller-draw program so a
    // compound effect is never rendered as though it were just a draw.
    if ability.activation.is_some()
        && ability.trigger.is_none()
        && ability.targets.is_empty()
        && ability.mode_choice.is_none()
        && ability.programs.continuous.is_empty()
        && decoder.program
            == &vizier_content_text::draw_program(
                vizier_content_text::IntegerOperand::Constant(1),
                None,
            )
    {
        return super::numeric_render::render_draw(catalog, face, ability, false);
    }
    if decoder.require_action(ActionKind::SetObjectTapped).is_ok()
        && decoder.counter_change().is_ok()
    {
        return super::ordered_object_effects_render::render(catalog, face, ability);
    }
    if decoder.move_hand_cards_to_library_in_chosen_order().is_ok() {
        return render_hand_cards_to_library_in_chosen_order(catalog, ability);
    }
    if decoder.repeated_opponent_graveyard_choice().is_ok() {
        return render_repeated_opponent_graveyard_choice(catalog, face, ability);
    }
    if decoder
        .require_action(ActionKind::DestroyTargetsThenDamageCreaturesAndPlayersByDestroyedCount)
        .is_ok()
    {
        return render_destroy_targets_damage(catalog, face, ability);
    }
    if decoder.damage_result_bounded_life_gain().is_ok() {
        return render_damage_and_bounded_life(catalog, face, ability);
    }
    if decoder
        .require_action(ActionKind::CreateDyingCreatureExileReplacement)
        .is_ok()
    {
        return render_damage_and_exile(catalog, face, ability);
    }
    if decoder
        .require_action_recursive(ActionKind::ChooseAndDestroyOneObject)
        .is_ok()
    {
        return render_flip_destroy(catalog, face, ability);
    }
    if ability.activation.is_some()
        && ability.trigger.is_none()
        && super::schedule_decode::spell_cast_schedule(decoder.program).is_some()
    {
        return super::schedule_captured_render::render(catalog, face, ability);
    }
    if !ability.programs.continuous.is_empty()
        && (decoder
            .require_action_recursive(ActionKind::ScheduleProgram)
            .is_ok()
            || decoder
                .require_action(ActionKind::CreateDelayedTriggeredAbility)
                .is_ok())
        || !ability.targets.is_empty()
            && decoder.require_action(ActionKind::CreateRuleEffect).is_ok()
            && decoder
                .require_action_recursive(ActionKind::ScheduleProgram)
                .is_ok()
    {
        return super::schedule_captured_render::render(catalog, face, ability);
    }
    if decoder
        .require_action(ActionKind::CreateObjectCombatDamagePrevention)
        .is_ok()
        && !decoder.has_source_only_combat_prevention_capture()
    {
        return render_untap_and_prevent_combat_damage(catalog, face, ability);
    }
    if decoder
        .require_action_recursive(ActionKind::ScheduleProgram)
        .is_ok()
        && ability.programs.continuous.is_empty()
        && ability.trigger.is_none()
    {
        if super::schedule_decode::captured_schedule(decoder.program).is_some() {
            return super::schedule_captured_render::render(catalog, face, ability);
        }
        if ability.kind == crate::AbilityKind::Spell && ability.targets.is_empty() {
            return super::schedule_object_set_render::render(catalog, ability);
        }
        return super::schedule_render::render_source_schedule(catalog, face, ability);
    }
    for renderer in [
        super::explore_target_render::render,
        super::action_render::render_regenerate,
        super::trigger_render::render_scheduled_trigger,
        super::misc_render::render_token_creation,
        super::numeric_render::render_target_and_controller_damage,
        super::numeric_render::render_multi_target_damage,
        super::numeric_render::render_mass_damage,
        super::numeric_render::render_damage,
    ] {
        if let Ok(tokens) = renderer(catalog, face, ability) {
            return Ok(tokens);
        }
    }
    Err(RulesTextErrorKind::InvalidProgramShape(
        "registered ordered effect structure",
    ))
}

fn render_hand_cards_to_library_in_chosen_order(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let decoder = resolution_decoder(catalog, ability)?;
    let count = decoder.move_hand_cards_to_library_in_chosen_order()?;
    let [target] = ability.targets.as_slice() else {
        return Err(invalid("one target player for ordered hand movement"));
    };
    if target.minimum != 1
        || target.maximum != 1
        || !target.distinct
        || target.chooser != crate::TargetChooser::AbilityController
        || target.predicate != TargetPredicate::Player
    {
        return Err(invalid("ordered hand movement target player"));
    }
    let mut output = TokenBuilder::default();
    output.text("Target ");
    output.extend(super::fragments::target_phrase(catalog, target)?);
    output.text(" chooses ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Constant(i64::from(count)),
        style: NumberStyle::Word,
    }));
    output.text(" cards from their hand and puts them on top of their library in any order.");
    Ok(output.finish())
}

fn render_repeated_opponent_graveyard_choice(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let decoder = resolution_decoder(catalog, ability)?;
    let mana_kind = decoder.repeated_opponent_graveyard_choice()?;
    let [target] = ability.targets.as_slice() else {
        return Err(invalid("one repeated-graveyard opponent target"));
    };
    if target.minimum != 1
        || target.maximum != 1
        || !target.distinct
        || target.chooser != crate::TargetChooser::AbilityController
        || target.predicate != crate::TargetPredicate::OpponentPlayer
    {
        return Err(invalid("repeated-graveyard opponent target"));
    }
    let mut output = TokenBuilder::default();
    output.text("Target opponent chooses a card in your graveyard. You may pay ");
    output.token(RulesTextToken::ManaSymbol(ManaSymbol::Kind(mana_kind)));
    output.text(". If you do, repeat this process except that opponent can't choose a card already chosen for ");
    output.token(RulesTextToken::CardName(face.card_name));
    output.text(". Then put the last chosen card into your hand.");
    Ok(output.finish())
}

pub(super) fn render_two_target_exile_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(invalid("two nonartifact creature targets"));
    };
    let creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .ok_or(invalid("creature card type"))?;
    let artifact = catalog
        .registries
        .card_types
        .id_for("Artifact")
        .ok_or(invalid("artifact card type"))?;
    let TargetPredicate::PermanentCharacteristics {
        required_types,
        required_supertypes: _,
        required_subtypes,
        required_keywords,
        required_colors,
        excluded_types,
        excluded_colors,
        excluded_supertypes,
        excluded_subtypes,
        excluded_keywords,
        controller: target_controller,
        owner,
        nontoken,
        attacking,
        exclude_source,
        comparisons,
        ..
    } = &target.predicate
    else {
        return Err(invalid("nonartifact creature target predicate"));
    };
    if required_types.as_slice() != [creature]
        || !required_subtypes.is_empty()
        || !required_keywords.is_empty()
        || !required_colors.is_empty()
        || excluded_types.as_slice() != [artifact]
        || !excluded_colors.is_empty()
        || !excluded_supertypes.is_empty()
        || !excluded_subtypes.is_empty()
        || !excluded_keywords.is_empty()
        || *target_controller != crate::TargetControllerRelation::Any
        || *owner != crate::TargetOwnerRelation::Any
        || *nontoken
        || attacking.is_some()
        || *exclude_source
        || !comparisons.is_empty()
        || target.minimum != 2
        || target.maximum != 2
        || !target.distinct
    {
        return Err(invalid("two distinct nonartifact creature targets"));
    }
    let decoder = resolution_decoder(catalog, ability)?;
    let [first_target, second_target, ability_parameter, controller] =
        decoder.program.parameters.as_slice()
    else {
        return Err(invalid("two-target exile parameters"));
    };
    if decoder.program.kind != ProgramKind::Resolution
        || !decoder.program.captures.is_empty()
        || first_target.value_type != ValueType::Target
        || second_target.value_type != ValueType::Target
        || ability_parameter.value_type != ValueType::Ability
        || controller.value_type != ValueType::Player
    {
        return Err(invalid("two-target exile program parameters"));
    }
    let [damage_recipient, damage_amount] = decoder.unique_proposal(ProposalKind::Damage)? else {
        return Err(invalid("controller damage proposal"));
    };
    if *damage_recipient != *controller
        || decoder.number(*damage_amount)? != NumberExpr::Constant(5)
    {
        return Err(invalid("fixed controller damage proposal"));
    }
    let has_exile_moves = decoder.program.operations.iter().any(|operation| {
        let Operation::Simultaneous {
            operations,
            maximum,
        } = operation
        else {
            return false;
        };
        *maximum == 2
            && matches!(
                operations.as_slice(),
                [Operation::ForEach {
                    maximum: 2,
                    operations,
                    ..
                }] if matches!(
                    operations.as_slice(),
                    [Operation::ProposeEvent {
                        kind: ProposalKind::ZoneMove,
                        inputs,
                    }] if inputs.len() == 3
                )
            )
    });
    if !has_exile_moves {
        return Err(invalid("simultaneous exile proposals"));
    }
    let mut output = TokenBuilder::default();
    output.text("Exile two target nonartifact creatures. ");
    output.token(RulesTextToken::CardName(face.card_name));
    output.text(" deals 5 damage to you.");
    Ok(output.finish())
}

pub(super) fn render_combat_target_payment(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if ability.kind != AbilityKind::Spell
        || ability.activation.is_some()
        || ability.trigger.is_some()
        || ability.variable_mana_requirement.is_some()
        || !ability
            .traits
            .contains(&crate::AbilityTrait::TargetsEqualChosenX)
    {
        return Err(invalid("combat target payment spell metadata"));
    }
    let [target] = ability.targets.as_slice() else {
        return Err(invalid("one combat target payment target group"));
    };
    if target.minimum != 0
        || !target.distinct
        || target.chooser != crate::TargetChooser::AbilityController
    {
        return Err(invalid("chosen-X combat target group"));
    }
    let creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .ok_or(invalid("creature card type"))?;
    let TargetPredicate::PermanentCharacteristics {
        required_types,
        required_supertypes: _,
        required_subtypes,
        required_keywords,
        required_colors,
        excluded_types,
        excluded_colors,
        excluded_supertypes,
        excluded_subtypes,
        excluded_keywords,
        controller,
        owner,
        nontoken,
        attacking,
        exclude_source,
        comparisons,
        ..
    } = &target.predicate
    else {
        return Err(invalid("attacking creature target"));
    };
    if required_types.as_slice() != [creature]
        || !required_subtypes.is_empty()
        || !required_keywords.is_empty()
        || !required_colors.is_empty()
        || !excluded_types.is_empty()
        || !excluded_colors.is_empty()
        || !excluded_supertypes.is_empty()
        || !excluded_subtypes.is_empty()
        || !excluded_keywords.is_empty()
        || *controller != crate::TargetControllerRelation::Any
        || *owner != crate::TargetOwnerRelation::Any
        || *nontoken
        || *attacking != Some(true)
        || *exclude_source
        || !comparisons.is_empty()
    {
        return Err(invalid("unrestricted attacking creature target"));
    }

    let decoder = resolution_decoder(catalog, ability)?;
    let [ability_parameter] = decoder.program.parameters.as_slice() else {
        return Err(invalid("combat target payment ability parameter"));
    };
    let [
        Operation::Select {
            out: targets,
            selector: SelectorKind::LegalTargets,
            inputs,
            maximum,
        },
        Operation::ConstInt {
            out: full_payment,
            value: full_amount,
        },
        Operation::ConstInt {
            out: partial_payment,
            value: partial_amount,
        },
        Operation::ConstBool {
            out: grant_first_strike,
            value: false,
        },
        Operation::ApplyAction {
            kind: ActionKind::CombatTargetPaymentChoice,
            inputs: action_inputs,
            continuation_slot: Some(0),
            item_bound,
        },
        Operation::Return,
    ] = decoder.program.operations.as_slice()
    else {
        return Err(invalid("combat target payment resolution program"));
    };
    let ActionSuspension::TypedContinuationWithCaptures(payment_captures) =
        ActionKind::CombatTargetPaymentChoice.contract().suspension
    else {
        return Err(invalid("combat target payment capture contract"));
    };
    if decoder.program.kind != ProgramKind::Resolution
        || decoder.program.captures.as_slice() != payment_captures
        || ability_parameter.value_type != ValueType::Ability
        || targets.value_type != ValueType::TargetSet
        || inputs.as_slice() != [*ability_parameter]
        || *maximum != target.maximum
        || action_inputs.as_slice()
            != [
                *ability_parameter,
                *targets,
                *full_payment,
                *partial_payment,
                *grant_first_strike,
            ]
        || *item_bound != target.maximum
        || *full_amount <= 0
        || *partial_amount <= 0
    {
        return Err(invalid("typed combat target payment selection"));
    }
    let full_payment = generic_payment(*full_amount)?;
    let partial_payment = generic_payment(*partial_amount)?;

    let boundary = ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::EndOfCombat);
    let (linked, _) = super::schedule_payload::linked_companion(catalog, ability, Some(boundary))
        .ok_or(invalid("end-of-combat destruction companion"))?;
    let linked_program = linked
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(invalid("end-of-combat destruction program"))?;
    ProgramDecoder::new(linked_program)?;
    let [subject] = linked_program.parameters.as_slice() else {
        return Err(invalid("delayed destruction target parameter"));
    };
    let [
        Operation::ConstBool {
            out: regeneration,
            value: true,
        },
        Operation::ApplyAction {
            kind: ActionKind::DestroyObject,
            inputs: destroy_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = linked_program.operations.as_slice()
    else {
        return Err(invalid("end-of-combat destruction program"));
    };
    if linked_program.kind != ProgramKind::TriggerResolution
        || subject.value_type != ValueType::Target
        || destroy_inputs.as_slice() != [*subject, *regeneration]
    {
        return Err(invalid("typed end-of-combat destruction"));
    }

    let mut output = TokenBuilder::default();
    output.text("Choose ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Variable(NumberVariable::ChosenX),
        style: NumberStyle::Digits,
    }));
    output.text(" target ");
    output.extend(super::fragments::target_phrase(catalog, target)?);
    output.text("s. For each of those creatures, its controller may pay ");
    output.token(RulesTextToken::ManaSymbol(partial_payment.clone()));
    output.text(" or ");
    output.token(RulesTextToken::ManaSymbol(full_payment));
    output.text(". If that player doesn't, destroy that creature at end of combat. If that player pays only ");
    output.token(RulesTextToken::ManaSymbol(partial_payment));
    output.text(", prevent all combat damage that would be dealt to and dealt by that creature this combat.");
    Ok(output.finish())
}

fn render_untap_and_prevent_combat_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_untap_and_prevent_combat_damage_with_pronoun(catalog, face, ability, "that creature")
}

pub(super) fn render_untap_and_prevent_combat_damage_it(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_untap_and_prevent_combat_damage_with_pronoun(catalog, face, ability, "it")
}

fn render_untap_and_prevent_combat_damage_with_pronoun(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    pronoun: &str,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let decoder = resolution_decoder(catalog, ability)?;
    decoder.require_action(ActionKind::SetObjectTapped)?;
    let [_] = decoder.unique_action(ActionKind::CreateObjectCombatDamagePrevention)? else {
        return Err(invalid("combat damage prevention target"));
    };
    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    output.text("Untap ");
    output.extend(effect_recipient(catalog, face, ability, false)?);
    output.text(". Prevent all combat damage that would be dealt to and dealt by ");
    output.text(pronoun);
    output.text(" this turn.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_source_combat_damage_prevention(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let decoder = resolution_decoder(catalog, ability)?;
    if !decoder.has_source_only_combat_prevention_capture() {
        return Err(invalid("source-only combat damage prevention marker"));
    }
    let [target] = ability.targets.as_slice() else {
        return Err(invalid("one attacking creature target"));
    };
    let [target_register] =
        decoder.unique_action(ActionKind::CreateObjectCombatDamagePrevention)?
    else {
        return Err(invalid("source combat damage prevention action"));
    };
    decoder.require_validated_target(*target_register)?;
    if !matches!(
        &target.predicate,
        TargetPredicate::PermanentTypes(types) if types.len() == 1
    ) && !matches!(
        &target.predicate,
        TargetPredicate::PermanentCharacteristics {
            required_types,
            ..
        } if required_types.len() == 1
    ) {
        return Err(invalid("creature target"));
    }
    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    output.text("Prevent all combat damage that would be dealt by target ");
    output.extend(super::fragments::target_phrase(catalog, target)?);
    output.text(" this turn.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_damage_and_regeneration_prohibition(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let decoder = resolution_decoder(catalog, ability)?;
    let (proposal_target, amount) =
        if let Some(operands) = crate::damage_regeneration_program::decode(decoder.program) {
            operands
        } else {
            let [target, amount] = decoder.unique_proposal(ProposalKind::Damage)? else {
                return Err(invalid("damage and regeneration prohibition proposal"));
            };
            if !has_regeneration_prohibition(catalog, ability) {
                return Err(invalid("regeneration prohibition contribution"));
            }
            (*target, *amount)
        };
    decoder.require_validated_target(proposal_target)?;
    let [target] = ability.targets.as_slice() else {
        return Err(invalid("one damage target"));
    };
    if !matches!(&target.predicate, TargetPredicate::Any) {
        return Err(invalid("any damage target"));
    }
    let mut output = TokenBuilder::default();
    output.token(RulesTextToken::CardName(face.card_name));
    output.text(" deals ");
    output.token(number(decoder.number(amount)?));
    output.text(
        " damage to any target. A creature dealt damage this way can't be regenerated this turn.",
    );
    Ok(output.finish())
}

fn has_regeneration_prohibition(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    ability.programs.continuous.iter().any(|program_id| {
        catalog
            .program(*program_id)
            .and_then(|program| decode_static_operation(program).ok())
            .is_some_and(|operation| matches!(operation, StaticOperation::CantBeRegenerated { .. }))
    })
}

fn render_destroy_targets_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    resolution_decoder(catalog, ability)?
        .require_action(ActionKind::DestroyTargetsThenDamageCreaturesAndPlayersByDestroyedCount)?;
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one variable subtype target group",
        ));
    };
    let TargetPredicate::PermanentSubtypes(subtypes) = &target.predicate else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "permanent subtype targets",
        ));
    };
    let [subtype] = subtypes.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one destroyed target subtype",
        ));
    };
    let mut output = TokenBuilder::default();
    output.text("Destroy X target ");
    output.token(RulesTextToken::Subtype(*subtype, TermCase::Canonical));
    output.text("s. ");
    output.token(RulesTextToken::CardName(face.card_name));
    output.text(" deals damage to each creature and each player equal to the number of ");
    output.token(RulesTextToken::Subtype(*subtype, TermCase::Canonical));
    output.text("s put into a graveyard this way.");
    Ok(output.finish())
}

fn render_damage_and_bounded_life(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let decoder = resolution_decoder(catalog, ability)?;
    decoder.damage_result_bounded_life_gain()?;
    let spent_bound = ability.variable_mana_life_gain_bound;
    let Some(kinds) = ability
        .variable_mana_requirement
        .and_then(super::vocabulary::mana_kind_set_name)
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "variable mana kind restriction",
        ));
    };
    let mut output = TokenBuilder::default();
    output.text("Spend only ");
    output.text(&kinds);
    output.text(" mana on X.\n");
    output.token(RulesTextToken::CardName(face.card_name));
    output.text(" deals X damage to any target. You gain life equal to the damage dealt, but not ");
    match spent_bound {
        None => output.text("more life than the "),
        Some(spent) => {
            output.text("more than the amount of ");
            output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Kind(spent)));
            output.text(" spent on X, the ");
        }
    }
    output.text(
        "player's life total before the damage was dealt, the planeswalker's loyalty before the damage was dealt, or the creature's toughness.",
    );
    Ok(output.finish())
}

pub(super) fn render_damage_and_exile(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let decoder = resolution_decoder(catalog, ability)?;
    decoder.require_action(ActionKind::CreateDyingCreatureExileReplacement)?;
    let [_, amount] = decoder.unique_proposal(ProposalKind::Damage)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "damage followed by exile replacement",
        ));
    };
    let mut output = TokenBuilder::default();
    super::fragments::append_spell_additional_costs(catalog, &mut output, ability)?;
    output.token(RulesTextToken::CardName(face.card_name));
    output.text(" deals ");
    output.token(number(decoder.number(*amount)?));
    if matches!(ability.targets.as_slice(), [target] if matches!(&target.predicate,
        TargetPredicate::PermanentTypes(types) if types.len() == 1
            && catalog.registries.card_types.id_for("Creature") == types.first().copied()))
    {
        output.text(
            " damage to target creature. If that creature would die this turn, exile it instead.",
        );
    } else {
        output.text(" damage to any target. If it's a creature, it can't be regenerated this turn, and if it would die this turn, exile it instead.");
    }
    Ok(output.finish())
}

fn render_flip_destroy(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    resolution_decoder(catalog, ability)?
        .require_action_recursive(ActionKind::ChooseAndDestroyOneObject)?;
    let activation = activation(ability)?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("If this artifact is on the battlefield, flip it onto the battlefield from a height of at least one foot. If this artifact turns over completely at least once during the flip, destroy all nontoken permanents it touches. Then destroy this artifact.");
    output.extend(activation_suffix(catalog, face, activation));
    Ok(output.finish())
}

fn resolution_decoder<'a>(
    catalog: &'a DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<ProgramDecoder<'a>, RulesTextErrorKind> {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "ordered resolution program",
        ))?;
    ProgramDecoder::new(program)
}

fn activation(
    ability: &AbilityDefinition,
) -> Result<&crate::ActivationDefinition, RulesTextErrorKind> {
    ability
        .activation
        .as_deref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "ordered activated ability",
        ))
}

fn number(expression: NumberExpr) -> RulesTextToken {
    RulesTextToken::Number(NumberToken {
        expression,
        style: NumberStyle::Digits,
    })
}

/// Reads one generic mana amount the program carries as a constant.
fn generic_payment(amount: i64) -> Result<ManaSymbol, RulesTextErrorKind> {
    u32::try_from(amount)
        .map(ManaSymbol::Generic)
        .map_err(|_| invalid("bounded generic payment"))
}

fn invalid(contract: &'static str) -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape(contract)
}
