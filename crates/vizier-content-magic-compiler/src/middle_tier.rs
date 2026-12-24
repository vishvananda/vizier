use std::collections::BTreeSet;
use std::fmt::Debug;

use vizier_rules::{Operation, Program};

use crate::{AbilityAst, AbilitySpec, CompiledCard, EffectSpec};

/// The middle-tier variants used by one successfully compiled card.
///
/// Each set records presence rather than occurrences so callers can derive an
/// exact cards-per-variant census without overweighting repeated abilities on
/// one Oracle identity.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MiddleTierUsage {
    pub ability_ast: BTreeSet<String>,
    pub effect_spec: BTreeSet<String>,
    pub action_kind: BTreeSet<String>,
}

impl MiddleTierUsage {
    #[must_use]
    pub fn from_card(card: &CompiledCard) -> Self {
        let mut usage = Self::default();
        for ability in card.all_abilities() {
            collect_ability_ast(&ability.ast, &mut usage.ability_ast);
            collect_ability_spec(&ability.spec, &mut usage.effect_spec);
            collect_program(&ability.program, &mut usage.action_kind);
            if let Some(condition) = &ability.condition_program {
                collect_program(condition, &mut usage.action_kind);
            }
            if let Some(adjustment) = &ability.activation_cost_adjustment {
                collect_program(&adjustment.program, &mut usage.action_kind);
            }
            if let Some(value) = &ability.static_value {
                collect_program(&value.program, &mut usage.action_kind);
            }
            for program in ability.target_bound_programs() {
                collect_program(program, &mut usage.action_kind);
            }
            if let Some(preparation) = &ability.payment_preparation_program {
                collect_program(preparation, &mut usage.action_kind);
            }
            if let Some(alternate) = &ability.payment_alternate_program {
                collect_program(alternate, &mut usage.action_kind);
            }
            for contribution in &ability.continuous_programs {
                collect_program(contribution, &mut usage.action_kind);
            }
            for mode in &ability.modes {
                collect_program(&mode.program, &mut usage.action_kind);
            }
            if let Some(count) = ability
                .spec
                .mode_choice
                .as_ref()
                .and_then(|choice| choice.extension.maximum_condition.as_ref())
                .and_then(crate::ModeCountSpec::program)
            {
                collect_program(count, &mut usage.action_kind);
            }
        }
        usage
    }
}

fn variant_name(value: &impl Debug) -> String {
    format!("{value:?}")
        .split(|character: char| !character.is_ascii_alphanumeric() && character != '_')
        .next()
        .unwrap_or_default()
        .to_owned()
}

fn collect_ability_ast(ast: &AbilityAst, variants: &mut BTreeSet<String>) {
    variants.insert(variant_name(ast));
    if let AbilityAst::StaticGrantAbility { granted, .. } = ast {
        collect_ability_ast(granted, variants);
    }
}

fn collect_ability_spec(spec: &AbilitySpec, variants: &mut BTreeSet<String>) {
    for effect in &spec.effects {
        collect_effect(effect, variants);
    }
    if let Some(payment) = &spec.resolution_payment {
        for effect in payment
            .preparation_effects
            .iter()
            .chain(&payment.alternate_effects)
        {
            collect_effect(effect, variants);
        }
    }
    if let Some(choice) = &spec.mode_choice {
        for mode in &choice.modes {
            for effect in &mode.effects {
                collect_effect(effect, variants);
            }
        }
    }
}

fn collect_effect(effect: &EffectSpec, variants: &mut BTreeSet<String>) {
    crate::effect_structure::walk_effects(effect, &mut |node| {
        // Count the actual effect verb, not the game-owned envelope.
        variants.insert(if let EffectSpec::Primitive(primitive) = node {
            variant_name(primitive)
        } else {
            variant_name(node)
        });
    });
}

fn collect_program(program: &Program, variants: &mut BTreeSet<String>) {
    collect_operations(&program.operations, variants);
}

#[cfg(test)]
#[path = "middle_tier_tests.rs"]
mod tests;

fn collect_operations(operations: &[Operation], variants: &mut BTreeSet<String>) {
    for operation in operations {
        match operation {
            Operation::ApplyAction { kind, .. } => {
                variants.insert(variant_name(kind));
            }
            Operation::If {
                then_operations,
                else_operations,
                ..
            } => {
                collect_operations(then_operations, variants);
                collect_operations(else_operations, variants);
            }
            Operation::ForEach { operations, .. } | Operation::Simultaneous { operations, .. } => {
                collect_operations(operations, variants);
            }
            _ => {}
        }
    }
}
