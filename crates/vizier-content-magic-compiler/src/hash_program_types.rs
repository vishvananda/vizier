//! Canonical hashing for card and mana types used by compiler-owned programs.

use super::CanonicalHasher;

pub(super) fn hash_ability_kind(hash: &mut CanonicalHasher, kind: crate::AbilityKind) {
    hash.tag(match kind {
        crate::AbilityKind::Spell => 1,
        crate::AbilityKind::Activated => 2,
        crate::AbilityKind::Triggered => 3,
        crate::AbilityKind::Static => 4,
    });
}

pub(crate) fn hash_permanent_types(hash: &mut CanonicalHasher, types: &[crate::PermanentType]) {
    super::hash_len(hash, types.len());
    for permanent_type in types {
        hash_permanent_type(hash, *permanent_type);
    }
}

pub(crate) fn hash_mana_cost(hash: &mut CanonicalHasher, mana_cost: &crate::ManaCostExpr) {
    super::hash_len(hash, mana_cost.symbols.len());
    for symbol in &mana_cost.symbols {
        hash_mana_symbol(hash, symbol);
    }
}

fn hash_mana_symbol(hash: &mut CanonicalHasher, symbol: &crate::ManaSymbol) {
    match symbol {
        crate::ManaSymbol::Generic(value) => {
            hash.tag(1);
            hash.u32(*value);
        }
        crate::ManaSymbol::Kind(kind) => {
            hash.tag(2);
            hash_mana_kind(hash, *kind);
        }
        crate::ManaSymbol::Variable => hash.tag(3),
        crate::ManaSymbol::Snow => hash.tag(4),
        crate::ManaSymbol::Hybrid(left, right) => {
            hash.tag(5);
            hash_mana_kind(hash, *left);
            hash_mana_kind(hash, *right);
        }
        crate::ManaSymbol::Phyrexian(kind) => {
            hash.tag(6);
            hash_mana_kind(hash, *kind);
        }
        crate::ManaSymbol::GenericHybrid(value, kind) => {
            hash.tag(7);
            hash.tag(*value);
            hash_mana_kind(hash, *kind);
        }
        crate::ManaSymbol::PhyrexianHybrid(left, right) => {
            hash.tag(17);
            hash_mana_kind(hash, *left);
            hash_mana_kind(hash, *right);
        }
    }
}

/// Reserved beyond the six single mana-kind tags for a multi-kind set.
const MANA_KIND_SET_TAG: u8 = 7;

pub(super) fn hash_mana_kind(hash: &mut CanonicalHasher, kind: crate::ManaKind) {
    hash.tag(match kind {
        crate::ManaKind::White => 1,
        crate::ManaKind::Blue => 2,
        crate::ManaKind::Black => 3,
        crate::ManaKind::Red => 4,
        crate::ManaKind::Green => 5,
        crate::ManaKind::Colorless => 6,
    });
}

pub(super) fn hash_optional_mana_kind_set(
    hash: &mut CanonicalHasher,
    kind: Option<crate::ManaKindSet>,
) {
    match kind {
        // A single kind hashes exactly as it did before restrictions
        // became sets.
        Some(kinds) => {
            hash.bool(true);
            if let Some(kind) = kinds.single_kind() {
                hash_mana_kind(hash, kind);
            } else {
                hash.tag(MANA_KIND_SET_TAG);
                hash.tag(kinds.bits());
            }
        }
        None => hash.bool(false),
    }
}

pub(super) fn hash_basic_land_type(hash: &mut CanonicalHasher, subtype: crate::BasicLandType) {
    hash.tag(match subtype {
        crate::BasicLandType::Plains => 1,
        crate::BasicLandType::Island => 2,
        crate::BasicLandType::Swamp => 3,
        crate::BasicLandType::Mountain => 4,
        crate::BasicLandType::Forest => 5,
    });
}

pub(super) fn hash_permanent_type(
    hash: &mut CanonicalHasher,
    permanent_type: crate::PermanentType,
) {
    hash.tag(match permanent_type {
        crate::PermanentType::Artifact => 1,
        crate::PermanentType::Creature => 2,
        crate::PermanentType::Enchantment => 3,
        crate::PermanentType::Land => 4,
        crate::PermanentType::Planeswalker => 5,
    });
}
