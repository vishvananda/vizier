use vizier_rules::{ActionKind, Operation, ValueType};

use crate::{
    AbilityDefinition, AbilitySource, AbilityTrait, DefinitionCatalog, NumberExpr, TargetPredicate,
};

use super::decode::{PreventionCounterRider, ProgramDecoder};
use super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, object_subject, target_phrase,
};
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken, TermCase};

pub(super) fn is_prevention_mechanic(mechanic: &str) -> bool {
    matches!(
        mechanic,
        "damage.prevention.chosen_source"
            | "damage.prevention.chosen_source_attached_object"
            | "damage.prevention.chosen_source_half"
            | "damage.prevention.chosen_permanent_type_source"
            | "damage.prevention.chosen_source_gain_life"
            | "damage.prevention.source_damage"
            | "damage.prevention.chosen_unblocked_combat"
            | "damage.prevention.conditional_target"
            | "damage.prevention.combat"
            | "damage.prevention.controller"
            | "damage.prevention.flying_creatures"
            | "damage.prevention.attacking_creatures_without_flying"
            | "damage.prevention.target_source_controller_and_mana_value_pump"
            | "damage.prevention.effect_action"
            | "damage.prevention.source"
            | "damage.prevention.source_explicit"
            | "damage.prevention.target"
            | "damage.prevention.target_counter_rider"
            | "damage.prevention.chosen_source_target"
            | "damage.redirection.attached_damage_to_any_target"
            | "damage.redirection.chosen_source_target_creature"
            | "damage.redirection.chosen_source_to_opponent_target"
            | "damage.redirection.target_attacking_to_source"
            | "damage.reflection.chosen_source_controller"
            | "damage.redirection.source_to_owner"
            | "damage.redirection.unblocked_combat_to_source"
    )
}

pub(super) fn render_prevention(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "prevention resolution program",
        ))?;
    if crate::is_chosen_source_damage_prevention_to_target(program) {
        return super::chosen_source_target_prevention_render::render(catalog, face, ability);
    }
    if crate::is_attached_damage_redirection_to_target(program) {
        return super::attached_damage_redirection_render::render(catalog, face, ability);
    }
    let decoder = ProgramDecoder::new(program)?;
    let mut output = TokenBuilder::default();
    if matches!(
        crate::decode_created_replacement(program),
        Some(crate::CreatedReplacement::CreatureDamageToController)
    ) {
        if ability.activation.is_some() {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "instant replacement activation",
            ));
        }
        output.text(
            "Until end of turn, if damage would be dealt to any creature, you may have that damage dealt to you instead.",
        );
        return Ok(output.finish());
    }
    if matches!(
        crate::decode_created_replacement(program),
        Some(crate::CreatedReplacement::TargetDamageToSource { .. })
    ) {
        let [target] = ability.targets.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "one attacking creature target",
            ));
        };
        if ability.activation.is_none()
            || !matches!(
                &target.predicate,
                crate::TargetPredicate::PermanentCharacteristics {
                    required_types,
                    attacking: Some(true),
                    ..
                } if required_types.len() == 1
            )
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "attacking creature replacement target",
            ));
        }
        output.extend(ability_activation_prefix(catalog, face, ability)?);
        output.text("All damage that would be dealt to you this turn by target ");
        output.extend(super::fragments::target_phrase(catalog, target)?);
        output.text(" is dealt to this creature instead.");
        if let Some(activation) = &ability.activation {
            output.extend(activation_suffix(catalog, face, activation));
        }
        return Ok(output.finish());
    }
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    if decoder.attached_object_chosen_source_prevention().is_ok() {
        output.text("The next time a source of your choice would deal damage to enchanted creature this turn, prevent that damage.");
    } else if decoder.chosen_source_half_prevention().is_ok() {
        output.text("The next time a source of your choice would deal damage to you this turn, prevent half that damage, rounded down.");
    } else if let Ok(permanent_type) = decoder.chosen_permanent_type_source_prevention() {
        render_chosen_permanent_type_source(&mut output, catalog, permanent_type)?;
    } else if let Ok((colors, gain_life)) = decoder.chosen_source_prevention() {
        render_chosen_source(&mut output, &colors, gain_life);
    } else if decoder.flying_creature_prevention().is_ok() {
        output.text(
            "Prevent all damage that would be dealt to you this turn by creatures with flying.",
        );
    } else if decoder
        .attacking_creatures_without_flying_prevention()
        .is_ok()
    {
        output.text(
            "Prevent all damage that would be dealt to you this turn by attacking creatures without flying.",
        );
    } else if decoder.target_mana_value_prevention().is_ok() {
        let [target] = ability.targets.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "target mana-value prevention target group",
            ));
        };
        output.text("Prevent all damage that would be dealt this turn by target ");
        output.extend(target_phrase(catalog, target)?);
        output.text(". That creature gets +0/+X until end of turn, where X is its mana value.");
    } else if decoder.source_damage_prevention().is_ok() {
        output.text(
            "The next time this creature would deal damage to you this turn, prevent that damage.",
        );
    } else if let Ok(unprevented) = decoder.unblocked_combat_prevention() {
        render_unblocked_combat(&mut output, unprevented);
    } else if decoder.combat_prevention().is_ok() {
        output.text("Prevent all combat damage that would be dealt this turn.");
    } else if let Ok((normal, upgraded, color)) = decoder.conditional_prevention_shield() {
        render_conditional_shield(&mut output, catalog, ability, normal, upgraded, color)?;
    } else if let Ok((amount, rider)) = decoder.prevention_shield_counter_rider() {
        render_shield(
            &mut output,
            catalog,
            face,
            ability,
            &decoder,
            amount,
            Some(rider),
        )?;
    } else if let Ok(amount) = decoder.prevention_shield() {
        render_shield(&mut output, catalog, face, ability, &decoder, amount, None)?;
    } else if decoder.chosen_source_redirection_to_target().is_ok() {
        output.text("The next time a source of your choice would deal damage to you this turn, that damage is dealt to target creature of an opponent's choice instead.");
    } else if decoder.chosen_source_redirection().is_ok() {
        output.text("The next time a source of your choice would deal damage to target creature this turn, that source deals that damage to you instead.");
    } else if decoder.chosen_source_reflection().is_ok() {
        let name = face.card_name;
        output.text("The next time a source of your choice would deal damage to you this turn, instead that source deals that much damage to you and ");
        output.token(RulesTextToken::CardName(name));
        output.text(" deals that much damage to that source's controller.");
    } else if let Ok(amount) = decoder.source_damage_redirection() {
        render_source_redirection(&mut output, catalog, face, amount);
    } else if decoder.unblocked_combat_damage_redirection().is_ok() {
        output.text("All combat damage that would be dealt to you by unblocked creatures this turn is dealt to this creature instead.");
    } else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "supported typed prevention or redirection",
        ));
    }
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_attacking_colored_combat_payment(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if ability.activation.is_none() || ability.trigger.is_some() || !ability.targets.is_empty() {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attacking-color prevention activation metadata",
        ));
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "attacking-color prevention resolution program",
        ))?;
    let decoder = ProgramDecoder::new(program)?;
    let mut actions = program
        .operations
        .iter()
        .filter(|operation| matches!(operation, Operation::ApplyAction { .. }));
    let Some(Operation::ApplyAction {
        kind: ActionKind::CombatTargetPaymentChoice,
        inputs,
        continuation_slot: Some(0),
        ..
    }) = actions.next().filter(|_| actions.next().is_none())
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attacking-color prevention action",
        ));
    };
    let [_, _, generic, partial, first_strike, color] = inputs.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attacking-color prevention action inputs",
        ));
    };
    let full = decoder.integer(*generic)?;
    if decoder.integer(*partial)? != full || decoder.boolean(*first_strike)? {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attacking-color prevention payment terms",
        ));
    }
    let generic = u32::try_from(full)
        .ok()
        .filter(|amount| *amount > 0)
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "attacking-color prevention generic cost",
        ))?;
    let kind = decoder.mana_kind(*color)?;
    let color = match kind {
        crate::ManaKind::White => crate::ManaColor::White,
        crate::ManaKind::Blue => crate::ManaColor::Blue,
        crate::ManaKind::Black => crate::ManaColor::Black,
        crate::ManaKind::Red => crate::ManaColor::Red,
        crate::ManaKind::Green => crate::ManaColor::Green,
        crate::ManaKind::Colorless => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "attacking-color prevention colored cost",
            ));
        }
    };
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("For each attacking ");
    output.token(RulesTextToken::Color(color, TermCase::Lowercase));
    output.text(" creature, prevent all combat damage that would be dealt by that creature this turn unless its controller pays ");
    output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Generic(
        generic,
    )));
    output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Kind(kind)));
    output.text(".");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

fn render_conditional_shield(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    normal: i64,
    upgraded: i64,
    color: crate::ManaColor,
) -> Result<(), RulesTextErrorKind> {
    if color != crate::ManaColor::Green {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "green conditional prevention color",
        ));
    }
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one conditional prevention target group",
        ));
    };
    if target.predicate != TargetPredicate::Any {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "any-target conditional prevention",
        ));
    }
    output.text("Prevent the next ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Constant(normal),
        style: NumberStyle::Digits,
    }));
    output.text(" damage that would be dealt to ");
    output.extend(target_phrase(catalog, target)?);
    output.text(" this turn. If it's a ");
    output.token(RulesTextToken::Color(
        crate::ManaColor::Green,
        TermCase::Lowercase,
    ));
    output.text(" creature, prevent the next ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Constant(upgraded),
        style: NumberStyle::Digits,
    }));
    output.text(" damage instead.");
    Ok(())
}

fn render_chosen_permanent_type_source(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    permanent_type: crate::PermanentType,
) -> Result<(), RulesTextErrorKind> {
    let card_type = catalog
        .registries
        .card_types
        .id_for(permanent_type.oracle_name())
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "chosen-source card type registry entry",
        ))?;
    output.text("The next time an ");
    output.token(RulesTextToken::CardType(card_type, TermCase::Lowercase));
    output.text(" source of your choice would deal damage to you this turn, prevent that damage.");
    Ok(())
}

fn render_chosen_source(output: &mut TokenBuilder, colors: &[crate::ManaColor], gain_life: bool) {
    output.text("The next time a ");
    for (index, color) in colors.iter().enumerate() {
        if index != 0 {
            output.text(" or ");
        }
        output.token(RulesTextToken::Color(*color, TermCase::Lowercase));
    }
    if !colors.is_empty() {
        output.text(" ");
    }
    output.text("source of your choice would deal damage to you this turn, prevent that damage.");
    if gain_life {
        output.text(" You gain life equal to the damage prevented this way.");
    }
}

fn render_unblocked_combat(output: &mut TokenBuilder, unprevented: i64) {
    output.text("The next time an unblocked creature of your choice would deal combat damage to you this turn, prevent all but ");
    output.token(number(NumberExpr::Constant(unprevented)));
    output.text(" of that damage.");
}

fn render_shield(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    decoder: &ProgramDecoder<'_>,
    amount: NumberExpr,
    counter_rider: Option<PreventionCounterRider>,
) -> Result<(), RulesTextErrorKind> {
    output.text("Prevent the next ");
    output.token(number(amount));
    output.text(" damage that would be dealt to ");
    if let Some(target) = ability.targets.first() {
        if target.predicate != TargetPredicate::Any {
            output.text("target ");
        }
        output.extend(target_phrase(catalog, target)?);
    } else if decoder
        .program
        .parameters
        .first()
        .is_some_and(|parameter| parameter.value_type == ValueType::Player)
    {
        output.text("you");
    } else if ability.traits.contains(&AbilityTrait::UsesAttachedObject) {
        output.text("enchanted creature");
    } else if super::artifact_animation_render::mechanic_name(catalog, ability)
        == Some("damage.prevention.source")
        && ability
            .activation
            .as_ref()
            .is_some_and(|activation| activation.source_counter_cost.is_some())
    {
        output.text("it");
    } else {
        output.extend(object_subject(catalog, face, false));
    }
    output.text(" this turn.");
    if counter_rider.is_none()
        && let Some((cost, amount)) = decoder.prevention_payment()?
    {
        output.text(" Until end of turn, you may pay ");
        output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Generic(cost)));
        output.text(" any time you could cast an instant. If you do, prevent the next ");
        output.token(number(NumberExpr::Constant(amount)));
        output.text(" damage that would be dealt to that permanent or player this turn.");
    }
    if let Some(rider) = counter_rider {
        output.text(" At the beginning of the next end step, put a ");
        output.token(RulesTextToken::Counter(rider.counter));
        output.text(" on that creature for each ");
        output.token(number(NumberExpr::Constant(rider.per)));
        output.text(" damage prevented this way.");
    }
    Ok(())
}

fn render_source_redirection(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    amount: i64,
) {
    output.text("The next ");
    output.token(number(NumberExpr::Constant(amount)));
    output.text(" damage that would be dealt to ");
    output.extend(object_subject(catalog, face, false));
    output.text(" this turn is dealt to its owner instead.");
}

fn number(expression: NumberExpr) -> RulesTextToken {
    RulesTextToken::Number(NumberToken {
        expression,
        style: NumberStyle::Digits,
    })
}
