use super::with_effective_ordinals;
use vizier_content_magic::{AbilityDefId, DefinitionCatalog};

fn catalog(ordinals: &[u32]) -> DefinitionCatalog {
    let pack = crate::CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cards/vertical-slice.jsonl"
    )))
    .unwrap();
    let mut catalog = pack.catalog().clone();
    let template = catalog.abilities.iter().next().unwrap().clone();
    // This lookup fixture varies identity/ordinal relationships directly.
    // Full engine tests retain the admitted grant, craft and imprint cases.
    catalog.abilities = ordinals
        .iter()
        .enumerate()
        .map(|(index, ordinal)| {
            let mut ability = template.clone();
            ability.id = AbilityDefId::from_index(u32::try_from(index).unwrap());
            ability.ordinal = *ordinal;
            ability.static_contributions.clear();
            ability
        })
        .collect::<Vec<_>>()
        .into();
    catalog
}

fn identities(
    catalog: &DefinitionCatalog,
    ids: &[AbilityDefId],
    intrinsic: &[AbilityDefId],
) -> Vec<(u32, AbilityDefId)> {
    with_effective_ordinals(catalog, ids, intrinsic)
        .unwrap()
        .map(|(ordinal, ability)| (ordinal, ability.id))
        .collect()
}

#[test]
fn printed_lookup_preserves_order_and_missing_definition_filtering() {
    let catalog = catalog(&[7, 2, 9]);
    let ids = [0, 99, 1, 2].map(AbilityDefId::from_index);
    assert_eq!(
        identities(&catalog, &ids, &ids),
        [(7, ids[0]), (2, ids[2]), (9, ids[3])]
    );
    let mut abilities = with_effective_ordinals(&catalog, &ids, &ids).unwrap();
    assert_eq!(abilities.size_hint(), (0, Some(4)));
    assert_eq!(abilities.next().map(|(ordinal, _)| ordinal), Some(7));
    assert_eq!(
        abilities.find(|(ordinal, _)| *ordinal == 2).unwrap().1.id,
        ids[2]
    );
    assert_eq!(abilities.next().map(|(ordinal, _)| ordinal), Some(9));
    assert!(abilities.next().is_none());
    assert!(abilities.next().is_none());
    assert!(identities(&catalog, &[], &[]).is_empty());
}

#[test]
fn collisions_and_duplicate_grants_keep_distinct_effective_ordinals() {
    let catalog = catalog(&[0, 0, 2]);
    let ids = [0, 1, 2].map(AbilityDefId::from_index);
    assert_eq!(
        identities(&catalog, &ids, &ids),
        [(0, ids[0]), (1, ids[1]), (2, ids[2])]
    );
    let granted = [ids[1], ids[2], ids[1]];
    assert_eq!(
        identities(&catalog, &granted, &[ids[2]]),
        [(0, ids[1]), (2, ids[2]), (1, ids[1])]
    );
    let granted = [ids[1], ids[0], ids[1]];
    let selected = with_effective_ordinals(&catalog, &granted, &[ids[0]])
        .unwrap()
        .filter_map_collect(|(ordinal, ability)| (ability.id == ids[1]).then_some(ordinal));
    // The omitted intrinsic ability still reserves ordinal zero.
    assert_eq!(selected, [1, 2]);
}

#[test]
fn long_printed_lists_keep_their_order_across_the_borrowed_bound() {
    let ordinals = (0..12).rev().collect::<Vec<_>>();
    let catalog = catalog(&ordinals);
    let ids = (0..12).map(AbilityDefId::from_index).collect::<Vec<_>>();
    for length in 0..=ids.len() {
        assert_eq!(
            identities(&catalog, &ids[..length], &ids[..length]),
            ordinals[..length]
                .iter()
                .copied()
                .zip(ids[..length].iter().copied())
                .collect::<Vec<_>>()
        );
    }
}
