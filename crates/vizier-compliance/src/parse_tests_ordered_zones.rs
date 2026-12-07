use super::{parse_input, proto};
use crate::ComplianceErrorKind;

const ACTIVATED_EXILE_SOURCE_MOVE_REGION: &str =
    include_str!("testdata/parse-activated-exile-source.mtg");

#[test]
fn choice_lists_accept_aliases_and_positive_ordinals_without_guessing_order() {
    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/sets/ATQ/tetravus-create-first.mtg"
    ));
    let input = parse_input(source, "ordered-choices.mtg").expect("choice lists");
    let lists = input
        .actions
        .iter()
        .filter_map(|action| {
            let proto::action::Kind::Choose(choice) = action.kind.as_ref()? else {
                return None;
            };
            let proto::value::Kind::List(list) = choice.value.as_ref()?.kind.as_ref()? else {
                return None;
            };
            Some(list)
        })
        .collect::<Vec<_>>();
    assert_eq!(lists.len(), 2);
    assert!(lists[0].ordered);
    assert!(!lists[1].ordered);
    assert_eq!(
        lists[0]
            .values
            .iter()
            .map(|value| value.kind.clone())
            .collect::<Vec<_>>(),
        [
            Some(proto::value::Kind::Integer(2)),
            Some(proto::value::Kind::Integer(1)),
        ]
    );
    for invalid in ["[0, 1]", "[-1, 1]", "[2 1]", "[2,]", "[2, true]"] {
        assert!(parse_input(&source.replace("[2, 1]", invalid), "invalid.mtg").is_err());
    }
    parse_input(&source.replace("[1, 2, 3]", "[$tetra]"), "alias.mtg")
        .expect("object aliases remain supported");
}

#[test]
fn activated_source_disposition_is_typed_and_mutually_exclusive() {
    let input = parse_input(
        ACTIVATED_EXILE_SOURCE_MOVE_REGION,
        "activated-exile-source.mtg",
    )
    .expect("typed source disposition");
    let Some(proto::local_definition::Kind::Card(card)) = &input.definitions[0].kind else {
        panic!("card")
    };
    let ability = &card.abilities[0];
    assert_eq!(
        ability.source_disposition(),
        proto::ActivationSourceDisposition::Exile
    );
    assert_eq!(
        ability.operations[0].operation_key,
        "move_owned_region_then_shuffle"
    );
    crate::compile_local_definitions(&input.definitions).expect("typed activation compiles");

    let conflict = ACTIVATED_EXILE_SOURCE_MOVE_REGION.replace(
        "source_disposition = exile;",
        "sacrifices_source = true; source_disposition = exile;",
    );
    let error = parse_input(&conflict, "activated-source-cost-conflict.mtg")
        .expect_err("source disposition conflict");
    assert_eq!(error.kind(), ComplianceErrorKind::Invalid);
}
