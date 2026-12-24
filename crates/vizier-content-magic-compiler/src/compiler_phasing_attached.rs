use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
};

#[cfg(test)]
use crate::AbilityAst;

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
        assert!(effects.is_empty());
        assert_eq!(
            ability.program,
            super::lower_attached_object_until_next_untap()
        );
    }
}
