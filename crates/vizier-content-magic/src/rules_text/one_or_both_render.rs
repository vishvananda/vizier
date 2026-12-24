//! Source-blind modal composition using the canonical single-effect renderers.
use vizier_rules::{ActionKind, Operation, Program, ProgramKind, RegionKind, ValueType};

use crate::{
    AbilityDefinition, AbilitySource, AbilityZone, DefinitionCatalog, TargetGroupDefinition,
    TargetPredicate,
};

use super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, target_phrase,
    target_zone_card_phrase,
};
use super::token::{RulesTextErrorKind, RulesTextToken};

#[path = "modal_typed_effect_render.rs"]
mod typed_effect;

#[cfg(test)]
#[path = "one_or_both_render_tests.rs"]
pub(crate) mod tests;

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_with_policy(catalog, face, ability, false)
}

pub(super) fn render_with_reminders(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_with_policy(catalog, face, ability, true)
}

fn render_with_policy(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    reminder: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let choice = ability.mode_choice.as_ref().ok_or(invalid())?;
    let costed = !choice.spree_costs.is_empty();
    // Tiered chooses one costed mode; spree may choose every mode.
    let tiered = costed && choice.maximum == 1;
    let spree = costed && !tiered;
    let one_or_more = choice.minimum == 1
        && usize::from(choice.maximum) == choice.modes.len()
        && choice.modes.len() >= 2;
    if !costed
        && choice.entwine.is_none()
        && !matches!(
            (choice.minimum, choice.maximum),
            (0 | 1, 1) | (2, 2) | (3, 3)
        )
        && !one_or_more
        || choice.modes.len() < 2
    {
        return Err(invalid());
    }
    if costed
        && (choice.minimum != 1
            || (spree && usize::from(choice.maximum) != choice.modes.len())
            || choice.spree_costs.len() != choice.modes.len()
            || choice.entwine.is_some()
            || choice.cleave.is_some()
            || choice.overload.is_some()
            || choice.awaken.is_some()
            || ability.activation.is_some())
    {
        return Err(invalid());
    }
    if choice.unchosen.is_some() && (choice.minimum, choice.maximum) != (1, 1) {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    output.extend(super::escalate_render::render(catalog, choice)?);
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    if let Some(trigger) = &ability.trigger {
        if !super::trigger_render::append_source_entry_or_attack_prefix(
            &mut output,
            catalog,
            face,
            ability,
            trigger,
        )? && !super::trigger_render::append_simple_trigger_prefix(
            &mut output,
            catalog,
            face,
            ability,
            trigger,
        )?
        .is_modal_context()
        {
            return Err(invalid());
        }
        output.text(", ");
    }
    output.text(if choice.commander_both {
        "Choose one. If you control a commander as you cast this spell, you may choose both instead."
    } else if spree {
        "Spree"
    } else if tiered {
        "Tiered"
    } else if choice.chooser == crate::ModeChooser::Random {
        "choose one at random —"
    } else if choice.chooser == crate::ModeChooser::Opponent {
        "An opponent chooses one —"
    } else if let Some(history) = choice.unchosen {
        match (history, ability.trigger.is_some()) {
            (crate::ModeHistory::ThisTurn, true) => {
                "choose one that hasn't been chosen this turn —"
            }
            (crate::ModeHistory::ThisTurn, false) => {
                "Choose one that hasn't been chosen this turn —"
            }
            (crate::ModeHistory::ThisGame, true) => "choose one that hasn't been chosen —",
            (crate::ModeHistory::ThisGame, false) => "Choose one that hasn't been chosen —",
        }
    } else if choice.allow_repetition {
        if choice.minimum != 3 || choice.maximum != 3 {
            return Err(invalid());
        }
        "Choose three. You may choose the same mode more than once."
    } else if choice.minimum == 0 && choice.maximum == 1 {
        if ability.trigger.is_none() || choice.allow_repetition {
            return Err(invalid());
        }
        "choose up to one —"
    } else if choice.minimum == 3 {
        if ability.trigger.is_some() {
            "choose three —"
        } else {
            "Choose three —"
        }
    } else if choice.minimum == 2 {
        if ability.trigger.is_some() {
            "choose two —"
        } else {
            "Choose two —"
        }
    } else if choice.maximum == 1 || choice.entwine.is_some() {
        if ability.trigger.is_some() {
            "choose one —"
        } else {
            "Choose one —"
        }
    } else if choice.modes.len() == 2 {
        if ability.trigger.is_some() {
            "choose one or both —"
        } else {
            "Choose one or both —"
        }
    } else if ability.trigger.is_some() {
        "choose one or more —"
    } else {
        "Choose one or more —"
    });
    for (index, mode) in choice.modes.iter().enumerate() {
        let program = catalog.program(mode.program).ok_or(invalid())?;
        let mut single = ability.clone();
        single.activation = None;
        single.trigger = None;
        single.kind = if program.kind == ProgramKind::TriggerResolution {
            crate::AbilityKind::Triggered
        } else {
            crate::AbilityKind::Spell
        };
        single.mode_choice = None;
        single.targets.clone_from(&mode.targets);
        single
            .resolution_object_choice
            .clone_from(&mode.resolution_object_choice);
        single.token_definitions.clone_from(&mode.token_definitions);
        single.programs.resolution = Some(mode.program);
        single
            .programs
            .continuous
            .clone_from(&mode.continuous_programs);
        if spree {
            output.text("\n+ ");
            output.extend(super::fragments::mana_cost_tokens(
                catalog,
                choice.spree_costs[index],
            )?);
            output.text(" — ");
        } else if tiered {
            output.text("\n• ");
            output.extend(super::fragments::mana_cost_tokens(
                catalog,
                choice.spree_costs[index],
            )?);
            output.text(" — ");
        } else {
            output.text("\n• ");
        }
        if let Some(rendered) =
            super::contract_render::inspected_library_body(catalog, &single, program, true)?
        {
            output.extend(rendered);
        } else if let Some(rendered) =
            typed_effect::render_compound(catalog, face, &single, program)
        {
            output.extend(rendered?);
        } else if let Ok(regeneration) =
            super::decode::ProgramDecoder::new(program)?.destroy_target()
        {
            output.extend(super::action_render::render_destroy(
                catalog,
                face,
                &single,
                regeneration,
            )?);
        } else if super::numeric_render::decode_targeted_damage(catalog, &single).is_ok()
            || super::object_count_render::target_damage(catalog, program).is_some()
        {
            output.extend(super::numeric_render::render_damage(
                catalog, face, &single,
            )?);
        } else if let [target] = mode.targets.as_slice()
            && is_simple_exile(program)
        {
            append_exile_mode(catalog, &mut output, target, program, "")?;
        } else if let Some(rendered) =
            typed_effect::render(catalog, face, &single, program, reminder)
        {
            output.extend(rendered?);
        } else {
            output.extend(super::modal_instruction_render::render(
                catalog, face, &single,
            )?);
        }
    }
    output.extend(super::entwine_render::render(catalog, choice)?);
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_single_exile(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if ability.mode_choice.is_some() {
        return Err(invalid());
    }
    let [target] = ability.targets.as_slice() else {
        return Err(invalid());
    };
    let program = catalog
        .program(ability.programs.resolution.ok_or(invalid())?)
        .ok_or(invalid())?;
    let mut output = TokenBuilder::default();
    super::fragments::append_spell_additional_costs(catalog, &mut output, ability)?;
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    append_exile_mode(catalog, &mut output, target, program, "")?;
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_fixed_exile(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(invalid());
    };
    let program = catalog
        .program(ability.programs.resolution.ok_or(invalid())?)
        .ok_or(invalid())?;
    if ability.mode_choice.is_some()
        || target.minimum != 1
        || target.maximum != 1
        || !is_simple_exile(program)
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    if let Some(trigger) = ability.trigger.as_deref() {
        use super::trigger_render::SimpleTriggerContext;
        if !matches!(
            super::trigger_render::append_simple_trigger_prefix(
                &mut output,
                catalog,
                face,
                ability,
                trigger
            )?,
            SimpleTriggerContext::SourceEnters | SimpleTriggerContext::SourceDies,
        ) {
            return Err(invalid());
        }
        output.text(", exile target ");
    } else {
        if ability.activation.is_some() {
            output.extend(ability_activation_prefix(catalog, face, ability)?);
        }
        output.text("Exile target ");
    }
    match &target.predicate {
        TargetPredicate::ObjectNumericComparison(comparison)
            if comparison.role == crate::TargetObjectRole::Permanent
                && matches!(comparison.operand, crate::NumberExpr::Constant(_)) =>
        {
            super::fragments::append_fixed_numeric_target(&mut output, comparison);
        }
        TargetPredicate::PermanentSubtypes(subtypes) => {
            super::fragments::append_alternative_subtypes(&mut output, subtypes);
        }
        TargetPredicate::Permanent
        | TargetPredicate::PermanentTypes(_)
        | TargetPredicate::CreatureOrPlaneswalker
        | TargetPredicate::PermanentTypesOrSubtypes { .. }
        | TargetPredicate::PermanentCharacteristics { .. }
        | TargetPredicate::PermanentColors(_)
        | TargetPredicate::PermanentTypeColors { .. }
        | TargetPredicate::PermanentAttachedToTypes { .. }
        | TargetPredicate::PermanentAttachedToTypesByController { .. }
        | TargetPredicate::AttackingOrBlockingCreature
        | TargetPredicate::BlockingCreature
        | TargetPredicate::TappedCreature
        | TargetPredicate::CreatureWithAttachedAura
        | TargetPredicate::CreatureBlockedBySource
        | TargetPredicate::AttackingSourceControllerCreature { .. } => {
            output.extend(target_phrase(catalog, target)?);
        }
        _ => return Err(invalid()),
    }
    output.text(".");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

fn append_exile_mode(
    catalog: &DefinitionCatalog,
    output: &mut TokenBuilder,
    target: &TargetGroupDefinition,
    program: &Program,
    prefix: &str,
) -> Result<(), RulesTextErrorKind> {
    if target.minimum != 1 || target.maximum != 1 || !is_simple_exile(program) {
        return Err(invalid());
    }
    let phrase = match &target.predicate {
        TargetPredicate::PermanentTypes(types) | TargetPredicate::OpponentPermanentTypes(types)
            if !types.is_empty() =>
        {
            target_phrase(catalog, target)?
        }
        TargetPredicate::ZoneCards {
            zone: AbilityZone::Graveyard,
            ..
        } => target_zone_card_phrase(catalog, target, "from")?,
        _ => return Err(invalid()),
    };
    output.text(prefix);
    output.text("Exile target ");
    output.extend(phrase);
    output.text(".");
    Ok(())
}

pub(super) fn is_simple_exile(program: &Program) -> bool {
    let [target, controller, ability] = program.parameters.as_slice() else {
        return false;
    };
    let [
        Operation::ValidateTarget {
            target: validated,
            target_spec: 1,
        },
        Operation::ResolveRegion {
            out: region,
            kind: RegionKind::Exile,
            owner: None,
        },
        Operation::ConstInt {
            out: ordinal,
            value: 0,
        },
        Operation::ConstBool {
            out: grant,
            value: false,
        },
        Operation::ConstBool {
            out: exile,
            value: false,
        },
        Operation::ApplyAction {
            kind: ActionKind::RelocateObject,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    matches!(
        program.kind,
        ProgramKind::Resolution | ProgramKind::TriggerResolution
    ) && program.captures.is_empty()
        && target.value_type == ValueType::Target
        && controller.value_type == ValueType::Player
        && ability.value_type == ValueType::Ability
        && validated == target
        && inputs.as_slice()
            == [
                *target,
                *region,
                *controller,
                *ability,
                *ordinal,
                *grant,
                *exile,
            ]
}

fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("modal single-effect instructions")
}
