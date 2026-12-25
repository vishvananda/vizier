use super::*;
use crate::{AbilityDefId, AbilityLink, AbilityLinkRole, AbilityOwner, CardDefId, CardNameId};

fn catalog() -> DefinitionCatalog {
    crate::test_packs::slice().catalog
}

fn local_id() -> crate::LocalCardId {
    crate::LocalCardId {
        namespace: "00000000-0000-4000-8000-000000000001".into(),
        card: "00000000-0000-4000-8000-000000000002".into(),
        revision: 1,
    }
}

fn addition(base: &DefinitionCatalog) -> CardDefinition {
    let mut card = base.cards[0].clone();
    card.id = CardDefId::from_index(u32::try_from(base.cards.len()).unwrap());
    card.oracle_id.clear();
    card.local_id = Some(local_id());
    card
}

fn full(assembler: &CatalogAssembler) -> Result<DefinitionCatalog, CatalogError> {
    let mut reference = CatalogAssembler::from_catalog(assembler.catalog.clone());
    reference.indexed_prefix = None;
    reference.finish()
}

#[test]
fn appended_indexes_match_reconstruction_and_preserve_first_entries() {
    let base = catalog();
    let clone = base.clone();
    assert!(std::sync::Arc::ptr_eq(&base.indexes, &clone.indexes));
    let mut builder = CatalogAssembler::from_catalog(clone);
    assert_eq!(
        builder.indexed_prefix,
        Some((base.cards.len(), base.abilities.len()))
    );
    let card = addition(&base);
    let name = card.name;
    builder.push_card(card);
    let mut ability = base.abilities[0].clone();
    ability.id = AbilityDefId::from_index(u32::try_from(base.abilities.len()).unwrap());
    ability.link = None;
    let owner = ability.owner;
    let ordinal = ability.ordinal;
    builder.push_ability(ability);
    let expected = full(&builder).unwrap();
    let actual = builder.finish().unwrap();
    assert_eq!(actual, expected);
    assert_eq!(actual.canonical_hash(), expected.canonical_hash());
    assert_eq!(
        actual.definition_for_name(name),
        base.definition_for_name(name)
    );
    assert_eq!(
        actual.ability_on_owner(owner, ordinal),
        base.ability_on_owner(owner, ordinal)
    );
    assert!(actual.indexes.matches(&actual.cards, &actual.abilities));
    actual.validate_indexes().unwrap();
    // Reopening a second extension retains the newly indexed local identity.
    let mut next = CatalogAssembler::from_catalog(actual);
    let mut duplicate = addition(&next.catalog);
    duplicate.id = CardDefId::from_index(u32::try_from(next.card_count()).unwrap());
    next.push_card(duplicate);
    assert_eq!(full(&next), Err(CatalogError::DuplicateOracleId));
    assert_eq!(next.finish(), Err(CatalogError::DuplicateOracleId));
}

#[test]
fn a_linked_role_names_the_first_ability_of_its_owner_and_group() {
    let base = catalog();
    let link = |group, role| Some(crate::AbilityLink { group, role });
    let (reference, custom) = (AbilityLinkRole::LinkedReference, AbilityLinkRole::Custom(1));
    let mut builder = CatalogAssembler::from_catalog(base.clone());
    let mut ids = Vec::new();
    for linked in [
        link(7001, reference),
        link(7001, custom),
        link(7001, custom),
        link(7002, reference),
    ] {
        let mut ability = base.abilities[0].clone();
        let index = u32::try_from(base.abilities.len() + ids.len()).unwrap();
        ability.id = AbilityDefId::from_index(index);
        ability.link = linked;
        ids.push(ability.id);
        builder.push_ability(ability);
    }
    let actual = builder.finish().unwrap();
    assert_eq!(
        actual.linked_ability_with_role(ids[0], custom),
        Some(ids[1])
    );
    assert_eq!(
        actual.linked_ability_with_role(ids[2], reference),
        Some(ids[0])
    );
    assert_eq!(actual.linked_ability_with_role(ids[3], custom), None);
    assert_eq!(
        actual.linked_ability_with_role(ids[3], reference),
        Some(ids[3])
    );
}

#[test]
fn incremental_indexes_preserve_refusal_and_owner_error_order() {
    let mut base = catalog();
    base.abilities[0].link = Some(AbilityLink {
        group: u32::MAX,
        role: AbilityLinkRole::Pair,
    });
    let base = CatalogAssembler::from_catalog(base).finish().unwrap();
    for mutation in 0..7 {
        let mut builder = CatalogAssembler::from_catalog(base.clone());
        let mut card = addition(&base);
        match mutation {
            0 => {
                card.local_id = None;
                card.oracle_id.clone_from(&base.cards[0].oracle_id);
            }
            1 => card.id = CardDefId::from_index(0),
            2 => card.local_id.as_mut().unwrap().revision = 0,
            3 => card.oracle_id = "ambiguous-local".into(),
            4..=6 => {}
            _ => unreachable!(),
        }
        builder.push_card(card);
        if mutation >= 4 {
            let mut ability = base.abilities[0].clone();
            ability.id = AbilityDefId::from_index(u32::try_from(base.abilities.len()).unwrap());
            if mutation >= 5 {
                ability.owner = AbilityOwner::Face(FaceDefId::from_index(u32::MAX));
            }
            builder.push_ability(ability);
        }
        if mutation == 6 {
            // Bad owner must win over a duplicate identity.
            let mut duplicate = base.cards[0].clone();
            duplicate.id = CardDefId::from_index(u32::try_from(builder.card_count()).unwrap());
            builder.push_card(duplicate);
        }
        let expected = full(&builder);
        assert!(expected.is_err(), "mutation {mutation}");
        assert_eq!(builder.finish(), expected, "mutation {mutation}");
    }
}

#[test]
fn arbitrary_row_edits_invalidate_index_binding_and_rebuild() {
    let base = catalog();
    for mutation in 0..4 {
        let mut changed = base.clone();
        match mutation {
            0 => changed.cards[0].oracle_id = "00000000-0000-4000-8000-123456789abc".into(),
            1 => changed.cards[0].name = CardNameId::from_index(u32::MAX),
            2 => changed.abilities[0].ordinal = u32::MAX,
            3 => {
                changed.abilities[0].link = Some(AbilityLink {
                    group: u32::MAX,
                    role: AbilityLinkRole::Pair,
                });
            }
            _ => unreachable!(),
        }
        assert!(!changed.indexes.matches(&changed.cards, &changed.abilities));
        assert_eq!(
            changed.validate_indexes(),
            Err(CatalogError::InvalidReference)
        );
        let builder = CatalogAssembler::from_catalog(changed);
        assert!(builder.indexed_prefix.is_none());
        let repaired = builder.finish().unwrap();
        assert!(
            repaired
                .indexes
                .matches(&repaired.cards, &repaired.abilities)
        );
        repaired.validate_indexes().unwrap();
    }
    // A mutable borrow without a value change also detaches, then validates
    // through full reconstruction. The old immutable clone remains bound.
    let mut unchanged = base.clone();
    let _ = unchanged.cards.as_mut_slice();
    assert!(
        !unchanged
            .indexes
            .matches(&unchanged.cards, &unchanged.abilities)
    );
    unchanged.validate_indexes().unwrap();
    assert!(base.indexes.matches(&base.cards, &base.abilities));
}
