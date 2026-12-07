//! Modal authoring hashes retain the existing tags and printed branch order.
use super::{
    CanonicalHasher, hash_effect_duration, hash_effect_spec, hash_len, hash_mana_cost,
    hash_target_spec_predicate,
};

pub(super) fn hash_choice(hash: &mut CanonicalHasher, choice: Option<&crate::ModeChoiceSpec>) {
    match choice {
        Some(choice) => {
            hash.bool(true);
            hash.u32(u32::from(choice.minimum));
            hash.u32(u32::from(choice.maximum));
            if choice.extension.choose_on_resolution {
                hash.bytes(b"choose-modes-on-resolution-v1");
            }
            if choice.extension.commander_both {
                hash.tag(4);
            }
            if choice.extension.choose_on_resolution {
                hash.bytes(b"mode-resolution-choice-v1");
            }
            if choice.allow_repetition {
                hash.bytes(b"mode-repetition-v1");
            }
            if !choice.extension.spree_costs.is_empty() {
                hash.tag(3);
                hash_len(hash, choice.extension.spree_costs.len());
                for cost in &choice.extension.spree_costs {
                    hash_mana_cost(hash, cost);
                }
            }
            if let Some(cost) = &choice.extension.cleave {
                hash.tag(6);
                hash_mana_cost(hash, &cost.mana_cost);
                hash.bytes(cost.mechanic.as_bytes());
            }
            if let Some(cost) = &choice.extension.escalate {
                hash.tag(7);
                hash_mana_cost(hash, &cost.mana_cost);
                super::costs::hash(hash, &cost.additional_costs);
            }
            hash_len(hash, choice.modes.len());
            for mode in &choice.modes {
                hash_len(hash, mode.targets.len());
                for target in &mode.targets {
                    hash.u32(u32::from(target.minimum));
                    hash.u32(u32::from(target.maximum));
                    super::hash_target_count_binding(hash, target.count_binding);
                    hash_target_spec_predicate(hash, &target.predicate);
                    hash.bool(target.distinct);
                    hash.tag(match target.chooser {
                        crate::TargetChooser::AbilityController => 1,
                        crate::TargetChooser::AbilityControllerForEachOpponent => 3,
                        crate::TargetChooser::OpponentChosenByAbilityController => 2,
                    });
                }
                hash_len(hash, mode.effects.len());
                for effect in &mode.effects {
                    hash_effect_spec(hash, effect);
                }
                hash_effect_duration(hash, mode.duration.clone());
            }
        }
        None => hash.bool(false),
    }
}
