use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
};

use crate::{AbilityAst, EffectRecipient, EffectSpec, PhasingReturn};

pub(crate) fn phasing(
    activation: crate::ActivationSpec,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: Vec::new(),
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::Phasing {
                recipient: crate::PhasingSubject::Individual(EffectRecipient::AttachedObject),
                return_condition: PhasingReturn::NextUntap,
            }],
            duration: None,
        },
        "activated.attached_creature_phases_out_until_next_untap",
        "phasing.attached_creature_until_next_untap",
    )
}

pub(super) fn lower_attached_object_until_next_untap() -> Program {
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::PhaseOutAttachedObjectUntilNextUntap,
        )]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::PhaseOutAttachedObjectUntilNextUntap,
                inputs: Vec::new(),
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn attached_creature_phasing_compiles_to_unconditional_next_untap() {
        let compiled = crate::compiler_activated_tests::compile_activation_fixture(
            "Enchant creature\n{U}{U}: Enchanted creature phases out.",
            "Enchantment — Aura",
        );
        let ability = compiled
            .abilities
            .iter()
            .find(|ability| ability.spec.kind == crate::AbilityKind::Activated)
            .expect("Vanishing activation");
        let AbilityAst::ActivatedEffects {
            targets, effects, ..
        } = &ability.ast
        else {
            panic!("activated effect")
        };
        assert!(targets.is_empty());
        assert_eq!(
            effects.as_slice(),
            [EffectSpec::Phasing {
                recipient: crate::PhasingSubject::Individual(EffectRecipient::AttachedObject),
                return_condition: PhasingReturn::NextUntap
            }]
        );
        assert_eq!(
            ability.syntax_form,
            "activated.attached_creature_phases_out_until_next_untap"
        );
        assert_eq!(
            ability.mechanic_id,
            "phasing.attached_creature_until_next_untap"
        );
    }
}
