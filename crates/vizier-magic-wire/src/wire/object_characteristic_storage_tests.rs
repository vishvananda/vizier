use super::*;
use vizier_content_magic::{AbilityDefId, CardNameId, ColorSet, KeywordAbilityId, TypeLine};
use vizier_core::{CanonicalEncode, CanonicalHasher, Hash256};

fn hash(current: &CurrentCharacteristics) -> Hash256 {
    let mut hash = CanonicalHasher::new(b"characteristic-id-storage-test");
    current.encode_canonical(&mut hash);
    hash.finish()
}

#[test]
fn characteristic_id_sequences_survive_inline_storage_spill_and_wire() {
    for length in [0, 1, 2, 3, 8, 24, 128] {
        let abilities: Vec<_> = (0..length)
            .map(|i| AbilityDefId::from_index((i * 7 + 1) % 13))
            .collect();
        let keywords: Vec<_> = (0..length)
            .map(|i| KeywordAbilityId::from_index((i * 11 + 3) % 17))
            .collect();
        let copiable = CopiableValues {
            mana_cost: None,
            name: CardNameId::from_index(3),
            colors: ColorSet::default(),
            type_line: TypeLine {
                supertypes: vizier_content_magic::TypeList::default(),
                card_types: vizier_content_magic::TypeList::default(),
                subtypes: vizier_content_magic::TypeList::default(),
            },
            abilities: abilities.iter().copied().collect(),
            keywords: keywords.iter().copied().collect(),
            power: None,
            toughness: None,
            loyalty: None,
            defense: None,
        };
        let current = CurrentCharacteristics {
            name: copiable.name,
            colors: copiable.colors,
            type_line: copiable.type_line.clone(),
            abilities: copiable.abilities.clone(),
            keywords: copiable.keywords.clone(),
            controller: None,
            power: None,
            toughness: None,
            base: None,
            loyalty: None,
            defense: None,
            text_substitutions: vec![],
            mana_replacements: vec![],
            landwalk_land_types: vec![],
            landwalk_snow_land_types: vec![],
        };
        let wire = encode_copiable(&copiable);
        assert_eq!(
            wire.abilities,
            abilities
                .iter()
                .copied()
                .map(encode_ability_definition_id)
                .collect::<Vec<_>>()
        );
        assert_eq!(
            wire.keywords,
            keywords
                .iter()
                .copied()
                .map(encode_keyword_ability_id)
                .collect::<Vec<_>>()
        );
        assert_eq!(decode_copiable(wire).unwrap(), copiable);
        assert_eq!(
            decode_characteristics(encode_characteristics(&current)).unwrap(),
            current
        );

        // Storage capacity cannot become a wire or canonical fact.
        let mut spare = current.clone();
        spare.abilities.reserve(129);
        spare.keywords.reserve(129);
        assert_eq!(hash(&spare), hash(&current));
        assert_eq!(
            encode_characteristics(&spare),
            encode_characteristics(&current)
        );
        assert_eq!(spare.abilities, abilities);
        assert_eq!(spare.keywords, keywords);

        if length > 1 {
            spare.abilities.reverse();
            assert_ne!(hash(&spare), hash(&current));
            spare.abilities.clone_from(&current.abilities);
            spare.abilities.push(current.abilities[0]);
            assert_ne!(hash(&spare), hash(&current));
            assert_eq!(current.abilities, abilities);
        }
    }
}
