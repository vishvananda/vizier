use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::parse_input;

const CHOSEN_BASIC_LAND_TYPE_AURA: &str =
    include_str!("testdata/chosen-basic-land-type-aura-all-options-original.mtg");

#[test]
fn operations_are_directly_typed() {
    let input = parse_input(CHOSEN_BASIC_LAND_TYPE_AURA, "chosen-terrain.mtg")
        .expect("chosen basic land type Aura");
    let Some(proto::local_definition::Kind::Card(card)) = &input.definitions[0].kind else {
        panic!("chosen type Aura")
    };
    assert_eq!(
        card.abilities[1].operations[0].operation_key,
        "enters_choose_basic_land_type"
    );
    assert_eq!(
        card.abilities[2].operations[0].operation_key,
        "static_attached_chosen_basic_land_type"
    );
    assert_eq!(card.abilities[2].operations[0].operands.len(), 1);
}
