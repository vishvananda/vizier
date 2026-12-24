use super::{AbilityTrait, CanonicalHasher, ability_trait_tag, hash_len};
pub(super) fn hash_traits(
    hash: &mut CanonicalHasher,
    traits: &std::collections::BTreeSet<AbilityTrait>,
) {
    hash_len(hash, traits.len());
    for value in traits {
        hash.tag(ability_trait_tag(*value));
        if let AbilityTrait::LevelRange { minimum, maximum } = value {
            hash.u32(*minimum);
            hash.bool(maximum.is_some());
            if let Some(maximum) = maximum {
                hash.u32(*maximum);
            }
        }
        if let AbilityTrait::ClassLevel(level) = value {
            hash.u32(*level);
        }
        if let AbilityTrait::TriggerTimesEachTurn(uses) = value {
            hash.u32(*uses);
        }
    }
}
