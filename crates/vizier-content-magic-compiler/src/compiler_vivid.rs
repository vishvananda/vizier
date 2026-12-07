//! Vivid is an ability word; only the following instruction has rules meaning.
use crate::{AbilityAst, EffectRecipient, EffectSpec, NumberExpr, NumberQuery};
use vizier_rules::Program;

pub(super) fn color_mana(
    mut activation: crate::ActivationSpec,
) -> (AbilityAst, &'static str, &'static str) {
    activation.mana_ability = true;
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: Vec::new(),
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::ControlledColorsMana],
            duration: None,
        },
        "activated.vivid_mana",
        "vivid.mana",
    )
}

pub(super) fn entry_draw() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::compiler_triggers::source_zone_change_effect_ast(
            None,
            Some(crate::AbilityZone::Battlefield),
            EffectSpec::Primitive(crate::EffectPrimitive::Draw {
                count: NumberExpr::Extension(NumberQuery::ControlledPermanentColorCount),
                recipient: EffectRecipient::AbilityController,
            }),
        ),
        "trigger.vivid_draw",
        "vivid.draw",
    )
}

pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    match effect {
        EffectSpec::ControlledColorsMana => Some(vizier_content_magic::vivid::mana()),
        EffectSpec::Primitive(crate::EffectPrimitive::Draw {
            count: NumberExpr::Extension(NumberQuery::ControlledPermanentColorCount),
            recipient: EffectRecipient::AbilityController,
        }) => Some(vizier_content_magic::vivid::draw()),
        _ => None,
    }
}

pub(super) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    match effect {
        EffectSpec::ControlledColorsMana => hash.bytes(b"mana.controlled-permanent-colors-v1"),
        _ => return false,
    }
    true
}

#[cfg(test)]
#[path = "compiler_vivid_tests.rs"]
pub(crate) mod tests;
