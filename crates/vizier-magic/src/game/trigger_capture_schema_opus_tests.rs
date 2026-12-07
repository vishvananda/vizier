use super::valid;
use crate::state::{ObjectReference, TypedValue};
use vizier_core::ObjectId;

pub(in crate::game) fn spell_payment_payload_requires_nonnegative_total() {
    let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000006f71", "name":"Generic Payment Observer", "layout":"normal", "type_line":"Creature", "power":"2", "toughness":"3", "oracle_text":"Opus — Whenever you cast an instant or sorcery spell, put a +1/+1 counter on this creature. If five or more mana was spent to cast that spell, put two +1/+1 counters on this creature instead."}).to_string();
    let pack = crate::CardPack::from_json_lines(&source).unwrap();
    let ability = &pack.catalog().abilities[0];
    let object = TypedValue::Object(ObjectReference::Live(ObjectId::from_parts(1, 1)));
    for count in [0, 4, 5, 6] {
        assert!(valid(
            ability,
            pack.catalog(),
            &[object.clone(), TypedValue::Integer(count.into())]
        ));
    }
    for values in [
        vec![],
        vec![object.clone()],
        vec![TypedValue::Integer(5.into()), object.clone()],
        vec![object.clone(), TypedValue::Integer((-1).into())],
        vec![
            object,
            TypedValue::Integer(5.into()),
            TypedValue::Integer(1.into()),
        ],
    ] {
        assert!(!valid(ability, pack.catalog(), &values));
    }
}
