use vizier_rules::{ActionKind, DurationKind, ValueType};

use crate::{
    AbilityDefinition, AbilitySource, AbilityZone, AdditionalCostDefinition, BasicLandType,
    CardTypeChangeMode, DefinitionCatalog, StaticOperation, TargetPredicate, TriggerEventKind,
    TriggerStep, decode_static_operation,
};

use super::decode::ProgramDecoder;
use super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, object_subject,
    object_subject_card_type, target_phrase,
};
use super::token::{
    NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken, SemanticTokenKind, TermCase,
};

pub(super) fn render_complex(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    mechanic: &str,
    include_reminder: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    match mechanic {
        "keyword.station" => {
            super::station_render::render(catalog, face, ability, include_reminder)
        }
        "continuous.crew" => super::crew_render::render(catalog, ability),
        "cost.sacrifice_permanent_and_mana.add_mana_value" => {
            render_sacrifice_for_mana(catalog, ability)
        }
        "cost.object_mana_value_combination" => {
            render_sacrifice_for_mana_combination(catalog, ability)
        }
        "copy.upkeep_recopy_with_exceptions" => render_upkeep_copy(catalog, face, ability),
        "continuous.selected_characteristic_change" => {
            super::selected_characteristic_change_render::render(catalog, face, ability)
        }
        "continuous.change_characteristics"
        | "continuous.temporary_self_animation"
        | "continuous.change_card_types" => render_animation(catalog, face, ability),
        "continuous.object_set_animation" => {
            super::object_set_animation_render::render(catalog, face, ability)
        }
        "continuous.grant_keyword_and_delayed_destroy"
        | "continuous.grant_keyword_and_delayed_sacrifice"
        | "continuous.target_pump_keyword_and_mutual_sacrifice"
        | "continuous.grant_keyword_and_delayed_source_destroy_on_target_death"
        | "continuous.target_pump_and_delayed_sacrifice"
        | "continuous.target_pump_and_delayed_source_sacrifice"
        | "continuous.grant_keyword_and_delayed_target_destroy_on_source_leaves"
        | "continuous.grant_flying_and_delayed_random_sacrifice" => {
            super::schedule_captured_render::render(catalog, face, ability)
        }
        "continuous.target_toughness_conditional_pump_eot" => {
            render_target_toughness_conditional_pump(catalog, ability)
        }
        "continuous.basic_land_type_while_source" => {
            render_land_type_while_source(catalog, face, ability)
        }
        "continuous.basic_land_type_until_controller_untap" => {
            render_land_type_until_controller_untap(catalog, face, ability)
        }
        "continuous.basic_land_type_while_countered" => {
            render_land_type_while_countered(catalog, face, ability)
        }
        "continuous.basic_land_type_permanent" => {
            super::land_type_render::render_permanent(catalog, face, ability)
        }
        "continuous.supertype" => render_supertype(catalog, face, ability),
        "counter.record_mana_kind" => render_charge_note(catalog, face, ability),
        "mana.add_last_noted_kind" => render_last_noted_mana(catalog, face, ability),
        "combat.cant_be_blocked_until_end_of_turn" => {
            render_cant_be_blocked(catalog, face, ability)
        }
        "combat.cant_be_blocked_by_walls_until_end_of_turn" => {
            render_cant_be_blocked_by_walls(catalog, face, ability)
        }
        "destruction.cant_be_regenerated_until_end_of_turn" => {
            render_cant_be_regenerated(catalog, face, ability)
        }
        "damage.source_damage_recovery_prohibition" => {
            render_source_damage_recovery_prohibition(catalog, face, ability)
        }
        "ante.each_player" => render_each_player_ante(catalog, ability),
        "ante.each_player_may_top_card_set_life" => {
            render_each_player_may_ante_set_life(catalog, ability)
        }
        "ante.contract" => render_contract(catalog, ability),
        "ante.target_may_ante_or_flip" => render_target_ante_or_flip(catalog, face, ability),
        "zone.ordered_graveyard_optional_return" => {
            render_ordered_graveyard_return(catalog, ability)
        }
        "zone.reanimate_attached_creature_card"
        | "zone.reanimate_attached_creature_card_tapped" => {
            render_reanimate_attached(catalog, ability, mechanic.ends_with("_tapped"))
        }
        "zone.sacrifice_linked_animated_creature" => render_sacrifice_linked(catalog, ability),
        _ => Err(RulesTextErrorKind::UnsupportedMechanic),
    }
}

fn render_sacrifice_for_mana(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [AdditionalCostDefinition::SacrificePermanent(TargetPredicate::PermanentTypes(types))] =
        ability.additional_costs.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one sacrificed permanent-type additional cost",
        ));
    };
    let [card_type] = types.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one sacrificed card type",
        ));
    };
    if ability.mode_choice.is_some() || !ability.resolution_mana_spend_restrictions.is_empty() {
        return render_chosen_color_sacrifice_for_mana(catalog, ability, *card_type);
    }
    let kind = resolution_decoder(catalog, ability)?.mana_equal_to_object_mana_value()?;
    let mut output = TokenBuilder::default();
    output.text("As an additional cost to cast this spell, sacrifice a ");
    output.token(RulesTextToken::CardType(*card_type, TermCase::Lowercase));
    output.text(".\nAdd an amount of ");
    output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Kind(kind)));
    output.text(" equal to the sacrificed ");
    output.token(RulesTextToken::CardType(*card_type, TermCase::Lowercase));
    output.text("'s mana value.");
    Ok(output.finish())
}

fn render_sacrifice_for_mana_combination(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [AdditionalCostDefinition::SacrificePermanent(TargetPredicate::PermanentTypes(types))] =
        ability.additional_costs.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one sacrificed permanent-type additional cost",
        ));
    };
    let [card_type] = types.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one sacrificed card type",
        ));
    };
    let (first, second) = resolution_decoder(catalog, ability)?.mana_value_in_any_combination()?;
    let mut output = TokenBuilder::default();
    output.text("As an additional cost to cast this spell, sacrifice a ");
    output.token(RulesTextToken::CardType(*card_type, TermCase::Lowercase));
    output.text(".\nAdd X mana in any combination of ");
    output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Kind(first)));
    output.text(" and/or ");
    output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Kind(second)));
    output.text(", where X is the sacrificed ");
    output.token(RulesTextToken::CardType(*card_type, TermCase::Lowercase));
    output.text("'s mana value.");
    Ok(output.finish())
}

fn render_chosen_color_sacrifice_for_mana(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    sacrificed_type: crate::CardTypeId,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if ability.mode_choice.is_some() || !ability.targets.is_empty() {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "untargeted resolution-time mana color choice",
        ));
    }
    let additional =
        resolution_decoder(catalog, ability)?.chosen_color_from_first_object_mana_value()?;
    let [
        crate::ManaSpendRestrictionDefinition::Term(crate::ManaSpendTerm {
            payments: crate::ManaPayments::CAST,
            negated: false,
            atom: crate::ManaSpendAtom::Quality(crate::ManaSpendQuality::CardType(restricted_type)),
            ..
        }),
    ] = ability.resolution_mana_spend_restrictions.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one cast-type mana restriction",
        ));
    };
    let mut output = TokenBuilder::default();
    output.text("As an additional cost to cast this spell, sacrifice a ");
    output.token(RulesTextToken::CardType(
        sacrificed_type,
        TermCase::Lowercase,
    ));
    output.text(".\nAdd X mana of any one color, where X is ");
    output.token(number(i64::from(additional)));
    output.text(" plus the sacrificed ");
    output.token(RulesTextToken::CardType(
        sacrificed_type,
        TermCase::Lowercase,
    ));
    output.text("'s mana value. Spend this mana only to cast ");
    output.token(RulesTextToken::CardType(
        *restricted_type,
        TermCase::Lowercase,
    ));
    output.text(" spells.");
    Ok(output.finish())
}

fn render_upkeep_copy(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "upkeep copy trigger",
        ))?;
    if trigger.event != TriggerEventKind::StepOrPhase || trigger.step != Some(TriggerStep::Upkeep) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "controller-upkeep copy trigger",
        ));
    }
    resolution_decoder(catalog, ability)?.require_action(ActionKind::MayBecomeCopyOfTarget)?;
    let mut output = TokenBuilder::default();
    output.text("At the beginning of your upkeep, you may have ");
    output.extend(object_subject(catalog, face, false));
    output.text(" become a copy of target creature, except it doesn't copy that creature's color and it has this ability.");
    Ok(output.finish())
}

fn render_animation(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let resolution = resolution_decoder(catalog, ability)?;
    let duration = resolution.continuous_effect_duration()?;
    let activation = activation(ability)?;
    let mut type_axis = None;
    let mut fixed_power_toughness = None;
    let mut mana_value_power_toughness = None;
    for program_id in &ability.programs.continuous {
        let program =
            catalog
                .program(*program_id)
                .ok_or(RulesTextErrorKind::InvalidProgramShape(
                    "registered characteristic contribution",
                ))?;
        match decode_static_operation(program)
            .map_err(|_| RulesTextErrorKind::InvalidProgramShape("typed characteristic axis"))?
        {
            StaticOperation::ChangeCapturedCardTypes {
                target_capture,
                card_types,
                subtype,
                type_change,
            } if type_axis
                .replace((target_capture, card_types, subtype, type_change))
                .is_none() => {}
            StaticOperation::SetCapturedBasePowerToughness {
                target_capture,
                power_capture,
                toughness_capture: Some(toughness_capture),
            } if fixed_power_toughness
                .replace((target_capture, power_capture, toughness_capture))
                .is_none() => {}
            StaticOperation::SetCapturedBasePowerToughnessToManaValue { target_capture }
                if mana_value_power_toughness.replace(target_capture).is_none() => {}
            _ => {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "independent type and power/toughness axes",
                ));
            }
        }
    }
    let (target_capture, card_types, subtype, type_change) = type_axis.ok_or(
        RulesTextErrorKind::InvalidProgramShape("one card-type change axis"),
    )?;
    let capture_type = if ability.targets.is_empty() {
        ValueType::Object
    } else {
        ValueType::Target
    };
    resolution.require_capture(target_capture, capture_type)?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    if let Some((power_target, power_capture, toughness_capture)) = fixed_power_toughness {
        if power_target != target_capture || mana_value_power_toughness.is_some() {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "one shared characteristic recipient",
            ));
        }
        output.extend(characteristic_subject(catalog, face, ability, true)?);
        output.text(" becomes a ");
        output.token(number_expr(resolution.captured_number(power_capture)?));
        output.text("/");
        output.token(number_expr(resolution.captured_number(toughness_capture)?));
        output.text(" ");
        append_characteristic_types(&mut output, catalog, card_types, subtype)?;
        super::decode::append_duration_suffix(&mut output, &duration)?;
        if type_change == CardTypeChangeMode::RetainExisting {
            let retained = target_retained_card_type(ability)
                .or_else(|| object_subject_card_type(catalog, face))
                .ok_or(RulesTextErrorKind::InvalidProgramShape(
                    "retained characteristic card type",
                ))?;
            let implicit = retains_artifact_creature_types(card_types)
                && ["Artifact", "Creature"]
                    .iter()
                    .any(|name| catalog.registries.card_types.id_for(name) == Some(retained));
            if !implicit {
                output.text(" It's still a ");
                output.token(RulesTextToken::CardType(retained, TermCase::Lowercase));
                output.text(".");
            }
        }
    } else if let Some(power_target) = mana_value_power_toughness {
        if power_target != target_capture
            || (type_change == CardTypeChangeMode::RetainExisting
                && !retains_artifact_creature_types(card_types))
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "mana-value characteristic axes",
            ));
        }
        if duration != DurationKind::UntilEndOfTurn {
            super::decode::append_duration_prefix(&mut output, &duration)?;
        }
        output.extend(characteristic_subject(
            catalog,
            face,
            ability,
            duration == DurationKind::UntilEndOfTurn,
        )?);
        output.text(" becomes an ");
        append_characteristic_types(&mut output, catalog, card_types, subtype)?;
        output.text(" with power and toughness each equal to its mana value");
        if duration == DurationKind::UntilEndOfTurn {
            super::decode::append_duration_suffix(&mut output, &duration)?;
        } else {
            output.text(".");
        }
    } else if duration == DurationKind::UntilEndOfTurn
        && subtype.is_none()
        && type_change == CardTypeChangeMode::RetainExisting
        && card_types == [Some(crate::PermanentType::Artifact), None, None, None]
        && matches!(ability.targets.as_slice(), [target] if target.predicate == TargetPredicate::Permanent)
    {
        output.extend(characteristic_subject(catalog, face, ability, true)?);
        output.text(" becomes an artifact in addition to its other types");
        super::decode::append_duration_suffix(&mut output, &duration)?;
    } else {
        resolution.require_continuous_effect(&DurationKind::Permanent)?;
        let change = resolution.counter_change()?;
        if change.counter != crate::CounterKind::PlusOnePlusOne
            || change.amount != Some(crate::NumberExpr::Constant(1))
            || type_change != CardTypeChangeMode::RetainExisting
            || subtype.is_some()
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "counter then retained card-type change",
            ));
        }
        output.text("Put a ");
        output.token(RulesTextToken::Counter(change.counter));
        output.text(" on ");
        output.extend(characteristic_subject(catalog, face, ability, false)?);
        output.text(". That creature becomes an ");
        append_characteristic_types(&mut output, catalog, card_types, None)?;
        output.text(" in addition to its other types.");
    }
    output.extend(activation_suffix(catalog, face, activation));
    Ok(output.finish())
}

fn retains_artifact_creature_types(card_types: [Option<crate::PermanentType>; 4]) -> bool {
    card_types.contains(&Some(crate::PermanentType::Artifact))
        && card_types.contains(&Some(crate::PermanentType::Creature))
}

fn target_retained_card_type(ability: &AbilityDefinition) -> Option<crate::CardTypeId> {
    let [target] = ability.targets.as_slice() else {
        return None;
    };
    let TargetPredicate::PermanentCharacteristics { required_types, .. } = &target.predicate else {
        return None;
    };
    (required_types.len() == 1)
        .then(|| required_types.first().copied())
        .flatten()
}

fn characteristic_subject(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    capitalized: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    match ability.targets.as_slice() {
        [] => Ok(object_subject(catalog, face, capitalized)),
        [target] => {
            let mut output = TokenBuilder::default();
            output.text(if capitalized { "Target " } else { "target " });
            output.extend(target_phrase(catalog, target)?);
            Ok(output.finish())
        }
        _ => Err(RulesTextErrorKind::InvalidProgramShape(
            "at most one characteristic target",
        )),
    }
}

fn append_characteristic_types(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    card_types: [Option<crate::PermanentType>; 4],
    subtype: Option<&str>,
) -> Result<(), RulesTextErrorKind> {
    if let Some(subtype) = subtype {
        let subtype = catalog.registries.subtypes.id_for(subtype).ok_or(
            RulesTextErrorKind::MissingSemanticToken(SemanticTokenKind::Subtype),
        )?;
        output.token(RulesTextToken::Subtype(subtype, TermCase::Canonical));
        output.text(" ");
    }
    let mut types = card_types.into_iter().flatten().peekable();
    if types.peek().is_none() {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "at least one changed card type",
        ));
    }
    while let Some(card_type) = types.next() {
        let card_type = catalog
            .registries
            .card_types
            .id_for(card_type.oracle_name())
            .ok_or(RulesTextErrorKind::MissingSemanticToken(
                SemanticTokenKind::CardType,
            ))?;
        output.token(RulesTextToken::CardType(card_type, TermCase::Lowercase));
        if types.peek().is_some() {
            output.text(" ");
        }
    }
    Ok(())
}

fn render_land_type_while_source(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let (operation, resolution) = continuous_operation(catalog, ability)?;
    let StaticOperation::SetCapturedBasicLandType {
        target_capture,
        land_type_capture,
        until_controller_untap: false,
    } = operation
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "captured basic-land-type contribution",
        ));
    };
    resolution.require_continuous_effect(&DurationKind::WhileSource)?;
    resolution.require_capture(target_capture, ValueType::Target)?;
    let land_type = basic_land_from_mask(resolution.captured_integer(land_type_capture)?)?;
    let subtype = subtype_id(catalog, land_type)?;
    let activation = activation(ability)?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Target land becomes a ");
    output.token(RulesTextToken::Subtype(subtype, TermCase::Canonical));
    output.text(" until ");
    output.extend(object_subject(catalog, face, false));
    output.text(" leaves the battlefield.");
    output.extend(activation_suffix(catalog, face, activation));
    Ok(output.finish())
}

fn render_supertype(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let (operation, resolution) = continuous_operation(catalog, ability)?;
    let (target_capture, supertype_capture, add) = match operation {
        StaticOperation::GrantCapturedSupertype {
            target_capture,
            supertype_capture,
        } => (target_capture, supertype_capture, true),
        StaticOperation::RemoveCapturedSupertype {
            target_capture,
            supertype_capture,
        } => (target_capture, supertype_capture, false),
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "captured supertype contribution",
            ));
        }
    };
    resolution.require_continuous_effect(&DurationKind::Permanent)?;
    resolution.require_capture(target_capture, ValueType::Target)?;
    let supertype =
        crate::Supertype::from_runtime_tag(resolution.captured_integer(supertype_capture)?).ok_or(
            RulesTextErrorKind::InvalidProgramShape("snow supertype value"),
        )?;
    if supertype != crate::Supertype::Snow {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "snow supertype value",
        ));
    }
    let target = ability
        .targets
        .first()
        .ok_or(RulesTextErrorKind::InvalidProgramShape("supertype target"))?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Target ");
    output.extend(target_phrase(catalog, target)?);
    if add {
        output.text(" becomes snow.");
    } else {
        output.text(" is no longer snow.");
    }
    output.extend(activation_suffix(catalog, face, activation(ability)?));
    Ok(output.finish())
}

fn render_land_type_while_countered(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let decoder = resolution_decoder(catalog, ability)?;
    let (counter, land_type) = decoder.marked_land(catalog, ability)?;
    let subtype = subtype_id(catalog, land_type)?;
    let activation = activation(ability)?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Put ");
    output.text(counter.source_article());
    output.text(counter.source_name());
    output.text(" counter on target non-");
    output.token(RulesTextToken::Subtype(subtype, TermCase::Canonical));
    output.text(" land. That land is ");
    output.text(super::fragments::indefinite_article_for_text(
        land_type.oracle_name(),
    ));
    output.token(RulesTextToken::Subtype(subtype, TermCase::Canonical));
    output.text(" for as long as it has ");
    output.text(counter.source_article());
    output.text(counter.source_name());
    output.text(" counter on it.");
    output.extend(activation_suffix(catalog, face, activation));
    Ok(output.finish())
}

fn render_land_type_until_controller_untap(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    // The decoded operation, not the placeholder deadline the resolution
    // program carries, states the untap-step deadline this sentence names.
    let (operation, resolution) = continuous_operation(catalog, ability)?;
    let StaticOperation::SetCapturedBasicLandType {
        target_capture,
        land_type_capture,
        until_controller_untap: true,
    } = operation
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "controller-untap basic-land-type contribution",
        ));
    };
    resolution.require_continuous_effect(&vizier_rules::CONTROLLER_UNTAP_PLACEHOLDER_DURATION)?;
    resolution.require_capture(target_capture, ValueType::Target)?;
    let land_type = basic_land_from_mask(resolution.captured_integer(land_type_capture)?)?;
    let subtype = subtype_id(catalog, land_type)?;
    let activation = activation(ability)?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Target land becomes a ");
    output.token(RulesTextToken::Subtype(subtype, TermCase::Canonical));
    output.text(" until its controller's next untap step.");
    output.extend(activation_suffix(catalog, face, activation));
    Ok(output.finish())
}

fn render_charge_note(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let activation = activation(ability)?;
    if activation.notes_mana_kind_slot.is_none()
        || activation.source_counter_cost.is_some()
        || !ability.targets.is_empty()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "charge counter mana note activation",
        ));
    }
    let change = resolution_decoder(catalog, ability)?.counter_change()?;
    if change.amount != Some(crate::NumberExpr::Constant(1)) || change.maximum_total.is_some() {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one noted counter on the source",
        ));
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Put a ");
    output.token(RulesTextToken::Counter(change.counter));
    output.text(" on ");
    output.extend(object_subject(catalog, face, false));
    output.text(". Note the type of mana spent to pay this activation cost.");
    output.extend(activation_suffix(catalog, face, activation));
    Ok(output.finish())
}

fn render_last_noted_mana(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let activation = activation(ability)?;
    if !activation.is_mana_ability
        || !activation.taps_source
        || activation.source_counter_cost
            != Some(crate::SourceCounterCostDefinition {
                counter: crate::CounterKind::Charge,
                count: 1,
            })
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "last noted mana activation",
        ));
    }
    let resolution = resolution_decoder(catalog, ability)?;
    resolution.require_action(ActionKind::AddResource)?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Add one mana of ");
    output.extend(object_subject(catalog, face, false));
    output.text("'s last noted type.");
    output.extend(activation_suffix(catalog, face, activation));
    Ok(output.finish())
}

fn render_cant_be_blocked(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let (operation, resolution) = continuous_operation(catalog, ability)?;
    let StaticOperation::CantBeBlocked { target_capture } = operation else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "can't-be-blocked contribution",
        ));
    };
    if ability.targets.is_empty() {
        resolution.require_continuous_effect(&DurationKind::UntilEndOfTurn)?;
        resolution.require_capture(target_capture, ValueType::Object)?;
        let mut output = TokenBuilder::default();
        if let Some(trigger) = &ability.trigger {
            if trigger.event != TriggerEventKind::SpellCast {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "cast-triggered blocking prohibition",
                ));
            }
            super::trigger_render::append_spell_cast_prefix(&mut output, catalog, trigger)?;
            output.text(", this creature can't be blocked this turn.");
        } else {
            output.extend(ability_activation_prefix(catalog, face, ability)?);
            output.text("This creature can't be blocked this turn.");
        }
        return Ok(output.finish());
    }
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one power-bounded creature target",
        ));
    };
    if matches!(target.predicate, TargetPredicate::PermanentTypes(_)) {
        resolution.require_continuous_effect(&DurationKind::UntilEndOfTurn)?;
        resolution.require_capture(target_capture, ValueType::Target)?;
        let mut output = TokenBuilder::default();
        output.text("Target ");
        output.extend(target_phrase(catalog, target)?);
        output.text(" can't be blocked this turn.");
        if resolution.program.operations.iter().any(|operation| {
            matches!(
                operation,
                vizier_rules::Operation::ProposeEvent {
                    kind: vizier_rules::ProposalKind::Draw,
                    ..
                }
            )
        }) {
            let [controller, count] =
                resolution.unique_proposal(vizier_rules::ProposalKind::Draw)?
            else {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "controller draw operands",
                ));
            };
            if controller.value_type != ValueType::Player
                || !resolution.program.parameters.contains(controller)
            {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "controller draw recipient",
                ));
            }
            let count = resolution.integer(*count)?;
            if count < 0 {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "nonnegative draw count",
                ));
            }
            output.text("\nDraw ");
            if count == 1 {
                output.text("a card.");
            } else {
                output.token(number_word(count));
                output.text(" cards.");
            }
        }
        return Ok(output.finish());
    }
    let TargetPredicate::CreaturePowerAtMost(maximum) = target.predicate else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "power-bounded creature target",
        ));
    };
    let chosen_x_targets = ability
        .traits
        .contains(&crate::AbilityTrait::TargetsEqualChosenX);
    if chosen_x_targets {
        if target.minimum != 0
            || target.maximum <= 1
            || !target.distinct
            || target.chooser != crate::TargetChooser::AbilityController
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "chosen-X power-bounded creature targets",
            ));
        }
        resolution
            .legal_targets_continuous_effect(target_capture, &DurationKind::UntilEndOfTurn)?;
    } else {
        resolution.require_continuous_effect(&DurationKind::UntilEndOfTurn)?;
        resolution.require_capture(target_capture, ValueType::Target)?;
    }
    let activation = activation(ability)?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    if chosen_x_targets {
        output.token(RulesTextToken::Number(NumberToken {
            expression: crate::NumberExpr::Variable(crate::NumberVariable::ChosenX),
            style: NumberStyle::Digits,
        }));
        output.text(" target creatures with power ");
    } else {
        output.text("Target creature with power ");
    }
    output.token(number(maximum));
    output.text(" or less can't be blocked this turn.");
    output.extend(activation_suffix(catalog, face, activation));
    Ok(output.finish())
}

fn render_cant_be_regenerated(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let (operation, resolution) = continuous_operation(catalog, ability)?;
    let StaticOperation::CantBeRegenerated { target_capture } = operation else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "can't-be-regenerated contribution",
        ));
    };
    resolution.require_continuous_effect(&DurationKind::UntilEndOfTurn)?;
    resolution.require_capture(target_capture, ValueType::Target)?;
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one target for regeneration prohibition",
        ));
    };
    let activation = activation(ability)?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(" can't be regenerated this turn.");
    output.extend(activation_suffix(catalog, face, activation));
    Ok(output.finish())
}

fn render_cant_be_blocked_by_walls(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let (operation, resolution) = continuous_operation(catalog, ability)?;
    let StaticOperation::CantBeBlockedByWallsForTarget { target_capture } = operation else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "can't-be-blocked-by-walls contribution",
        ));
    };
    resolution.require_continuous_effect(&DurationKind::UntilEndOfTurn)?;
    resolution.require_capture(target_capture, ValueType::Target)?;
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one target for wall-blocking restriction",
        ));
    };
    let creature = catalog.registries.card_types.id_for("Creature").ok_or(
        RulesTextErrorKind::InvalidProgramShape("creature target card type"),
    )?;
    if target.minimum != 1
        || target.maximum != 1
        || !target.distinct
        || target.chooser != crate::TargetChooser::AbilityController
        || !matches!(&target.predicate, TargetPredicate::PermanentTypes(types) if types.as_slice() == [creature])
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "creature target for wall-blocking restriction",
        ));
    }
    let activation = activation(ability)?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Target creature can't be blocked by Walls this turn.");
    output.extend(activation_suffix(catalog, face, activation));
    Ok(output.finish())
}

fn render_each_player_ante(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    resolution_decoder(catalog, ability)?.ante_each_player_top_card()?;
    Ok(vec![RulesTextToken::Text(
        "Remove this card from your deck before playing if you're not playing for ante.\nEach player antes the top card of their library."
            .to_owned(),
    )])
}

fn render_each_player_may_ante_set_life(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let total = resolution_decoder(catalog, ability)?.ante_each_player_may_top_card_set_life()?;
    let mut output = TokenBuilder::default();
    output.text("Remove this card from your deck before playing if you're not playing for ante.\nEach player may ante the top card of their library. If a player does, that player's life total becomes ");
    output.text(total.to_string());
    output.text(".");
    Ok(output.finish())
}

fn render_target_toughness_conditional_pump(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    resolution_decoder(catalog, ability)?
        .require_action_recursive(ActionKind::CreateContinuousEffect)?;
    let mut output = TokenBuilder::default();
    output.text("If target creature has toughness 5 or greater, it gets +4/-4 until end of turn. ");
    output.text("Otherwise, it gets +4/-X until end of turn, where X is its toughness minus 1.");
    Ok(output.finish())
}

fn render_contract(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let count = resolution_decoder(catalog, ability)?.ante_contract()?;
    let mut output = TokenBuilder::default();
    output.text("Remove this card from your deck before playing if you're not playing for ante.\nDiscard your hand, ante the top card of your library, then draw ");
    output.token(number_word(count));
    output.text(" cards.");
    Ok(output.finish())
}

fn render_target_ante_or_flip(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    super::resolution_movement_render::require_ante_card(catalog, face)?;
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one target-player group",
        ));
    };
    if target.minimum != 1
        || target.maximum != 1
        || !target.distinct
        || target.chooser != crate::TargetChooser::AbilityController
        || !matches!(
            target.predicate,
            TargetPredicate::Player | TargetPredicate::OpponentPlayer
        )
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "target-player group",
        ));
    }
    let payment =
        ability
            .resolution_payment
            .as_ref()
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "optional ante payment stage",
            ))?;
    if !matches!(
        payment.cost,
        crate::ResolutionPaymentCost::AnteTopCardOfLibrary
    ) || payment.payer != (crate::TriggerPlayer::TargetPlayer { target_group: 1 })
        || payment.effect_on != crate::ResolutionPaymentOutcome::Declined
        || payment.preparation_program.is_some()
        || payment.alternate_program.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "targeted optional ante stage",
        ));
    }
    let activation = activation(ability)?;
    let mut output = TokenBuilder::default();
    super::resolution_movement_render::append_ante_restriction(&mut output);
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(" may ante the top card of their library. If they don't, ");
    super::random_render::append_target_or_controller_loss_flip(&mut output, catalog, ability)?;
    output.extend(activation_suffix(catalog, face, activation));
    Ok(output.finish())
}

fn render_ordered_graveyard_return(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if ability.active_zones.zones.as_slice() != [AbilityZone::Graveyard] {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "graveyard-active return ability",
        ));
    }
    let condition_id =
        ability
            .programs
            .condition
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "ordered graveyard condition",
            ))?;
    let condition = ProgramDecoder::new(catalog.program(condition_id).ok_or(
        RulesTextErrorKind::InvalidProgramShape("ordered graveyard condition program"),
    )?)?;
    let (card_type, threshold) = condition.ordered_graveyard_threshold()?;
    resolution_decoder(catalog, ability)?.require_action(ActionKind::MayMoveObject)?;
    let card_type = catalog
        .registries
        .card_types
        .id_for(card_type.oracle_name())
        .ok_or(RulesTextErrorKind::MissingSemanticToken(
            SemanticTokenKind::CardType,
        ))?;
    let mut output = TokenBuilder::default();
    output.text("At the beginning of your upkeep, if this card is in your graveyard with ");
    output.token(number_word(threshold));
    output.text(" or more ");
    output.token(RulesTextToken::CardType(card_type, TermCase::Lowercase));
    output.text(" cards above it, you may put this card onto the battlefield.");
    Ok(output.finish())
}

fn render_reanimate_attached(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    tapped: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if catalog.linked_ability_pair(ability.id).is_some()
        && crate::aura_reanimation::linked_sacrifice(catalog, ability.id).is_some()
    {
        let program = ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "attached reanimation program",
            ))?;
        if crate::aura_reanimation::enters_tapped(program) != Some(tapped) {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "attached reanimation tapped operand",
            ));
        }
        let entry = if tapped {
            super::vocabulary::ATTACHED_REANIMATION_ENTRY_TAPPED_TEXT
        } else {
            super::vocabulary::ATTACHED_REANIMATION_ENTRY_TEXT
        };
        return Ok(vec![RulesTextToken::Text(format!(
            "{entry} {}",
            super::vocabulary::ATTACHED_REANIMATION_LEAVE_TEXT
        ))]);
    }
    let decoder = resolution_decoder(catalog, ability)?;
    let action = if tapped {
        ActionKind::RelocateAttachedObjectWithTapState
    } else {
        ActionKind::MoveAttachedObject
    };
    let action_tapped = match decoder.unique_action(action)? {
        [_, _, _, tapped_input] => decoder.boolean(*tapped_input)?,
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "attached reanimation action",
            ));
        }
    };
    if action_tapped != tapped {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached reanimation tapped operand",
        ));
    }
    Ok(vec![RulesTextToken::Text(
        if tapped {
            super::vocabulary::ATTACHED_REANIMATION_ENTRY_TAPPED_TEXT
        } else {
            super::vocabulary::ATTACHED_REANIMATION_ENTRY_TEXT
        }
        .to_owned(),
    )])
}

fn render_sacrifice_linked(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if crate::aura_reanimation::return_for_sacrifice(catalog, ability.id).is_none() {
        resolution_decoder(catalog, ability)?.require_action(ActionKind::SacrificeObject)?;
    }
    Ok(vec![RulesTextToken::Text(
        super::vocabulary::ATTACHED_REANIMATION_LEAVE_TEXT.to_owned(),
    )])
}

pub(super) fn continuous_operation<'a>(
    catalog: &'a DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<(StaticOperation, ProgramDecoder<'a>), RulesTextErrorKind> {
    let [continuous_id] = ability.programs.continuous.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one continuous contribution program",
        ));
    };
    let continuous =
        catalog
            .program(*continuous_id)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "registered continuous contribution",
            ))?;
    let operation = decode_static_operation(continuous)
        .map_err(|_| RulesTextErrorKind::InvalidProgramShape("typed continuous contribution"))?;
    Ok((operation, resolution_decoder(catalog, ability)?))
}

fn render_source_damage_recovery_prohibition(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    resolution_decoder(catalog, ability)?.source_damage_recovery_prohibition()?;
    let activation = activation(ability)?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Until end of turn, ");
    output.extend(object_subject(catalog, face, false));
    output.text(" gains \"Creatures dealt damage by ");
    output.extend(object_subject(catalog, face, false));
    output.text(" this turn can't be regenerated this turn.\"");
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
            "complex resolution program",
        ))?;
    ProgramDecoder::new(program)
}

pub(super) fn activation(
    ability: &AbilityDefinition,
) -> Result<&crate::ActivationDefinition, RulesTextErrorKind> {
    ability
        .activation
        .as_deref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "complex activated ability",
        ))
}

pub(super) fn basic_land_from_mask(mask: i64) -> Result<BasicLandType, RulesTextErrorKind> {
    BasicLandType::ALL
        .into_iter()
        .find(|land_type| i64::from(land_type.runtime_bit()) == mask)
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "one basic land type mask",
        ))
}

fn subtype_id(
    catalog: &DefinitionCatalog,
    land_type: BasicLandType,
) -> Result<crate::SubtypeId, RulesTextErrorKind> {
    catalog
        .registries
        .subtypes
        .id_for(land_type.oracle_name())
        .ok_or(RulesTextErrorKind::MissingSemanticToken(
            SemanticTokenKind::Subtype,
        ))
}
fn number(value: i64) -> RulesTextToken {
    number_expr(crate::NumberExpr::Constant(value))
}

fn number_word(value: i64) -> RulesTextToken {
    RulesTextToken::Number(NumberToken {
        expression: crate::NumberExpr::Constant(value),
        style: NumberStyle::Word,
    })
}

pub(super) fn number_expr(expression: crate::NumberExpr) -> RulesTextToken {
    RulesTextToken::Number(NumberToken {
        expression,
        style: NumberStyle::Digits,
    })
}
