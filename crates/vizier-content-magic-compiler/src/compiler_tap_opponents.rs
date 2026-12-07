//! Opponent-wide tapping uses the canonical object-set selector and tap action.
use crate::{AbilityAst, EffectRecipient, EffectSpec};

pub(crate) fn tap_opponents_creatures() -> (AbilityAst, &'static str, &'static str) {
    let selector = crate::compiler_object_set::creature_selector(
        None,
        Some(EffectRecipient::OpponentsOfAbilityController),
    );
    (
        crate::ability_spec::spell_effects(
            Vec::new(),
            vec![EffectSpec::SetChosenObjectsTapped {
                tapped: Some(true),
                selector: Some(selector),
                combat_roles: Vec::new(),
                restrict_next_untap: false,
            }],
            None,
        ),
        "spell.tap_opponents_creatures",
        "permanent.tap_object_set",
    )
}
