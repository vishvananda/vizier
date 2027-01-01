use vizier_rules::{
    ActionKind, IntegerDivisionRounding, MAXIMUM_BOUNDED_ITEMS, Operation, ProgramKind,
    ProposalKind, QueryKind, RegionKind, SelectorKind, ValueType,
};

use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, NumberExpr, StaticOperation,
    TargetPredicate, decode_static_operation,
};

use super::decode::ProgramDecoder;
use super::decode_numeric::MassDamageCreatureFilter;
use super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, append_spell_additional_costs,
    mana_cost_tokens, object_subject, target_phrase,
};
use super::granted_source_render::attached_granted_source_type;
use super::token::{
    NumberStyle, NumberToken, PlayerReference, RulesTextErrorKind, RulesTextToken, TermCase,
};

#[cfg(test)]
#[path = "numeric_render_channel_tests.rs"]
pub(crate) mod channel_tests;

/// Decode the announced total of the first target group's chosen damage
/// division from the same typed program contract the renderer uses.
#[must_use]
pub fn decode_chosen_damage_division(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<NumberExpr> {
    let program = resolution_program(catalog, ability).ok()?;
    let decoder = ProgramDecoder::new(program).ok()?;
    decoder
        .chosen_division_damage()
        .ok()
        .map(|(_, amount, _)| amount)
}

/// The total that a player divides as the ability is announced, whatever else
/// the resolution does (rule 601.2d).
pub fn announced_division_total(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<NumberExpr> {
    let program = resolution_program(catalog, ability).ok()?;
    let decoder = ProgramDecoder::new(program).ok()?;
    decoder.announced_division_total().ok()
}

/// Whether the resolution divides all of a number that the announcement
/// counts, such as the counters of one chosen mode.
#[must_use]
pub fn divides_counted_total(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    resolution_program(catalog, ability)
        .ok()
        .and_then(|program| ProgramDecoder::new(program).ok())
        .is_some_and(|decoder| decoder.divides_counted_total())
}

/// The amount an ability's resolution deals to its one validated target:
/// the typed reading the class compiler and the renderer share.
pub(crate) fn decode_targeted_damage(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<NumberExpr, RulesTextErrorKind> {
    let [_] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one numeric damage target",
        ));
    };
    let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
    let damage = if crate::paid_creature_damage_draw::decode(decoder.program).is_some() {
        decoder.unique_proposal(ProposalKind::Damage)?
    } else {
        decoder.proposal(ProposalKind::Damage)?
    };
    let [recipient, amount] = damage else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "damage recipient and amount",
        ));
    };
    decoder.require_validated_target(*recipient)?;
    paid_creature_power(catalog, ability, &decoder, *recipient, *amount)
        .map_or_else(|| decoder.number(*amount), Ok)
}

pub(super) fn paid_creature_power(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    decoder: &ProgramDecoder<'_>,
    recipient: vizier_rules::Register,
    amount: vizier_rules::Register,
) -> Option<NumberExpr> {
    if ability.kind != AbilityKind::Spell
        || !matches!(
            ability.additional_costs.as_slice(),
            [crate::AdditionalCostDefinition::SacrificePermanent(TargetPredicate::PermanentTypes(
                types,
            ))] if catalog.registries.card_types.id_for("Creature")
                .is_some_and(|creature| types == &[creature])
        )
    {
        return None;
    }
    let object = match decoder.program.parameters.as_slice() {
        [object, target] if *target == recipient => *object,
        [player, object] if *player == recipient => *object,
        [target, object, _] if *target == recipient => {
            let (paid, _) = crate::paid_creature_damage_draw::decode(decoder.program)?;
            (*object == paid).then_some(paid)?
        }
        _ => return None,
    };
    decoder.additional_cost_power(object, amount).ok()
}

pub(super) fn render_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_damage_with_source(catalog, face, ability, false)
}

pub(super) fn render_reflexive_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_damage_with_source(catalog, face, ability, true)
}

fn render_damage_with_source(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    reflexive: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one numeric damage target",
        ));
    };
    let mut output = TokenBuilder::default();
    append_spell_additional_costs(catalog, &mut output, ability)?;
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    let program = resolution_program(catalog, ability)?;
    if super::decode::damage_source_is_attached(program)? {
        output.text("Enchanted creature");
    } else if reflexive {
        output.text("it");
    } else {
        append_damage_source(&mut output, catalog, face, ability);
    }
    if let Some(count) = super::object_count_render::target_damage(catalog, program) {
        count.append_damage(&mut output, catalog, target)?;
        if let Some(activation) = &ability.activation {
            output.extend(activation_suffix(catalog, face, activation));
        }
        return Ok(output.finish());
    }
    let amount = decode_targeted_damage(catalog, ability)?;
    if amount == NumberExpr::Variable(crate::NumberVariable::Star) {
        output.text(" deals damage equal to its power to ");
    } else if amount == NumberExpr::Extension(crate::NumberQuery::AdditionalCostObjectPower) {
        output.text(" deals damage equal to ");
        output.token(number(amount, NumberStyle::Digits));
        output.text(" to ");
    } else {
        output.text(" deals ");
        output.token(number(amount, NumberStyle::Digits));
        output.text(" damage to ");
    }
    let phrase = target_phrase(catalog, target)?;
    if !matches!(&target.predicate, crate::TargetPredicate::Any) {
        output.text("target ");
    }
    output.extend(phrase);
    output.text(".");
    if let Some((_, cards)) = crate::paid_creature_damage_draw::decode(program) {
        output.text(" Draw");
        append_card_count(&mut output, NumberExpr::Constant(i64::from(cards)));
        output.text(".");
    }
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_target_hand_white_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one target-player hand damage target",
        ));
    };
    if ability.kind != AbilityKind::Spell
        || ability.activation.is_some()
        || target.minimum != 1
        || target.maximum != 1
        || !target.distinct
        || target.predicate != TargetPredicate::Player
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "target-player hand damage ability",
        ));
    }
    let program = resolution_program(catalog, ability)?;
    let [parameter] = program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "target-player hand damage parameter",
        ));
    };
    if program.kind != ProgramKind::Resolution || parameter.value_type != ValueType::Target {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "target-player hand damage resolution program",
        ));
    }
    let parameter = *parameter;
    let [
        Operation::ValidateTarget {
            target: validated,
            target_spec: 1,
        },
        Operation::Query {
            out: player,
            kind: QueryKind::TargetController,
            inputs: target_controller_inputs,
        },
        Operation::ResolveRegion {
            out: hand,
            kind: RegionKind::Hand,
            owner: Some(hand_owner),
        },
        Operation::Select {
            out: cards,
            selector: SelectorKind::ObjectsInRegion,
            inputs: card_inputs,
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::ConstInt { out: white, value },
        Operation::Select {
            out: white_cards,
            selector: SelectorKind::ObjectsInSetWithColor,
            inputs: white_card_inputs,
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Select {
            out: viewers,
            selector: SelectorKind::PlayersInTurnOrder,
            inputs: viewer_inputs,
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::Reveal,
            inputs: reveal_inputs,
        },
        Operation::Query {
            out: amount,
            kind: QueryKind::ObjectSetSize,
            inputs: amount_inputs,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            inputs: damage_inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "target-player hand damage resolution",
        ));
    };
    let white_value = i64::from(crate::ManaColor::White.runtime_bit());
    if *validated != parameter
        || target_controller_inputs.as_slice() != [parameter]
        || *hand_owner != *player
        || card_inputs.as_slice() != [*hand]
        || *value != white_value
        || white_card_inputs.as_slice() != [*cards, *white]
        || !viewer_inputs.is_empty()
        || reveal_inputs.as_slice() != [*cards, *viewers]
        || amount_inputs.as_slice() != [*white_cards]
        || damage_inputs.as_slice() != [parameter, *amount]
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "target-player hand damage resolution links",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("Target player reveals their hand. ");
    output.token(RulesTextToken::CardName(face.card_name));
    output.text(" deals damage to that player equal to the number of white cards in their hand.");
    Ok(output.finish())
}

pub(super) fn render_power_exchange(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one power-exchange creature target",
        ));
    };
    let creature = catalog.registries.card_types.id_for("Creature").ok_or(
        RulesTextErrorKind::InvalidProgramShape("registered creature card type"),
    )?;
    if target.minimum != 1
        || target.maximum != 1
        || !target.distinct
        || target.predicate != crate::TargetPredicate::PermanentTypes(vec![creature])
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one distinct creature target",
        ));
    }
    let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
    decoder.targeted_power_exchange()?;
    let activation = ability
        .activation
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "activated power-exchange ability",
        ))?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    append_damage_source(&mut output, catalog, face, ability);
    output.text(" deals damage equal to its power to target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(". That creature deals damage equal to its power to ");
    output.extend(object_subject(catalog, face, false));
    output.text(".");
    output.extend(activation_suffix(catalog, face, activation));
    Ok(output.finish())
}

/// Oracle writes a summed damage amount as "A plus B" rather than "A + B".
fn append_chosen_division_amount(output: &mut TokenBuilder, amount: NumberExpr) {
    let simple =
        |value: &NumberExpr| !matches!(value, NumberExpr::Add(..) | NumberExpr::Subtract(..));
    match amount {
        NumberExpr::Add(left, right) if simple(&left) && simple(&right) => {
            output.token(number(*left, NumberStyle::Digits));
            output.text(" plus ");
            output.token(number(*right, NumberStyle::Digits));
        }
        amount => output.token(number(amount, NumberStyle::Digits)),
    }
}

pub(super) fn render_unpreventable_creature_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
    let [target, amount] =
        decoder.unique_action(ActionKind::DealTargetDamageUnpreventableIfCreature)?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "unpreventable damage action inputs",
        ));
    };
    decoder.require_validated_target(*target)?;
    if ability.targets.len() != 1
        || ability.targets[0].minimum != 1
        || ability.targets[0].maximum != 1
        || !ability.targets[0].distinct
        || !matches!(ability.targets[0].predicate, crate::TargetPredicate::Any)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "unpreventable damage any-target group",
        ));
    }
    let mut output = TokenBuilder::default();
    append_damage_source(&mut output, catalog, face, ability);
    output.text(" deals ");
    output.token(number(decoder.number(*amount)?, NumberStyle::Digits));
    output.text(" damage to any target. If ");
    output.token(RulesTextToken::CardName(face.card_name));
    output.text(
        " would deal damage to a creature, that damage can't be prevented or dealt instead to another permanent or player.",
    );
    Ok(output.finish())
}

pub(super) fn render_multi_target_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
    let (amount, count) = decoder.multi_target_damage()?;
    if let [first, second] = ability.targets.as_slice()
        && count == 2
        && first.minimum == 1
        && first.maximum == 1
        && first.distinct
        && first.predicate == crate::TargetPredicate::Any
        && first.chooser == crate::TargetChooser::AbilityController
        && second.minimum == 1
        && second.maximum == 1
        && second.distinct
        && second.predicate == crate::TargetPredicate::Any
        && second.chooser == crate::TargetChooser::OpponentChosenByAbilityController
    {
        let mut output = TokenBuilder::default();
        output.extend(ability_activation_prefix(catalog, face, ability)?);
        append_damage_source(&mut output, catalog, face, ability);
        output.text(" deals ");
        output.token(number(amount.clone(), NumberStyle::Digits));
        output.text(" damage to any target and ");
        output.token(number(amount, NumberStyle::Digits));
        output.text(" damage to any target of an opponent's choice.");
        if let Some(activation) = &ability.activation {
            output.extend(activation_suffix(catalog, face, activation));
        }
        return Ok(output.finish());
    }
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one distinct fixed-count target group",
        ));
    };
    if target.minimum != target.maximum || target.minimum < 2 || !target.distinct {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "two or more distinct targets",
        ));
    }
    if usize::from(target.minimum) != count {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "matching target and damage counts",
        ));
    }
    let mut output = TokenBuilder::default();
    append_damage_source(&mut output, catalog, face, ability);
    output.text(" deals ");
    append_chosen_division_amount(&mut output, amount);
    output.text(" damage to each of ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Constant(i64::from(target.minimum)),
        style: NumberStyle::Word,
    }));
    output.text(" targets.");
    Ok(output.finish())
}

pub(super) fn render_draw(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    targeted: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = resolution_program(catalog, ability)?;
    if !targeted && let Some(draw) = super::object_count_render::decode_draw(catalog, program) {
        let mut output = TokenBuilder::default();
        if ability.activation.is_some() {
            output.extend(ability_activation_prefix(catalog, face, ability)?);
        }
        draw.append_draw(&mut output, catalog, false);
        output.text(".");
        return Ok(output.finish());
    }
    let decoder = ProgramDecoder::new(program)?;
    render_draw_with_decoder(catalog, face, ability, targeted, &decoder)
}

pub(super) fn render_draw_with_decoder(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    targeted: bool,
    decoder: &ProgramDecoder<'_>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [player, count] = decoder.proposal(ProposalKind::Draw)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "draw player and count",
        ));
    };
    if player.value_type != ValueType::Player {
        return Err(RulesTextErrorKind::InvalidProgramShape("draw player"));
    }
    if targeted {
        decoder.require_validated_target(*player)?;
    }
    let count = paid_creature_power(catalog, ability, decoder, *player, *count)
        .map_or_else(|| decoder.number(*count), Ok)?;
    let reads_paid_power =
        count == NumberExpr::Extension(crate::NumberQuery::AdditionalCostObjectPower);
    let mut output = TokenBuilder::default();
    if reads_paid_power {
        append_spell_additional_costs(catalog, &mut output, ability)?;
    }
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    let source_sacrifice = ability.trigger.as_ref().filter(|trigger| {
        trigger.event == crate::TriggerEventKind::ZoneChange
            && trigger.subject == crate::TriggerSubject::Source
            && trigger.zone_change_reason == crate::ZoneChangeReasonFilter::Sacrifice
    });
    if let Some(trigger) = source_sacrifice {
        super::trigger_render::append_simple_trigger_prefix(
            &mut output,
            catalog,
            face,
            ability,
            trigger,
        )?;
        output.text(", ");
    }
    if targeted {
        output.token(RulesTextToken::PlayerReference(
            PlayerReference::TargetPlayer,
            super::TermCase::Capitalized,
        ));
        output.text(" draws");
    } else {
        output.text(if source_sacrifice.is_some() {
            "draw"
        } else {
            "Draw"
        });
    }
    if reads_paid_power {
        output.text(" cards equal to ");
        output.token(number(count, NumberStyle::Digits));
    } else {
        append_card_count(&mut output, count);
    }
    output.text(".");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_draw_then_discard_chosen(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = resolution_program(catalog, ability)?;
    let decoder = ProgramDecoder::new(program)?;
    let (draw_count, discard_count, only_if_drawn) = decoder.draw_then_discard_chosen()?;
    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    let optional = ability
        .traits
        .contains(&crate::AbilityTrait::OptionalResolution);
    let targeted = !ability.targets.is_empty();
    if targeted {
        let [target] = ability.targets.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "single draw target",
            ));
        };
        if ability.trigger.is_some()
            || optional
            || target.minimum != 1
            || target.maximum != 1
            || !crate::controller_draw_discard::is_program(program)
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "targeted draw and discard",
            ));
        }
        output.text(match target.predicate {
            TargetPredicate::Player => "Target player draws",
            TargetPredicate::OpponentPlayer => "Target opponent draws",
            _ => {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "draw target player",
                ));
            }
        });
    } else if optional {
        use super::trigger_render::{append_simple_trigger_prefix, append_spell_cast_prefix};
        let invalid =
            || RulesTextErrorKind::InvalidProgramShape("optional draw and discard trigger");
        let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
        if !crate::controller_draw_discard::is_program(program)
            || trigger.intervening_condition.is_some()
            || trigger.condition_program.is_some()
            || !trigger.additional_events.is_empty()
        {
            return Err(invalid());
        }
        match trigger.event {
            crate::TriggerEventKind::SpellCast => {
                append_spell_cast_prefix(&mut output, catalog, trigger)?;
            }
            crate::TriggerEventKind::Damage
                if trigger.subject == crate::TriggerSubject::SourceCombatDamage
                    && trigger.object_filter == Some(TargetPredicate::Player)
                    && trigger.controller_scope == crate::TriggerControllerScope::Any
                    && trigger.source_tap_condition == crate::SourceTapCondition::Any =>
            {
                output.text("Whenever this creature deals combat damage to a player");
            }
            _ => {
                append_simple_trigger_prefix(&mut output, catalog, face, ability, trigger)?;
            }
        }
        output.text(", you may draw");
    } else if let Some(trigger) = &ability.trigger
        && trigger.event == crate::TriggerEventKind::ZoneChange
    {
        use super::trigger_render::{SimpleTriggerContext, append_simple_trigger_prefix};

        if !matches!(
            append_simple_trigger_prefix(&mut output, catalog, face, ability, trigger)?,
            SimpleTriggerContext::SourceEnters | SimpleTriggerContext::AttachedDies
        ) || !ability.targets.is_empty()
            || ability.activation.is_some()
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "zone change draw then discard",
            ));
        }
        output.text(", draw");
    } else {
        output.text("Draw");
    }
    append_card_count(&mut output, NumberExpr::Constant(draw_count));
    if only_if_drawn && discard_count == 1 {
        output.text(", then discard one of them.");
    } else {
        output.text(if targeted {
            ", then discards"
        } else if optional {
            ". If you do, discard"
        } else {
            ", then discard"
        });
        append_card_count(&mut output, NumberExpr::Constant(discard_count));
        if only_if_drawn {
            output.text(" drawn this way");
        }
        output.text(".");
    }
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_draw_reveal_discard_unless_types(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
    let [player, types] = decoder.unique_action(ActionKind::DrawRevealDiscardUnlessCardTypes)?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "draw-observation player and card types",
        ));
    };
    decoder.require_player_parameter(*player)?;
    let type_mask = u8::try_from(decoder.integer(*types)?)
        .map_err(|_| RulesTextErrorKind::InvalidProgramShape("draw-observation card-type mask"))?;
    if type_mask != crate::PermanentType::Land.runtime_bit() {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "supported draw-observation card types",
        ));
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Draw a card and reveal it. If it isn't a land card, discard it.");
    Ok(output.finish())
}

pub(super) fn render_life_gain(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    targeted: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = resolution_program(catalog, ability)?;
    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    output.token(RulesTextToken::PlayerReference(
        if targeted {
            PlayerReference::TargetPlayer
        } else {
            PlayerReference::You
        },
        super::TermCase::Capitalized,
    ));
    output.text(if targeted { " gains " } else { " gain " });
    if let Some(amount) = super::object_count_render::life_gain(catalog, program, targeted) {
        amount.append_life(&mut output, catalog);
    } else {
        let decoder = ProgramDecoder::new(program)?;
        let [player, amount] = decoder.proposal(ProposalKind::LifeChange)? else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "life-change player and amount",
            ));
        };
        if targeted {
            decoder.require_validated_target(*player)?;
        } else {
            decoder.require_player_parameter(*player)?;
        }
        output.token(number(decoder.number(*amount)?, NumberStyle::Digits));
        output.text(" life.");
    }
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_additional_cost_object_toughness_life_gain(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [crate::AdditionalCostDefinition::SacrificePermanent(predicate)] =
        ability.additional_costs.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one permanent sacrifice cost",
        ));
    };
    let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
    decoder.additional_cost_object_toughness_life_gain()?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("You gain life equal to the sacrificed ");
    output.extend(target_phrase(
        catalog,
        &crate::TargetGroupDefinition {
            maximum_source_counter: None,
            minimum: 1,
            maximum: 1,
            predicate: predicate.clone(),
            distinct: true,
            chooser: crate::TargetChooser::AbilityController,
        },
    )?);
    output.text("'s toughness.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_additional_cost_half_power_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [
        crate::AdditionalCostDefinition::SacrificePermanent(
            crate::TargetPredicate::PermanentTypeColors { card_types, colors },
        ),
    ] = ability.additional_costs.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "red or white creature sacrifice cost",
        ));
    };
    let creature = catalog.registries.card_types.id_for("Creature").ok_or(
        RulesTextErrorKind::InvalidProgramShape("creature card type"),
    )?;
    if card_types != &[creature]
        || colors != &[crate::ManaColor::White, crate::ManaColor::Red]
        || ability.targets.len() != 1
        || ability.targets[0].predicate != crate::TargetPredicate::Any
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "half-power damage contract",
        ));
    }
    let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
    let [recipient, amount] = decoder.proposal(ProposalKind::Damage)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "half-power damage proposal",
        ));
    };
    decoder.require_validated_target(*recipient)?;
    let [object, target] = decoder.program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "half-power damage parameters",
        ));
    };
    let power = decoder
        .program
        .operations
        .iter()
        .find_map(|operation| match operation {
            vizier_rules::Operation::Query {
                out,
                kind: vizier_rules::QueryKind::ObjectPower,
                inputs,
            } if inputs.as_slice() == [*object] => Some(*out),
            _ => None,
        });
    let quotient = decoder
        .program
        .operations
        .iter()
        .find_map(|operation| match operation {
            vizier_rules::Operation::CheckedSubtractFloorZero { out, left, right }
                if out == amount && decoder.core.integers().get(right) == Some(&0) =>
            {
                Some(*left)
            }
            _ => None,
        });
    if object.value_type != ValueType::Object || target.value_type != ValueType::Target || recipient != target || power.is_none() || !decoder.program.operations.iter().any(|operation| matches!(operation,
        vizier_rules::Operation::CheckedDivide { dividend, divisor, rounding: vizier_rules::IntegerDivisionRounding::Floor, out } if Some(*dividend) == power && Some(*out) == quotient && decoder.core.integers().get(divisor) == Some(&2)
    )) {
        return Err(RulesTextErrorKind::InvalidProgramShape("half-power damage calculation"));
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("This creature deals damage to ");
    output.extend(target_phrase(catalog, &ability.targets[0])?);
    output.text(" equal to half the sacrificed creature's power, rounded down.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_target_and_controller_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
    let (target_amount, controller_amount) = decoder.targeted_and_controller_damage()?;
    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    append_damage_source(&mut output, catalog, face, ability);
    output.text(" deals ");
    output.token(number(target_amount, NumberStyle::Digits));
    output.text(" damage to any target and ");
    output.token(number(controller_amount, NumberStyle::Digits));
    output.text(" damage to you.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_attacked_player_and_controller_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one attacked-player target",
        ));
    };
    if target.minimum != 1
        || target.maximum != 1
        || !target.distinct
        || target.predicate != TargetPredicate::PlayerAttackedThisTurn
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attacked-player target",
        ));
    }
    let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
    let (target_amount, controller_amount) = decoder.targeted_and_controller_damage()?;
    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    append_damage_source(&mut output, catalog, face, ability);
    output.text(" deals ");
    output.token(number(target_amount, NumberStyle::Digits));
    output.text(" damage to target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(" and ");
    output.token(number(controller_amount, NumberStyle::Digits));
    output.text(" damage to you.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_controlled_basic_land_split_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one opponent-or-planeswalker target",
        ));
    };
    if target.minimum != 1
        || target.maximum != 1
        || !target.distinct
        || target.predicate != TargetPredicate::OpponentPlayerOrPlaneswalker
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "opponent-or-planeswalker target",
        ));
    }
    let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
    let [target_register, controller] = decoder.program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "controlled-land damage parameters",
        ));
    };
    decoder.require_validated_target(*target_register)?;
    let (land_type, amount) = decoder
        .program
        .operations
        .iter()
        .find_map(|operation| match operation {
            Operation::Query {
                out,
                kind: QueryKind::ControlledBasicLandCount,
                inputs,
            } if inputs.len() == 2 && inputs[0] == *controller => {
                let value = decoder.core.integers().get(&inputs[1]).copied()?;
                crate::BasicLandType::ALL
                    .into_iter()
                    .find(|land_type| i64::from(land_type.runtime_bit()) == value)
                    .map(|land_type| (land_type, *out))
            }
            _ => None,
        })
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "controlled basic-land count",
        ))?;
    let target_damage = decoder
        .program
        .operations
        .iter()
        .filter(|operation| {
            matches!(operation, Operation::ProposeEvent { kind: ProposalKind::Damage, inputs }
                if inputs.as_slice() == [*target_register, amount])
        })
        .count();
    let half = decoder
        .program
        .operations
        .iter()
        .find_map(|operation| match operation {
            Operation::CheckedDivide {
                out,
                dividend,
                divisor,
                rounding: IntegerDivisionRounding::Ceiling,
            } if *dividend == amount && decoder.core.integers().get(divisor) == Some(&2) => {
                Some(*out)
            }
            _ => None,
        })
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "rounded-up half controlled-land count",
        ))?;
    let controller_damage = decoder
        .program
        .operations
        .iter()
        .filter(|operation| {
            matches!(operation, Operation::ProposeEvent { kind: ProposalKind::Damage, inputs }
                if inputs.as_slice() == [*controller, half])
        })
        .count();
    if target_register.value_type != ValueType::Target
        || controller.value_type != ValueType::Player
        || target_damage != 1
        || controller_damage != 1
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "controlled-land split damage proposals",
        ));
    }
    let subtype = catalog
        .registries
        .subtypes
        .id_for(land_type.oracle_name())
        .ok_or(RulesTextErrorKind::MissingSemanticToken(
            super::SemanticTokenKind::Subtype,
        ))?;
    let mut output = TokenBuilder::default();
    append_damage_source(&mut output, catalog, face, ability);
    output.text(" deals X damage to target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(" and half X damage, rounded up, to you, where X is the number of ");
    output.token(RulesTextToken::Subtype(subtype, TermCase::Canonical));
    output.text("s you control.");
    Ok(output.finish())
}

pub(super) fn render_half_chosen_x_target_and_controller_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target_spec] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one half-X damage target",
        ));
    };
    if target_spec.minimum != 1
        || target_spec.maximum != 1
        || !target_spec.distinct
        || target_spec.predicate != TargetPredicate::Any
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one distinct any-target group",
        ));
    }
    let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
    let [target, controller, chosen_x] = decoder.program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "half-X damage parameters",
        ));
    };
    if target.value_type != ValueType::Target
        || controller.value_type != ValueType::Player
        || chosen_x.value_type != ValueType::Int
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "half-X damage parameter types",
        ));
    }
    decoder.require_validated_target(*target)?;
    let [
        Operation::ValidateTarget {
            target: validated,
            target_spec: 1,
        },
        Operation::ConstInt {
            out: divisor,
            value: 2,
        },
        Operation::CheckedDivide {
            out: rounded_down,
            dividend,
            divisor: floor_divisor,
            rounding: IntegerDivisionRounding::Floor,
        },
        Operation::CheckedDivide {
            out: rounded_up,
            dividend: ceiling_dividend,
            divisor: ceiling_divisor,
            rounding: IntegerDivisionRounding::Ceiling,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            inputs: target_damage,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            inputs: controller_damage,
        },
        Operation::Return,
    ] = decoder.program.operations.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "half-X damage operations",
        ));
    };
    if validated != target
        || floor_divisor != divisor
        || ceiling_divisor != divisor
        || dividend != chosen_x
        || ceiling_dividend != chosen_x
        || target_damage.as_slice() != [*target, *rounded_down]
        || controller_damage.as_slice() != [*controller, *rounded_up]
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "half-X damage calculation",
        ));
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    append_damage_source(&mut output, catalog, face, ability);
    output.text(" deals half ");
    output.token(number(
        NumberExpr::Variable(crate::NumberVariable::ChosenX),
        NumberStyle::Digits,
    ));
    output.text(" damage, rounded down, to any target, and half ");
    output.token(number(
        NumberExpr::Variable(crate::NumberVariable::ChosenX),
        NumberStyle::Digits,
    ));
    output.text(" damage, rounded up, to you.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_targeted_damage_and_controller_life_gain(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape("one damage target"));
    };
    if target.minimum != 1 || target.maximum != 1 || !target.distinct {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one distinct damage target",
        ));
    }
    let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
    let (damage, life) = decoder.targeted_damage_and_controller_life_gain()?;
    // A selected-set count has to prove the whole implicit-source program,
    // including both reads, before it can be rendered as this effect.
    if decoder.program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::Query {
                kind: QueryKind::ObjectSetSize,
                ..
            }
        )
    }) && (matches!(
        damage,
        NumberExpr::Extension(crate::NumberQuery::ControlledCreatureCount)
    ) || matches!(
        life,
        NumberExpr::Extension(crate::NumberQuery::ControlledCreatureCount)
    )) {
        decoder.paired_damage_and_life()?;
    }
    let phrase = match &target.predicate {
        TargetPredicate::Any if matches!(damage, NumberExpr::Constant(_)) => {
            " damage to any target and you gain "
        }
        TargetPredicate::Any => " damage to any target. You gain ",
        TargetPredicate::CreatureOrPlaneswalker => {
            " damage to target creature or planeswalker and you gain "
        }
        TargetPredicate::PermanentTypes(types)
            if types.len() == 2
                && catalog
                    .registries
                    .card_types
                    .id_for("Creature")
                    .is_some_and(|id| types.contains(&id))
                && catalog
                    .registries
                    .card_types
                    .id_for("Planeswalker")
                    .is_some_and(|id| types.contains(&id)) =>
        {
            " damage to target creature or planeswalker and you gain "
        }
        TargetPredicate::Player | TargetPredicate::PlayerOrPlaneswalker => {
            " damage to target player or planeswalker. You gain "
        }
        TargetPredicate::PermanentTypes(types)
            if matches!(types.as_slice(), [kind]
                if catalog.registries.card_types.id_for("Creature") == Some(*kind)) =>
        {
            let separate_sentence = catalog
                .registries
                .mechanics
                .get(ability.mechanic)
                .is_some_and(|record| {
                    record.external_id
                        == "damage.targeted_and_controller_life_gain_separate_sentence"
                });
            if separate_sentence {
                " damage to target creature. You gain "
            } else {
                " damage to target creature and you gain "
            }
        }
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "damage target predicate",
            ));
        }
    };
    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    append_damage_source(&mut output, catalog, face, ability);
    output.text(" deals ");
    output.token(number(damage, NumberStyle::Digits));
    output.text(phrase);
    output.token(number(life, NumberStyle::Digits));
    output.text(" life.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_mass_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
    let (amount, recipients) =
        decoder.mass_creature_and_player_damage(&ability.additional_costs)?;
    let mut output = TokenBuilder::default();
    append_spell_additional_costs(catalog, &mut output, ability)?;
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    if let Some(trigger) = ability.trigger.as_ref()
        && catalog
            .registries
            .mechanics
            .get(ability.mechanic)
            .is_some_and(|mechanic| mechanic.external_id == "damage.source_zone_change_mass")
    {
        use crate::{AbilityZone, TriggerEventKind, TriggerSubject};
        let transition = match (trigger.from_zone, trigger.to_zone) {
            (None, Some(AbilityZone::Battlefield)) => " enters, it",
            (Some(AbilityZone::Battlefield), Some(AbilityZone::Graveyard)) => " dies, it",
            (Some(AbilityZone::Battlefield), None) => " leaves the battlefield, it",
            _ => {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "source battlefield entry or departure",
                ));
            }
        };
        if trigger.event != TriggerEventKind::ZoneChange
            || trigger.subject != TriggerSubject::Source
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "source zone change",
            ));
        }
        output.text("When ");
        output.extend(super::fragments::object_subject(catalog, face, false));
        output.text(transition);
    } else {
        append_damage_source(&mut output, catalog, face, ability);
    }
    if matches!(
        amount,
        NumberExpr::Extension(crate::NumberQuery::AdditionalCostObjectPower)
    ) {
        output.text(" deals damage equal to ");
        output.token(number(amount, NumberStyle::Digits));
        output.text(" to each ");
    } else {
        output.text(" deals ");
        output.token(number(amount, NumberStyle::Digits));
        output.text(" damage to each ");
    }
    if recipients.exclude_source {
        output.text("other ");
    }
    let filter = recipients.creature_filter;
    match filter {
        MassDamageCreatureFilter::Any => output.text("creature"),
        MassDamageCreatureFilter::Attacking => output.text("attacking creature"),
        MassDamageCreatureFilter::WithoutSubtype(name) => {
            let subtype = catalog.registries.subtypes.id_for(&name).ok_or(
                RulesTextErrorKind::MissingSemanticToken(super::SemanticTokenKind::Subtype),
            )?;
            output.text("non-");
            output.token(RulesTextToken::Subtype(subtype, TermCase::Canonical));
            output.text(" creature");
        }
        MassDamageCreatureFilter::With(keyword)
        | MassDamageCreatureFilter::Without(keyword)
        | MassDamageCreatureFilter::AttackingWith(keyword)
        | MassDamageCreatureFilter::AttackingWithout(keyword) => {
            if matches!(
                filter,
                MassDamageCreatureFilter::AttackingWith(_)
                    | MassDamageCreatureFilter::AttackingWithout(_)
            ) {
                output.text("attacking ");
            }
            output.text("creature");
            output.text(
                if matches!(
                    filter,
                    MassDamageCreatureFilter::With(_) | MassDamageCreatureFilter::AttackingWith(_)
                ) {
                    " with "
                } else {
                    " without "
                },
            );
            let keyword = catalog
                .registries
                .keywords
                .id_for(keyword.oracle_name())
                .ok_or(RulesTextErrorKind::MissingSemanticToken(
                    super::SemanticTokenKind::Keyword,
                ))?;
            output.token(RulesTextToken::Keyword(keyword, super::TermCase::Lowercase));
        }
    }
    if recipients.players {
        output.text(" and each player");
    }
    output.text(".");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_targeted_damage_and_keyword_removal(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one targeted keyword-removal target",
        ));
    };
    let [continuous_id] = ability.programs.continuous.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one keyword-removal contribution",
        ));
    };
    let continuous =
        catalog
            .program(*continuous_id)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "registered keyword-removal contribution",
            ))?;
    let StaticOperation::RemoveCapturedKeywordFromTarget {
        keyword_capture, ..
    } = decode_static_operation(continuous)
        .map_err(|_| RulesTextErrorKind::InvalidProgramShape("keyword-removal contribution"))?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "captured keyword-removal contribution",
        ));
    };
    let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
    let [recipient, amount] = decoder.unique_proposal(ProposalKind::Damage)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "targeted damage recipient and amount",
        ));
    };
    decoder.require_validated_target(*recipient)?;
    decoder.require_continuous_effect(&vizier_rules::DurationKind::UntilEndOfTurn)?;
    let keyword = decoder.captured_keyword(keyword_capture)?;
    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    append_damage_source(&mut output, catalog, face, ability);
    output.text(" deals ");
    output.token(number(decoder.number(*amount)?, NumberStyle::Digits));
    output.text(" damage to ");
    if !matches!(&target.predicate, TargetPredicate::Any) {
        output.text("target ");
    }
    output.extend(target_phrase(catalog, target)?);
    output.text(". That creature loses ");
    let keyword = catalog
        .registries
        .keywords
        .id_for(keyword.oracle_name())
        .ok_or(RulesTextErrorKind::MissingSemanticToken(
            super::SemanticTokenKind::Keyword,
        ))?;
    output.token(RulesTextToken::Keyword(keyword, super::TermCase::Lowercase));
    output.text(" until end of turn.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_source_counter_mass_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let change = ProgramDecoder::new(resolution_program(catalog, ability)?)?
        .set_change_by_source_counters()?;
    if ability.activation.is_none()
        || change.proposal != ProposalKind::Damage
        || change.permanent_types != [crate::PermanentType::Creature]
        || !change.players
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source-counter mass damage activation",
        ));
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("This artifact");
    output.text(" deals damage equal to the number of ");
    output.token(RulesTextToken::Counter(change.counter));
    output.text("s on it to each creature and each player.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_source_counter_controller_life(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let change = ProgramDecoder::new(resolution_program(catalog, ability)?)?
        .set_change_by_source_counters()?;
    if ability.activation.is_none()
        || change.proposal != ProposalKind::LifeChange
        || !change.permanent_types.is_empty()
        || change.players
        || !change.source_controller
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source-counter controller life activation",
        ));
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("You gain 1 life for each ");
    output.token(RulesTextToken::Counter(change.counter));
    output.text(" on ");
    output.extend(object_subject(catalog, face, false));
    output.text(".");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_evenly_divided_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
    decoder.evenly_divided_damage()?;
    let mut output = TokenBuilder::default();
    let increase = ability.target_count_cost_increase.as_ref().ok_or(
        RulesTextErrorKind::InvalidProgramShape("target-count cost increase"),
    )?;
    if increase.free_targets != 1 {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one free divided-damage target",
        ));
    }
    output.text("This spell costs ");
    output.extend(mana_cost_tokens(catalog, increase.cost)?);
    output.text(" more to cast for each target beyond the first.\n");
    append_damage_source(&mut output, catalog, face, ability);
    output.text(" deals X damage divided evenly, rounded down, among any number of targets.");
    Ok(output.finish())
}

pub(super) fn render_target_opponent_creature_even_division(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if ability.kind != AbilityKind::Spell
        || ability.activation.is_some()
        || ability.targets.as_slice()
            != [crate::TargetGroupDefinition {
                maximum_source_counter: None,
                minimum: 1,
                maximum: 1,
                predicate: crate::TargetPredicate::OpponentPlayer,
                distinct: true,
                chooser: crate::TargetChooser::AbilityController,
            }]
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "target-opponent creature division target",
        ));
    }
    let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
    decoder.target_controller_creature_even_division()?;
    let mut output = TokenBuilder::default();
    append_damage_source(&mut output, catalog, face, ability);
    output.text(" deals X damage divided evenly, rounded down, among all creatures target opponent controls.");
    Ok(output.finish())
}

pub(super) fn render_chosen_division_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_chosen_division_damage_with_case(
        catalog,
        face,
        ability,
        DivisionDamageSubject::Capitalized,
    )
}

pub(super) fn render_chosen_division_damage_after_clause(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_chosen_division_damage_with_case(catalog, face, ability, DivisionDamageSubject::Explicit)
}

#[derive(Clone, Copy)]
enum DivisionDamageSubject {
    Capitalized,
    Explicit,
    Pronoun,
}

pub(super) fn render_source_entry_chosen_division_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_chosen_division_damage_with_case(catalog, face, ability, DivisionDamageSubject::Pronoun)
}

fn render_chosen_division_damage_with_case(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    subject: DivisionDamageSubject,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
    let (_, amount, life_gain) = decoder.chosen_division_damage()?;
    let (damage_target, life_target) = match ability.targets.as_slice() {
        [damage_target] => (damage_target, None),
        [damage_target, life_target] => (damage_target, Some(life_target)),
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "chosen-division target groups",
            ));
        }
    };
    if damage_target.minimum != 0
        || damage_target.maximum != vizier_rules::MAXIMUM_BOUNDED_ITEMS
        || !damage_target.distinct
        || life_target.is_some() != life_gain.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "chosen-division target bounds",
        ));
    }
    if let Some(life_target) = life_target
        && (life_target.minimum != 1
            || life_target.maximum != 1
            || !life_target.distinct
            || life_target.predicate != crate::TargetPredicate::OpponentPlayer)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "chosen-division opponent target",
        ));
    }
    let mut output = TokenBuilder::default();
    if !ability.additional_costs.is_empty() {
        output.text("As an additional cost to cast this spell, ");
        for (index, cost) in ability.additional_costs.iter().enumerate() {
            if index > 0 {
                output.text(", ");
            }
            super::fragments::append_additional_cost(catalog, &mut output, cost)?;
        }
        output.text(".\n");
    }
    match subject {
        DivisionDamageSubject::Capitalized => {
            append_damage_source(&mut output, catalog, face, ability);
        }
        DivisionDamageSubject::Explicit => output.extend(object_subject(catalog, face, false)),
        DivisionDamageSubject::Pronoun => output.text("it"),
    }
    output.text(" deals ");
    append_chosen_division_amount(&mut output, amount);
    output.text(" damage divided as you choose among any number of ");
    if damage_target.predicate == crate::TargetPredicate::Any {
        output.text("targets");
    } else {
        output.text("target ");
        output.extend(target_phrase(catalog, damage_target)?);
        if let crate::TargetPredicate::PermanentTypes(types) = &damage_target.predicate {
            let [card_type] = types.as_slice() else {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "chosen-division plural target type",
                ));
            };
            let card_type = catalog.registries.card_types.get(*card_type).ok_or(
                RulesTextErrorKind::InvalidProgramShape("chosen-division registered target type"),
            )?;
            if card_type.external_id != "Creature" {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "chosen-division plural target type",
                ));
            }
            output.text("s");
        }
    }
    output.text(".");
    if let Some(life_gain) = life_gain {
        output.text(" Target opponent gains ");
        output.token(number(life_gain, NumberStyle::Digits));
        output.text(" life.");
    }
    Ok(output.finish())
}

pub(super) fn render_controller_turn_damage(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
    decoder.controller_damage_this_turn()?;
    let mut output = TokenBuilder::default();
    output.text("You gain life equal to the damage dealt to you this turn. ");
    let name = AbilitySource::new(catalog, ability.owner)
        .ok_or(RulesTextErrorKind::MissingFace)?
        .card_name;
    output.token(RulesTextToken::CardName(name));
    output.text(
        " deals damage to target creature you control equal to the damage dealt to you this turn.",
    );
    Ok(output.finish())
}

pub(super) fn render_filtered_turn_damage_life_gain(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
    let (permanent_type, multiplier) = decoder.filtered_damage_this_turn_life_gain()?;
    let mut output = TokenBuilder::default();
    output.text("You gain X life, where X is ");
    match multiplier {
        2 => output.text("twice"),
        3 => output.text("three times"),
        value => {
            output.token(number(NumberExpr::Constant(value), NumberStyle::Digits));
            output.text(" times");
        }
    }
    output.text(" the damage dealt to you so far this turn by ");
    output.text(format!(
        "{}s.",
        permanent_type.oracle_name().to_ascii_lowercase()
    ));
    Ok(output.finish())
}

pub(super) fn append_damage_source(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) {
    if ability.kind == AbilityKind::Spell {
        let name = face.card_name;
        output.token(RulesTextToken::CardName(name));
    } else if ability.activation.as_ref().is_some_and(|activation| {
        activation.source_counter_cost.is_some()
            || activation.source_disposition.is_sacrifice()
            || activation.source_disposition.discards_source()
            || ability
                .additional_costs
                .contains(&crate::AdditionalCostDefinition::ExertSource)
    }) {
        output.text("It");
    } else if let Some(permanent_type) = attached_granted_source_type(catalog, face, ability) {
        output.text(format!("This {permanent_type}"));
    } else {
        output.extend(super::fragments::source_subject(
            catalog, face, ability, true,
        ));
    }
}

fn append_card_count(output: &mut TokenBuilder, count: NumberExpr) {
    match count {
        NumberExpr::Constant(1) => output.text(" a card"),
        NumberExpr::Constant(value) => {
            output.text(" ");
            output.token(number(NumberExpr::Constant(value), NumberStyle::Word));
            output.text(" cards");
        }
        variable => {
            output.text(" ");
            output.token(number(variable, NumberStyle::Digits));
            output.text(" cards");
        }
    }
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
            "registered numeric resolution program",
        ))
}

fn number(expression: NumberExpr, style: NumberStyle) -> RulesTextToken {
    RulesTextToken::Number(NumberToken { expression, style })
}
