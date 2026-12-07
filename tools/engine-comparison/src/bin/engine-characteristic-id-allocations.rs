//! Storage-only diagnostic; synthetic IDs do not imply catalog admission.
#[path = "../allocation.rs"]
mod allocation;

use serde_json::{Value, json};
use std::hint::black_box;
use std::mem::{align_of, size_of};
use vizier_content_magic::{AbilityDefId, CardNameId, ColorSet, KeywordAbilityId, TypeLine, TypeList};
use vizier_magic::state::{CopiableValues, CurrentCharacteristics};

#[global_allocator]
static ALLOCATOR: allocation::Allocator = allocation::Allocator;

fn values(abilities: &[AbilityDefId], keywords: &[KeywordAbilityId]) -> CopiableValues {
    CopiableValues {
        mana_cost: None,
        name: CardNameId::from_index(0),
        colors: ColorSet::default(),
        type_line: TypeLine {
            supertypes: TypeList::default(),
            card_types: TypeList::default(),
            subtypes: TypeList::default(),
        },
        abilities: abilities.iter().copied().collect(),
        keywords: keywords.iter().copied().collect(),
        power: None,
        toughness: None,
        loyalty: None,
        defense: None,
    }
}

fn measure<T: PartialEq>(expected: &T, make: impl FnOnce() -> T) -> Value {
    allocation::begin();
    let result = black_box(make());
    let (calls, bytes, peak) = allocation::end();
    assert!(result == *expected);
    json!({"calls": calls, "bytes": bytes, "peak_extra_live_bytes": peak})
}

fn row(length: u32) -> Value {
    let abilities: Vec<_> = (0..length)
        .map(|i| AbilityDefId::from_index((i * 7 + 1) % 13))
        .collect();
    let keywords: Vec<_> = (0..length)
        .map(|i| KeywordAbilityId::from_index((i * 11 + 3) % 17))
        .collect();
    let original = values(&abilities, &keywords);
    let legacy = (abilities, keywords);
    assert_eq!(original.abilities.as_slice(), legacy.0);
    assert_eq!(original.keywords.as_slice(), legacy.1);
    assert_eq!(original.abilities.spilled(), length > 2);
    assert_eq!(original.keywords.spilled(), length > 2);
    let cloned = measure(&original, || black_box(&original).clone());
    let constructed = measure(&original, || {
        values(black_box(&legacy.0), black_box(&legacy.1))
    });
    let vec_clone = measure(&legacy, || black_box(&legacy).clone());
    if length <= 2 {
        assert_eq!(cloned["calls"], 0);
        assert_eq!(constructed["calls"], 0);
    } else {
        assert_eq!(cloned, vec_clone);
        assert_eq!(constructed, vec_clone);
    }
    json!({"length_per_list": length, "vec_clone": vec_clone,
           "copiable_clone": cloned, "copiable_construction": constructed})
}

fn main() {
    let rows: Vec<_> = [0, 1, 2, 3, 4, 8, 24, 128, 1025]
        .into_iter()
        .map(row)
        .collect();
    println!("{}", serde_json::to_string_pretty(&json!({
        "scope": "Construction and clone allocation counts for actual CopiableValues, versus cloning its former two Vec ID lists. Empty type lists and scalar fields allocate nothing. Synthetic IDs exercise ordered duplicates and spill without claiming rules admission, retained-game memory or CPU speed.",
        "layout": {
            "list_header_bytes": size_of::<TypeList<AbilityDefId>>(),
            "vec_header_bytes": size_of::<Vec<AbilityDefId>>(),
            "list_alignment_bytes": align_of::<TypeList<AbilityDefId>>(),
            "vec_alignment_bytes": align_of::<Vec<AbilityDefId>>(),
            "copiable_values_bytes": size_of::<CopiableValues>(),
            "current_characteristics_bytes": size_of::<CurrentCharacteristics>(),
        },
        "rows": rows,
    })).unwrap());
}
