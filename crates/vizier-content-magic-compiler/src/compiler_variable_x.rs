//! Standalone Oracle clauses that constrain a spell's X rather than describe
//! an effect. Each one attaches a typed constraint to the face's spell ability
//! instead of compiling to its own ability.

use crate::{
    AbilityAst, AbilityKind, AbilitySpec, SpellEffectSpec, VariableDefinition, VariableMaximum,
};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct VariableConstraints {
    pub(super) maximum: Option<VariableMaximum>,
    pub(super) definition: Option<VariableDefinition>,
}

impl VariableConstraints {
    const fn is_empty(self) -> bool {
        self.maximum.is_none() && self.definition.is_none()
    }
}

#[path = "compiler_variable_syntax.rs"]
pub(crate) mod syntax;

/// Records `constraints` on the face's spell ability, promoting a plain
/// effect list to a spell spec when it does not already carry one.
pub(super) fn apply(ast: AbilityAst, constraints: VariableConstraints) -> AbilityAst {
    if constraints.is_empty() {
        return ast;
    }
    if let AbilityAst::SpellEffects(mut spell) = ast {
        spell.variable_maximum = constraints.maximum.or(spell.variable_maximum);
        spell.variable_definition = constraints.definition.or(spell.variable_definition);
        return AbilityAst::SpellEffects(spell);
    }
    let spec = AbilitySpec::from_ast(&ast);
    if spec.kind != AbilityKind::Spell {
        return ast;
    }
    AbilityAst::SpellEffects(SpellEffectSpec {
        additional_costs: spec.additional_costs,
        targets: spec.targets,
        target_count_cost_increase: spec.target_count_cost_increase,
        mode_choice: spec.mode_choice,
        effects: spec.effects,
        duration: spec.duration,
        casting_restriction: None,
        variable_mana_requirement: spec.variable_mana_requirement,
        variable_maximum: constraints.maximum.or(spec.variable_maximum),
        variable_definition: constraints.definition.or(spec.variable_definition),
        resolution_payment: spec.resolution_payment.map(Box::new),
        resolution_sacrifice: spec.resolution_sacrifice.map(Box::new),
        resolution_object_choice: spec.resolution_object_choice.map(Box::new),
    })
}
