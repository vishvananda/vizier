//! Compare actual TypeLine cloning with its former Vec representation.
//! Synthetic ID lists exercise storage, not catalog or state admission.
#[path = "../allocation.rs"]
mod allocation;

use std::hint::black_box;
use std::mem::size_of;

use serde_json::{Value, json};
use vizier_content_magic::{CardTypeId, SubtypeId, SupertypeId, TypeLine};

#[global_allocator]
static ALLOCATOR: allocation::Allocator = allocation::Allocator;

#[derive(Clone, Debug, PartialEq, Eq)]
struct VecTypeLine {
    supertypes: Vec<SupertypeId>,
    card_types: Vec<CardTypeId>,
    subtypes: Vec<SubtypeId>,
}

fn measure<T: Clone + PartialEq>(value: &T) -> Value {
    allocation::begin();
    let cloned = black_box(black_box(value).clone());
    let (calls, bytes, peak) = allocation::end();
    assert!(cloned == *value);
    json!({"calls": calls, "bytes": bytes, "peak_extra_live_bytes": peak})
}

fn row(lengths: [u32; 3]) -> Value {
    let legacy = VecTypeLine {
        supertypes: (0..lengths[0]).map(SupertypeId::from_index).collect(),
        card_types: (0..lengths[1]).map(CardTypeId::from_index).collect(),
        subtypes: (0..lengths[2]).map(SubtypeId::from_index).collect(),
    };
    let current = TypeLine {
        supertypes: legacy.supertypes.clone().into(),
        card_types: legacy.card_types.clone().into(),
        subtypes: legacy.subtypes.clone().into(),
    };
    assert_eq!(current.supertypes.as_slice(), legacy.supertypes);
    assert_eq!(current.card_types.as_slice(), legacy.card_types);
    assert_eq!(current.subtypes.as_slice(), legacy.subtypes);
    json!({"lengths": lengths, "vec": measure(&legacy), "type_list": measure(&current)})
}

fn main() {
    let rows = [0, 1, 2, 3, 4, 8, 12, 24, 128, 1025]
        .into_iter()
        .map(|length| [length; 3])
        .chain([[0, 1, 0], [1, 1, 1], [0, 2, 5]])
        .map(row)
        .collect::<Vec<_>>();
    println!("{}", serde_json::to_string_pretty(&json!({
        "note": "Allocation traffic and native header sizes for cloning actual TypeLine values versus the former three-Vec representation. Inputs are synthetic IDs used only for storage checks; no admission or CPU performance claim. Contents are checked outside the allocation window.",
        "type_line_header_bytes": size_of::<TypeLine>(),
        "vec_type_line_header_bytes": size_of::<VecTypeLine>(),
        "rows": rows,
    })).unwrap());
}
