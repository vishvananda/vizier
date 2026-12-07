//! CR 702.171: a sorcery-speed total-power tap cost and a timed designation.
use crate::{AbilityAst, AdditionalCostSpec, EffectSpec, ManaCostExpr};
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind, Register, ValueType};

pub(crate) fn saddle(minimum_power: u16) -> (AbilityAst, &'static str, &'static str) {
    let mut activation = crate::ability_spec::ordinary_activation(
        ManaCostExpr {
            symbols: Vec::new(),
        },
        false,
    );
    activation.timing = crate::ActivationTiming::Sorcery;
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: vec![AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::TapCreaturesTotalPower {
                    minimum_power,
                    exclude_source: true,
                },
            )],
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::BecomeSaddled],
            duration: None,
        },
        "keyword.saddle",
        "object.saddle",
    )
}

pub(super) fn lower_effect(effect: &EffectSpec, kind: crate::AbilityKind) -> Option<Program> {
    if !matches!(effect, EffectSpec::BecomeSaddled) {
        return None;
    }
    let target = Register::new(0, ValueType::Target);
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: if kind == crate::AbilityKind::Triggered {
            ProgramKind::TriggerResolution
        } else {
            ProgramKind::Resolution
        },
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities: std::collections::BTreeSet::from([Capability::CoreAction(
            ActionKind::BecomeSaddled,
        )]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::BecomeSaddled,
                inputs: vec![target],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}

#[cfg(test)]
#[path = "compiler_saddle_tests.rs"]
pub(crate) mod tests;
