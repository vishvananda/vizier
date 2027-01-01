use crate::type_choices::exercise;
use vizier_magic_wire::state::ZoneKind;

#[test]
fn both_recipients_return_the_union_under_each_owner() {
    exercise(
        include_str!("patriarchs_bidding.jsonl"),
        "25fc3bc2-d852-4f52-9adb-c7e35c06f3af",
        "56719f6a-1a6c-4c0a-8d21-18f7d7350b68",
        5,
        ZoneKind::Graveyard,
    );
}
