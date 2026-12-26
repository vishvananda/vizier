use vizier_rules::{
    ActionKind, CaptureKind, IterationAuthority, Operation, Program, ProgramKind, ProposalKind,
    QueryKind, RegionKind, ScheduleBoundaryKind, SelectorKind, ValueType,
};

use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, BasicLandType, DefinitionCatalog, NumberExpr,
    NumberVariable, PermanentType, TargetComparison, TargetNumericValue, TargetObjectRole,
    TargetPredicate,
};

use super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, append_card_type_list,
    append_spell_additional_costs, target_phrase,
};
use super::token::{
    NumberStyle, NumberToken, PlayerReference, RulesTextErrorKind, RulesTextToken, TermCase,
};

pub(super) fn render_top_library_card_face_down(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let Some(activation) = &ability.activation else {
        return invalid("face-down top-card activation");
    };
    if ability.kind != AbilityKind::Activated
        || !ability.targets.is_empty()
        || !matches!(
            ability.additional_costs.as_slice(),
            [crate::AdditionalCostDefinition::PayLife(_)]
        )
        || ability.resolution_payment.is_some()
        || !ability.resolution_objects.is_empty()
        || activation.mana_cost.is_some_and(|cost| {
            catalog
                .cost(cost)
                .is_none_or(|definition| !definition.symbols.is_empty())
        })
        || activation.taps_source
        || activation.source_disposition != crate::ActivationSourceDisposition::None
        || activation.source_counter_cost.is_some()
    {
        return invalid("face-down top-card ability shape");
    }
    validate_top_library_card_face_down_program(resolution_program(catalog, ability)?)?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Exile the top card of your library face down. Put that card into your hand at the beginning of your next end step.");
    output.extend(activation_suffix(catalog, face, activation));
    Ok(output.finish())
}

pub(super) fn validate_top_library_card_face_down_program(
    program: &Program,
) -> Result<(), RulesTextErrorKind> {
    let [ability, controller] = program.parameters.as_slice() else {
        return invalid("top-card ability and controller parameters");
    };
    let [capture] = program.captures.as_slice() else {
        return invalid("top-card scheduled capture");
    };
    if program.kind != ProgramKind::Resolution
        || ability.value_type != ValueType::Ability
        || controller.value_type != ValueType::Player
        || capture.tag != 0
        || capture.kind != CaptureKind::SourceAtCreation
        || capture.value_type != ValueType::Object
    {
        return invalid("typed top-card scheduled program");
    }
    let [
        Operation::ResolveRegion {
            out: library,
            kind: RegionKind::Library,
            owner: Some(library_owner),
        },
        Operation::ResolveRegion {
            out: exile,
            kind: RegionKind::Exile,
            owner: None,
        },
        Operation::ConstInt { out: one, value: 1 },
        Operation::Select {
            out: objects,
            selector: SelectorKind::TopObjectsInRegion,
            inputs: select_inputs,
            maximum: 1,
        },
        Operation::ForEach {
            collection,
            item,
            maximum: 1,
            authority: IterationAuthority::FiniteCollection,
            operations: nested,
        },
        Operation::ConstScheduleBoundary {
            out: boundary,
            value: boundary_value,
        },
        Operation::ApplyAction {
            kind: ActionKind::ScheduleProgram,
            inputs: schedule_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return invalid("top-card scheduled resolution program");
    };
    if *library_owner != *controller
        || select_inputs.as_slice() != [*library, *one]
        || *collection != *objects
    {
        return invalid("top-card library selection operands");
    }
    let [
        Operation::Capture {
            capture_tag,
            value: captured,
        },
        Operation::AsTarget {
            out: target,
            input: target_input,
        },
        Operation::ConstBool {
            out: face_down,
            value: true,
        },
        Operation::ApplyAction {
            kind: ActionKind::MoveAttachedObject,
            inputs: exile_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
    ] = nested.as_slice()
    else {
        return invalid("top-card face-down movement");
    };
    if *capture_tag != 0
        || *captured != *item
        || *target_input != *item
        || exile_inputs.as_slice() != [*target, *exile, *controller, *face_down]
    {
        return invalid("top-card face-down movement operands");
    }
    if *boundary_value != ScheduleBoundaryKind::controller(vizier_rules::ScheduleStep::End)
        || schedule_inputs.as_slice() != [*ability, *boundary]
    {
        return invalid("top-card next end step operands");
    }
    Ok(())
}

pub(super) fn render_activated_controller_mill(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = RulesTextErrorKind::InvalidProgramShape("untargeted mill activation");
    let activation = ability.activation.as_ref().ok_or(invalid.clone())?;
    if !ability.targets.is_empty() {
        return Err(invalid);
    }
    let count = super::mill_decode::controller_mill_count(resolution_program(catalog, ability)?)?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Mill ");
    append_card_count(&mut output, i64::from(count));
    output.text(".");
    output.extend(activation_suffix(catalog, face, activation));
    Ok(output.finish())
}

pub(super) fn render_mill_target_player(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one mill player target",
        ));
    };
    if target.predicate != TargetPredicate::Player {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "mill player target",
        ));
    }
    let program = resolution_program(catalog, ability)?;
    if let Some(count) = super::object_count_render::decode_mill(catalog, program) {
        let mut output = TokenBuilder::default();
        if let Some(trigger) = &ability.trigger {
            super::trigger_render::append_simple_trigger_prefix(
                &mut output,
                catalog,
                face,
                ability,
                trigger,
            )?;
            output.text(", target player mills ");
        } else {
            if ability.activation.is_some() {
                output.extend(ability_activation_prefix(catalog, face, ability)?);
            }
            output.text("Target player mills ");
        }
        count.append_total(&mut output, catalog);
        output.text(".");
        if let Some(activation) = &ability.activation {
            output.extend(activation_suffix(catalog, face, activation));
        }
        return Ok(output.finish());
    }
    if let Ok(tokens) = super::mill_variable_render::render(catalog, face, ability) {
        return Ok(tokens);
    }
    let count = decode_mill_target_player(program)?;
    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    append_mill_target(
        &mut output,
        count,
        PlayerReference::TargetPlayer,
        TermCase::Capitalized,
    );
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_entry_mill_all_then_even_creature(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = RulesTextErrorKind::InvalidProgramShape("source entry mill and creature arrival");
    let trigger = ability.trigger.as_deref().ok_or(invalid.clone())?;
    if ability.kind != AbilityKind::Triggered || !ability.targets.is_empty() {
        return Err(invalid);
    }
    let program = resolution_program(catalog, ability)?;
    let count = vizier_rules::milled_creature_action::decode(program).ok_or(invalid.clone())?;
    let mut output = TokenBuilder::default();
    if super::trigger_render::append_simple_trigger_prefix(
        &mut output,
        catalog,
        face,
        ability,
        trigger,
    )? != super::trigger_render::SimpleTriggerContext::SourceEnters
    {
        return Err(invalid);
    }
    let cards = if count == 1 {
        "a card".to_owned()
    } else {
        let number = super::vocabulary::cardinal_word(i64::from(count))
            .map_or_else(|| count.to_string(), str::to_owned);
        format!("{number} cards")
    };
    output.text(format!(", each player mills {cards}. Put a creature card with an even mana value from among the milled cards onto the battlefield under your control."));
    Ok(output.finish())
}

pub(super) fn render_entry_mill_target_player(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = RulesTextErrorKind::InvalidProgramShape("source entry with one mill target");
    let [target] = ability.targets.as_slice() else {
        return Err(invalid);
    };
    let trigger = ability.trigger.as_deref().ok_or(invalid.clone())?;
    let target_reference = match target.predicate {
        TargetPredicate::Player => PlayerReference::TargetPlayer,
        TargetPredicate::OpponentPlayer => PlayerReference::TargetOpponent,
        _ => return Err(invalid),
    };
    if ability.kind != AbilityKind::Triggered || target.minimum != 1 || target.maximum != 1 {
        return Err(invalid);
    }
    let program = resolution_program(catalog, ability)?;
    let count = decode_mill_target_player(program)?;
    let mut output = TokenBuilder::default();
    if super::trigger_render::append_simple_trigger_prefix(
        &mut output,
        catalog,
        face,
        ability,
        trigger,
    )? != super::trigger_render::SimpleTriggerContext::SourceEnters
    {
        return Err(invalid);
    }
    output.text(", ");
    append_mill_target(&mut output, count, target_reference, TermCase::Lowercase);
    Ok(output.finish())
}

fn append_mill_target(
    output: &mut TokenBuilder,
    count: i64,
    target: PlayerReference,
    case: TermCase,
) {
    output.token(RulesTextToken::PlayerReference(target, case));
    output.text(" mills ");
    append_card_count(output, count);
    output.text(".");
}

pub(super) fn render_destroy_then_mana_value_life(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one destroyed object target",
        ));
    };
    let regeneration_allowed =
        decode_destroy_then_mana_value_life(resolution_program(catalog, ability)?)?;
    let target_tokens = target_phrase(catalog, target)?;
    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    output.text("Destroy target ");
    output.extend(target_tokens.clone());
    output.text(".");
    if !regeneration_allowed {
        output.text(" It can't be regenerated.");
    }
    output.text(" That ");
    output.extend(target_tokens);
    output.text("'s controller gains life equal to its mana value.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_destroy_then_gain_life(
    catalog: &DefinitionCatalog,
    _: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target_group] = ability.targets.as_slice() else {
        return invalid("one destroyed object target");
    };
    let program = resolution_program(catalog, ability)?;
    let [target, controller, ability_parameter] = program.parameters.as_slice() else {
        return invalid("destroyed target and spell controller");
    };
    let [
        Operation::ValidateTarget {
            target: validated,
            target_spec: 1,
        },
        Operation::ConstBool {
            out: regeneration,
            value: regeneration_allowed,
        },
        Operation::ApplyAction {
            kind: ActionKind::DestroyObject,
            inputs: destruction,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::ConstInt {
            out: amount,
            value: gain,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::LifeChange,
            inputs: changes,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return invalid("ordered destruction and fixed life gain");
    };
    if ability.kind != AbilityKind::Spell
        || target_group.minimum != 1
        || target_group.maximum != 1
        || !target_group.distinct
        || program.kind != ProgramKind::Resolution
        || !program.captures.is_empty()
        || target.value_type != ValueType::Target
        || controller.value_type != ValueType::Player
        || ability_parameter.value_type != ValueType::Ability
        || validated != target
        || destruction.as_slice() != [*target, *regeneration]
        || changes.as_slice() != [*controller, *amount]
        || *gain <= 0
    {
        return invalid("one validated destruction followed by controller life gain");
    }
    let mut output = TokenBuilder::default();
    append_spell_additional_costs(catalog, &mut output, ability)?;
    output.text("Destroy target ");
    output.extend(target_phrase(catalog, target_group)?);
    output.text(".");
    if !regeneration_allowed {
        output.text(" It can't be regenerated.");
    }
    output.text(" You gain ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Constant(*gain),
        style: NumberStyle::Digits,
    }));
    output.text(" life.");
    Ok(output.finish())
}

pub(super) fn render_destroy_then_target_controller_loss(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return invalid("one destroyed object target");
    };
    let (regeneration_allowed, amount) =
        decode_destroy_then_target_controller_loss(resolution_program(catalog, ability)?)?;
    let mut output = TokenBuilder::default();
    append_spell_additional_costs(catalog, &mut output, ability)?;
    output.text("Destroy target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(".");
    if !regeneration_allowed {
        output.text(" It can't be regenerated.");
    }
    output.text(" Its controller loses ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Constant(amount),
        style: NumberStyle::Digits,
    }));
    output.text(" life.");
    Ok(output.finish())
}

pub(super) fn render_destroy_then_damage_target_controller(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one numeric destroyed object target",
        ));
    };
    let TargetPredicate::ObjectNumericComparison(comparison) = &target.predicate else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "numeric destroyed object predicate",
        ));
    };
    let [card_type] = comparison.required_types.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one destroyed permanent type",
        ));
    };
    if comparison.role != TargetObjectRole::Permanent
        || comparison.value != TargetNumericValue::ManaValue
        || comparison.comparison != TargetComparison::Equal
        || comparison.operand != NumberExpr::Variable(NumberVariable::ChosenX)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "chosen-X permanent mana-value target",
        ));
    }
    let regeneration_allowed =
        decode_destroy_then_damage_target_controller(resolution_program(catalog, ability)?)?;
    let mut output = TokenBuilder::default();
    output.text("Destroy target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(".");
    if !regeneration_allowed {
        output.text(" It can't be regenerated.");
    }
    let name = face.card_name;
    output.text(" ");
    output.token(RulesTextToken::CardName(name));
    output.text(" deals ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Variable(NumberVariable::ChosenX),
        style: NumberStyle::Digits,
    }));
    output.text(" damage to that ");
    output.token(RulesTextToken::CardType(*card_type, TermCase::Lowercase));
    output.text("'s controller.");
    Ok(output.finish())
}

pub(super) fn render_destroy_then_damage_target_controller_by_mana_value(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one destroyed object target",
        ));
    };
    let target_tokens = target_phrase(catalog, target)?;
    decode_destroy_then_damage_target_controller_by_mana_value(resolution_program(
        catalog, ability,
    )?)?;
    let mut output = TokenBuilder::default();
    output.text("Destroy target ");
    output.extend(target_tokens.clone());
    output.text(". It can't be regenerated. ");
    output.token(RulesTextToken::CardName(face.card_name));
    output.text(" deals damage equal to that ");
    output.extend(target_tokens.clone());
    output.text("'s mana value to the ");
    output.extend(target_tokens);
    output.text("'s controller.");
    Ok(output.finish())
}

pub(super) fn render_destroy_all_then_damage_controllers_unless_paid(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let (land_types, damage, payment) = decode_destroy_all_then_damage_controllers_unless_paid(
        resolution_program(catalog, ability)?,
    )?;
    let mut output = TokenBuilder::default();
    output.text("Destroy all ");
    for (index, land_type) in land_types.iter().enumerate() {
        if index != 0 {
            output.text(if land_types.len() == 2 {
                " and "
            } else {
                ", and "
            });
        }
        let subtype = catalog
            .registries
            .subtypes
            .id_for(land_type.oracle_name())
            .ok_or(RulesTextErrorKind::MissingSemanticToken(
                super::SemanticTokenKind::Subtype,
            ))?;
        output.token(RulesTextToken::Subtype(subtype, TermCase::Canonical));
        if !land_type.oracle_name().ends_with('s') {
            output.text("s");
        }
    }
    output.text(". For each land destroyed this way, ");
    output.token(RulesTextToken::CardName(face.card_name));
    output.text(" deals ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Constant(damage),
        style: NumberStyle::Digits,
    }));
    output.text(" damage to that land's controller unless they pay ");
    output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Generic(
        u32::try_from(payment).map_err(|_| RulesTextErrorKind::InvalidProgramShape("payment"))?,
    )));
    output.text(".");
    Ok(output.finish())
}

pub(super) fn render_destroy_lands_unless_any_player_pays_life(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let life =
        decode_destroy_lands_unless_any_player_pays_life(resolution_program(catalog, ability)?)?;
    let mut output = TokenBuilder::default();
    output.text("For each land, destroy that land unless any player pays ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Constant(life),
        style: NumberStyle::Digits,
    }));
    output.text(" life.");
    let _ = face;
    Ok(output.finish())
}

pub(super) fn render_move_owned_object_set(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one owning-player target",
        ));
    };
    if target.predicate != TargetPredicate::Player {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "owning-player target",
        ));
    }
    let types = decode_move_owned_object_set(resolution_program(catalog, ability)?)?;
    let type_ids = types
        .into_iter()
        .map(|value| permanent_card_type(catalog, value))
        .collect::<Result<Vec<_>, _>>()?;
    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    output.text("Return all ");
    let mut type_tokens = TokenBuilder::default();
    append_card_type_list(&mut type_tokens, &type_ids, "and");
    output.extend(pluralize_card_types(type_tokens.finish()));
    output.text(" target player owns to their hand.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_exile_target_player_graveyard(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one graveyard-player target",
        ));
    };
    if target.predicate != TargetPredicate::Player {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "graveyard-player target",
        ));
    }
    decode_exile_target_player_graveyard(resolution_program(catalog, ability)?)?;
    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    output.text("Exile target player's graveyard.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

fn decode_exile_target_player_graveyard(program: &Program) -> Result<(), RulesTextErrorKind> {
    let [player] = program.parameters.as_slice() else {
        return invalid("one graveyard-player parameter");
    };
    if player.value_type != ValueType::Player || !validates_target(program, *player) {
        return invalid("validated graveyard player");
    }
    let graveyard = resolved_region(program, RegionKind::Graveyard, Some(*player))?;
    let objects = program
        .operations
        .iter()
        .find_map(|operation| match operation {
            Operation::Select {
                out,
                selector: SelectorKind::ObjectsInRegion,
                inputs,
                maximum,
            } if inputs.as_slice() == [graveyard]
                && *maximum == vizier_rules::MAXIMUM_BOUNDED_ITEMS =>
            {
                Some(*out)
            }
            _ => None,
        })
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "target player's graveyard object set",
        ))?;
    let exile = resolved_region(program, RegionKind::Exile, None)?;
    if !moves_collection_to_region(
        program,
        objects,
        exile,
        *player,
        vizier_rules::MAXIMUM_BOUNDED_ITEMS,
    ) {
        return invalid("simultaneous graveyard exile moves");
    }
    Ok(())
}

pub(super) fn decode_mill_target_player(program: &Program) -> Result<i64, RulesTextErrorKind> {
    let [player, extra @ ..] = program.parameters.as_slice() else {
        return invalid("one mill player parameter");
    };
    if !extra.is_empty() && !matches!(extra, [ability] if ability.value_type == ValueType::Ability)
    {
        return invalid("scheduled mill player parameter");
    }
    if player.value_type != ValueType::Player || !validates_target(program, *player) {
        return invalid("validated mill player");
    }
    let library = resolved_region(program, RegionKind::Library, Some(*player))?;
    let graveyard = resolved_region(program, RegionKind::Graveyard, Some(*player))?;
    let (cards, count_register, maximum) = program
        .operations
        .iter()
        .find_map(|operation| match operation {
            Operation::Select {
                out,
                selector: SelectorKind::TopObjectsInRegion,
                inputs,
                maximum,
            } if matches!(inputs.as_slice(), [from, _, miller] if *from == library && *miller == *player) => {
                Some((*out, inputs[1], *maximum))
            }
            _ => None,
        })
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "top cards of target library",
        ))?;
    let count = constant_int(program, count_register)?;
    if count <= 0 || maximum != vizier_rules::MAXIMUM_BOUNDED_ITEMS {
        return invalid("positive mill count");
    }
    if !moves_collection_to_region(program, cards, graveyard, *player, maximum) {
        return invalid("simultaneous mill zone moves");
    }
    Ok(count)
}

fn decode_destroy_then_mana_value_life(program: &Program) -> Result<bool, RulesTextErrorKind> {
    let [target] = program.parameters.as_slice() else {
        return invalid("one destroyed object parameter");
    };
    if target.value_type != ValueType::Target || !validates_target(program, *target) {
        return invalid("validated destroyed object");
    }
    let [destroyed, regeneration] = unique_action(program, ActionKind::DestroyObject)? else {
        return invalid("destroyed object and regeneration flag");
    };
    if *destroyed != *target {
        return invalid("destroyed target object");
    }
    let controller = unique_query(program, QueryKind::TargetController, *target)?;
    let mana_value = unique_query(program, QueryKind::TargetManaValue, *target)?;
    let [life_player, life_amount] = unique_proposal(program, ProposalKind::LifeChange)? else {
        return invalid("mana-value life-change proposal");
    };
    if *life_player != controller || *life_amount != mana_value {
        return invalid("target controller gains target mana value");
    }
    constant_bool(program, *regeneration)
}

fn decode_destroy_then_target_controller_loss(
    program: &Program,
) -> Result<(bool, i64), RulesTextErrorKind> {
    let [target] = program.parameters.as_slice() else {
        return invalid("one destroyed target parameter");
    };
    if target.value_type != ValueType::Target || !validates_target(program, *target) {
        return invalid("validated destroyed target");
    }
    let [destroyed, regeneration] = unique_action(program, ActionKind::DestroyObject)? else {
        return invalid("destroyed object and regeneration flag");
    };
    let controller = unique_query(program, QueryKind::TargetController, *target)?;
    let [player, delta] = unique_proposal(program, ProposalKind::LifeChange)? else {
        return invalid("target-controller life change");
    };
    if destroyed != target || *player != controller {
        return invalid("life loss by the destroyed target's controller");
    }
    let loss = constant_int(program, *delta)?
        .checked_neg()
        .filter(|amount| *amount > 0)
        .ok_or(RulesTextErrorKind::InvalidProgramShape("fixed life loss"))?;
    Ok((constant_bool(program, *regeneration)?, loss))
}

fn decode_destroy_then_damage_target_controller(
    program: &Program,
) -> Result<bool, RulesTextErrorKind> {
    let [target, amount] = program.parameters.as_slice() else {
        return invalid("destroyed target and chosen-X parameters");
    };
    if target.value_type != ValueType::Target
        || amount.value_type != ValueType::Int
        || !validates_target(program, *target)
    {
        return invalid("validated destroyed target and chosen-X amount");
    }
    let [destroyed, regeneration] = unique_action(program, ActionKind::DestroyObject)? else {
        return invalid("destroyed object and regeneration flag");
    };
    if *destroyed != *target {
        return invalid("destroyed target object");
    }
    let controller = unique_query(program, QueryKind::TargetController, *target)?;
    let [damage_player, damage_amount] = unique_proposal(program, ProposalKind::Damage)? else {
        return invalid("target-controller damage proposal");
    };
    if *damage_player != controller || *damage_amount != *amount {
        return invalid("chosen-X damage to target controller");
    }
    constant_bool(program, *regeneration)
}

fn decode_destroy_then_damage_target_controller_by_mana_value(
    program: &Program,
) -> Result<(), RulesTextErrorKind> {
    let [target] = program.parameters.as_slice() else {
        return invalid("one destroyed target parameter");
    };
    if target.value_type != ValueType::Target || !validates_target(program, *target) {
        return invalid("validated destroyed target");
    }
    let [destroyed, regeneration] = unique_action(program, ActionKind::DestroyObject)? else {
        return invalid("destroyed object and regeneration flag");
    };
    if *destroyed != *target {
        return invalid("destroyed target object");
    }
    let controller = unique_query(program, QueryKind::TargetController, *target)?;
    let mana_value = unique_query(program, QueryKind::TargetManaValue, *target)?;
    let [damage_player, damage_amount] = unique_proposal(program, ProposalKind::Damage)? else {
        return invalid("target-controller damage proposal");
    };
    if *damage_player != controller || *damage_amount != mana_value {
        return invalid("target controller damage equal to target mana value");
    }
    if constant_bool(program, *regeneration)? {
        Err(RulesTextErrorKind::InvalidProgramShape(
            "nonregenerable destruction",
        ))
    } else {
        Ok(())
    }
}

/// Reads the destroyed basic land types, the damage and the generic payment
/// from the typed destruction-payment action's operands.
fn decode_destroy_all_then_damage_controllers_unless_paid(
    program: &Program,
) -> Result<(Vec<BasicLandType>, i64, i64), RulesTextErrorKind> {
    if !program.parameters.is_empty() || program.kind != vizier_rules::ProgramKind::Resolution {
        return invalid("unparameterized destruction payment program");
    }
    let [objects, regeneration, damage, payment] =
        unique_action(program, ActionKind::PayOrTakeDamageForDestroyedObjects)?
    else {
        return invalid("destruction payment action operands");
    };
    let damage = constant_int(program, *damage)?;
    let payment = constant_int(program, *payment)?;
    // This sentence names no regeneration clause, so the lands may regenerate.
    if !constant_bool(program, *regeneration)? || damage <= 0 || payment <= 0 {
        return invalid("destruction payment action operands");
    }
    let (region, mask) = program
        .operations
        .iter()
        .find_map(|operation| match operation {
            Operation::Select {
                out,
                selector: SelectorKind::ObjectsInRegionByBasicLandType,
                inputs,
                ..
            } if *out == *objects && inputs.len() == 2 => Some((inputs[0], inputs[1])),
            _ => None,
        })
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "basic-land destruction selection",
        ))?;
    if !program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ResolveRegion {
                out,
                kind: RegionKind::Battlefield,
                owner: None,
            } if *out == region
        )
    }) {
        return invalid("battlefield destruction selection");
    }
    let mask = u8::try_from(constant_int(program, mask)?)
        .map_err(|_| RulesTextErrorKind::InvalidProgramShape("basic-land mask"))?;
    let land_types = BasicLandType::ALL
        .into_iter()
        .filter(|land_type| mask & land_type.runtime_bit() != 0)
        .collect::<Vec<_>>();
    let known_mask = BasicLandType::ALL
        .into_iter()
        .fold(0_u8, |known, land_type| known | land_type.runtime_bit());
    if land_types.is_empty() || mask & !known_mask != 0 {
        return invalid("registered basic-land mask");
    }
    Ok((land_types, damage, payment))
}

fn decode_destroy_lands_unless_any_player_pays_life(
    program: &Program,
) -> Result<i64, RulesTextErrorKind> {
    if !program.parameters.is_empty() || program.kind != ProgramKind::Resolution {
        return invalid("unparameterized land destruction payment program");
    }
    let [objects, regeneration, payer, mana, life] =
        unique_action(program, ActionKind::DestructionPayment)?
    else {
        return invalid("land destruction payment action operands");
    };
    if !constant_bool(program, *regeneration)? {
        return invalid("land destruction regeneration flag");
    }
    if constant_int(program, *payer)? != 2 || constant_int(program, *mana)? != 0 {
        return invalid("land destruction payment mode");
    }
    let life = constant_int(program, *life)?;
    if life <= 0 {
        return invalid("positive land destruction life payment");
    }
    let (region, mask) = program
        .operations
        .iter()
        .find_map(|operation| match operation {
            Operation::Select {
                out,
                selector: SelectorKind::ObjectsInRegionByCardType,
                inputs,
                ..
            } if *out == *objects && inputs.len() == 2 => Some((inputs[0], inputs[1])),
            _ => None,
        })
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "land destruction selection",
        ))?;
    if !program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ResolveRegion {
                out,
                kind: RegionKind::Battlefield,
                owner: None,
            } if *out == region
        )
    }) {
        return invalid("battlefield land destruction selection");
    }
    if constant_int(program, mask)? != i64::from(PermanentType::Land.runtime_bit()) {
        return invalid("land card-type mask");
    }
    Ok(life)
}

fn decode_move_owned_object_set(
    program: &Program,
) -> Result<Vec<PermanentType>, RulesTextErrorKind> {
    let [player] = program.parameters.as_slice() else {
        return invalid("one object-owner parameter");
    };
    if player.value_type != ValueType::Player || !validates_target(program, *player) {
        return invalid("validated object owner");
    }
    let battlefield = resolved_region(program, RegionKind::Battlefield, None)?;
    let hand = resolved_region(program, RegionKind::Hand, Some(*player))?;
    let (typed_objects, mask_register) = program
        .operations
        .iter()
        .find_map(|operation| match operation {
            Operation::Select {
                out,
                selector: SelectorKind::ObjectsInRegionByCardType,
                inputs,
                ..
            } if inputs.len() == 2 && inputs[0] == battlefield => Some((*out, inputs[1])),
            _ => None,
        })
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "battlefield card-type object set",
        ))?;
    let owned_objects = program
        .operations
        .iter()
        .find_map(|operation| match operation {
            Operation::Select {
                out,
                selector: SelectorKind::ObjectsInSetOwnedByPlayer,
                inputs,
                ..
            } if inputs.as_slice() == [typed_objects, *player] => Some(*out),
            _ => None,
        })
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "objects owned by target player",
        ))?;
    if !moves_collection_to_region(
        program,
        owned_objects,
        hand,
        *player,
        vizier_rules::MAXIMUM_BOUNDED_ITEMS,
    ) {
        return invalid("simultaneous owned-object hand moves");
    }
    let mask = u8::try_from(constant_int(program, mask_register)?)
        .map_err(|_| RulesTextErrorKind::InvalidProgramShape("permanent-type mask"))?;
    let types = PermanentType::ALL
        .into_iter()
        .filter(|value| mask & value.runtime_bit() != 0)
        .collect::<Vec<_>>();
    let known_mask = PermanentType::ALL
        .into_iter()
        .fold(0_u8, |known, value| known | value.runtime_bit());
    if types.is_empty() || mask & !known_mask != 0 {
        return invalid("registered permanent-type mask");
    }
    Ok(types)
}

fn moves_collection_to_region(
    program: &Program,
    collection: vizier_rules::Register,
    destination: vizier_rules::Register,
    player: vizier_rules::Register,
    maximum: u16,
) -> bool {
    program.operations.iter().any(|operation| {
        let Operation::Simultaneous {
            maximum: simultaneous_maximum,
            operations,
        } = operation
        else {
            return false;
        };
        let [
            Operation::ForEach {
                collection: actual_collection,
                maximum: foreach_maximum,
                operations,
                ..
            },
        ] = operations.as_slice()
        else {
            return false;
        };
        let [
            Operation::AsTarget { out: target, .. },
            Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                inputs,
            },
        ] = operations.as_slice()
        else {
            return false;
        };
        *simultaneous_maximum == maximum
            && *foreach_maximum == maximum
            && *actual_collection == collection
            && inputs.as_slice() == [*target, destination, player]
    })
}

fn validates_target(program: &Program, target: vizier_rules::Register) -> bool {
    program.operations.iter().any(
        |operation| matches!(operation, Operation::ValidateTarget { target: value, .. } if *value == target),
    )
}

fn resolved_region(
    program: &Program,
    kind: RegionKind,
    owner: Option<vizier_rules::Register>,
) -> Result<vizier_rules::Register, RulesTextErrorKind> {
    let mut regions = program.operations.iter().filter_map(|operation| {
        if let Operation::ResolveRegion {
            out,
            kind: actual_kind,
            owner: actual_owner,
        } = operation
            && *actual_kind == kind
            && *actual_owner == owner
        {
            Some(*out)
        } else {
            None
        }
    });
    let region = regions
        .next()
        .ok_or(RulesTextErrorKind::InvalidProgramShape("resolved region"))?;
    if regions.next().is_some() {
        return invalid("one resolved region");
    }
    Ok(region)
}

fn unique_query(
    program: &Program,
    kind: vizier_rules::QueryKind,
    input: vizier_rules::Register,
) -> Result<vizier_rules::Register, RulesTextErrorKind> {
    let mut values = program.operations.iter().filter_map(|operation| {
        if let Operation::Query {
            out,
            kind: actual_kind,
            inputs,
        } = operation
            && *actual_kind == kind
            && inputs.as_slice() == [input]
        {
            Some(*out)
        } else {
            None
        }
    });
    let value = values
        .next()
        .ok_or(RulesTextErrorKind::InvalidProgramShape("typed state query"))?;
    if values.next().is_some() {
        return invalid("one typed state query");
    }
    Ok(value)
}

fn unique_action(
    program: &Program,
    kind: ActionKind,
) -> Result<&[vizier_rules::Register], RulesTextErrorKind> {
    let mut actions = program.operations.iter().filter_map(|operation| {
        if let Operation::ApplyAction {
            kind: actual_kind,
            inputs,
            ..
        } = operation
            && *actual_kind == kind
        {
            Some(inputs.as_slice())
        } else {
            None
        }
    });
    let inputs = actions
        .next()
        .ok_or(RulesTextErrorKind::InvalidProgramShape("typed action"))?;
    if actions.next().is_some() {
        return invalid("one typed action");
    }
    Ok(inputs)
}

fn unique_proposal(
    program: &Program,
    kind: ProposalKind,
) -> Result<&[vizier_rules::Register], RulesTextErrorKind> {
    let mut proposals = program.operations.iter().filter_map(|operation| {
        if let Operation::ProposeEvent {
            kind: actual_kind,
            inputs,
        } = operation
            && *actual_kind == kind
        {
            Some(inputs.as_slice())
        } else {
            None
        }
    });
    let inputs = proposals
        .next()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "typed event proposal",
        ))?;
    if proposals.next().is_some() {
        return invalid("one typed event proposal");
    }
    Ok(inputs)
}

fn constant_int(
    program: &Program,
    register: vizier_rules::Register,
) -> Result<i64, RulesTextErrorKind> {
    program
        .operations
        .iter()
        .find_map(|operation| match operation {
            Operation::ConstInt { out, value } if *out == register => Some(*value),
            _ => None,
        })
        .ok_or(RulesTextErrorKind::InvalidProgramShape("constant integer"))
}

fn constant_bool(
    program: &Program,
    register: vizier_rules::Register,
) -> Result<bool, RulesTextErrorKind> {
    program
        .operations
        .iter()
        .find_map(|operation| match operation {
            Operation::ConstBool { out, value } if *out == register => Some(*value),
            _ => None,
        })
        .ok_or(RulesTextErrorKind::InvalidProgramShape("constant boolean"))
}

fn permanent_card_type(
    catalog: &DefinitionCatalog,
    permanent_type: PermanentType,
) -> Result<crate::CardTypeId, RulesTextErrorKind> {
    catalog
        .registries
        .card_types
        .id_for(permanent_type.oracle_name())
        .ok_or(RulesTextErrorKind::MissingSemanticToken(
            super::SemanticTokenKind::CardType,
        ))
}

fn pluralize_card_types(tokens: Vec<RulesTextToken>) -> Vec<RulesTextToken> {
    let mut result = Vec::with_capacity(tokens.len().saturating_mul(2));
    for token in tokens {
        let is_card_type = matches!(token, RulesTextToken::CardType(_, TermCase::Lowercase));
        result.push(token);
        if is_card_type {
            result.push(RulesTextToken::Text("s".to_owned()));
        }
    }
    result
}

pub(super) fn append_card_count(output: &mut TokenBuilder, count: i64) {
    if count == 1 {
        output.text("a card");
    } else {
        output.token(RulesTextToken::Number(NumberToken {
            expression: NumberExpr::Constant(count),
            style: NumberStyle::Word,
        }));
        output.text(" cards");
    }
}

fn resolution_program<'a>(
    catalog: &'a DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<&'a Program, RulesTextErrorKind> {
    ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "zone resolution program",
        ))
}

fn invalid<T>(shape: &'static str) -> Result<T, RulesTextErrorKind> {
    Err(RulesTextErrorKind::InvalidProgramShape(shape))
}
