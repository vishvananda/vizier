//! Canonical authoring hash for the collect-evidence payment contract.
use vizier_core::CanonicalHasher;

pub(super) fn hash(
    hash: &mut CanonicalHasher,
    exile_event_card: bool,
    minimum_mana_value: u16,
    reflexive: Option<&crate::compiler_collect_evidence::ReflexiveSpec>,
) {
    hash.tag(if exile_event_card { 31 } else { 21 });
    hash.u32(u32::from(minimum_mana_value));
    hash.bool(reflexive.is_some());
    if let Some(value) = reflexive {
        hash.u32(value.ordinal);
        crate::hash::hash_ability_ast(hash, &value.ability);
    }
}
