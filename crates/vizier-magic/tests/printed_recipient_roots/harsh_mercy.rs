use crate::type_choices::exercise;
use vizier_magic_wire::state::ZoneKind;

#[test]
fn both_recipients_resolve_the_complement_without_regeneration() {
    exercise(
        include_str!("harsh_mercy.jsonl"),
        "dcd65c9b-4aaa-42af-869f-de179ae57c9f",
        "bc71ebf6-2056-41f7-be35-b2e5c34afa99",
        3,
        ZoneKind::Battlefield,
    );
}
