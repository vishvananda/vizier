//! Compose modal instructions from the canonical single-clause parsers.
use crate::{AbilityAst, ModeChoiceSpec, ModeSpec, TargetCountBinding};

pub(crate) fn mode_from_spell(ast: AbilityAst) -> Option<ModeSpec> {
    let AbilityAst::SpellEffects(crate::SpellEffectSpec {
        additional_costs,
        targets,
        target_count_cost_increase: None,
        mode_choice: None,
        effects,
        duration,
        casting_restriction: None,
        variable_mana_requirement: None,
        variable_maximum: None,
        variable_definition: None,
        resolution_payment: None,
        resolution_sacrifice: None,
        resolution_object_choice: None,
    }) = ast
    else {
        return None;
    };
    additional_costs.is_empty().then_some(ModeSpec {
        targets,
        effects,
        duration,
    })
}

pub(crate) fn assemble(
    minimum: u16,
    maximum: u16,
    modes: Vec<ModeSpec>,
    allow_repetition: bool,
    commander_both: bool,
    contract: &'static str,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    let first = modes.first()?;
    let binds_chosen_x = modes.iter().any(|mode| {
        mode.targets
            .iter()
            .any(|target| target.count_binding == TargetCountBinding::ExactlyChosenX)
    });
    if binds_chosen_x
        && (minimum != 1
            || maximum != 1
            || allow_repetition
            || commander_both
            || !modes.iter().all(|mode| {
                matches!(
                    mode.targets.as_slice(),
                    [target] if target.count_binding == TargetCountBinding::ExactlyChosenX
                )
            }))
    {
        return None;
    }
    let staged = modes
        .iter()
        .any(|mode| crate::compiler_ordered_zones::inspected_hand_choice(&mode.effects).is_some());
    if staged && (minimum != 1 || maximum != 1 || allow_repetition || commander_both) {
        return None;
    }
    let mut ast = if staged {
        crate::ability_spec::spell_effects(Vec::new(), Vec::new(), None)
    } else {
        crate::ability_spec::spell_effects(
            first.targets.clone(),
            first.effects.clone(),
            first.duration.clone(),
        )
    };
    let AbilityAst::SpellEffects(spell) = &mut ast else {
        unreachable!("spell builder always returns a spell");
    };
    spell.mode_choice = Some(ModeChoiceSpec {
        allow_repetition,
        extension: crate::ModeChoiceExtension {
            choose_on_resolution: false,
            commander_both,
            spree_costs: Vec::new(),
            awaken: None,
            cleave: None,
            overload: None,
            escalate: None,
            entwine: None,
        },
        minimum,
        maximum,
        modes,
    });
    Some((ast, contract, contract))
}
