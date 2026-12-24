use super::*;
use crate::model::RegistryEntry;
use crate::{SemanticRegistry, SubtypeId};

fn registry<K>(names: &[&str]) -> SemanticRegistry<K> {
    SemanticRegistry {
        storage: std::sync::Arc::new(crate::registry_storage::RegistryStorage::new(
            names
                .iter()
                .map(|name| RegistryEntry {
                    external_id: (*name).to_owned(),
                    schema_version: 1,
                })
                .collect(),
            names
                .iter()
                .enumerate()
                .map(|(index, name)| {
                    (
                        (*name).to_owned(),
                        vizier_core::DenseId::from_index(u32::try_from(index).unwrap()),
                    )
                })
                .collect(),
        )),
        marker: std::marker::PhantomData,
    }
}

pub(crate) fn changeling_unions_creature_types_preserves_other_types_and_is_idempotent() {
    let mut catalog = crate::load_cardpack(include_bytes!(
        "../../../fixtures/cardpacks/vertical-slice.vzc"
    ))
    .unwrap()
    .catalog;
    catalog.registries.keywords = registry(&["Changeling"]);
    // Deliberately not sorted by name, with both a land type and an existing creature type.
    catalog.registries.subtypes = registry(&["Soldier", "Desert", "Cat", "Elf"]);
    let id = SubtypeId::from_index;
    let mut types = TypeLine {
        supertypes: [].into(),
        card_types: [].into(),
        subtypes: [id(1), id(0)].into(),
    };
    let original = types.clone();
    apply_changeling(&catalog, &mut types, &[]);
    assert_eq!(types, original, "no keyword, no extra types");
    let keyword = KeywordAbilityId::from_index(0);
    apply_changeling(&catalog, &mut types, &[keyword]);
    assert_eq!(types.subtypes, vec![id(0), id(1), id(2), id(3)]);
    let once = types.clone();
    apply_changeling(&catalog, &mut types, &[keyword]);
    assert_eq!(types, once, "rederiving types must not duplicate them");
}

#[test]
fn indexed_creature_types_keep_exact_pinned_membership() {
    for name in crate::CREATURE_SUBTYPES.lines() {
        assert!(crate::is_creature_subtype(name), "{name}");
        assert!(!crate::is_creature_subtype(&name.to_lowercase()), "{name}");
        assert!(!crate::is_creature_subtype(&format!("{name} ")), "{name}");
    }
    for value in ["", "Swamp", "Aura", "Enchanted creature", "Unknown"] {
        assert!(!crate::is_creature_subtype(value), "{value}");
    }
}

/// The names are the ones that a type line prints: with a straight
/// apostrophe, and with the types of the Star Trek Update Bulletin.
#[test]
fn creature_types_have_their_printed_names() {
    for name in ["C'tan", "Shi'ar", "Jem'Hadar", "Vau-N'Akat", "Q", "Officer"] {
        assert!(crate::is_creature_subtype(name), "{name}");
    }
    assert!(!crate::CREATURE_SUBTYPES.contains('\u{2019}'));
}
