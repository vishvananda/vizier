use super::*;

#[test]
fn entry_and_activated_mass_destruction_forms_are_typed_and_closed() {
    let entry = parse_input(ENTERS_TAPPED, "enters-tapped.mtg").expect("entry replacement");
    let Some(proto::local_definition::Kind::Card(card)) = &entry.definitions[0].kind else {
        panic!("entry card")
    };
    assert_eq!(
        card.abilities[0].operations[0].operation_key,
        "enters_tapped"
    );

    let destroy = parse_input(ACTIVATED_DESTROY_ALL, "activated-destroy-all.mtg")
        .expect("activated destroy all");
    let Some(proto::local_definition::Kind::Card(card)) = &destroy.definitions[0].kind else {
        panic!("destruction card")
    };
    assert_eq!(card.abilities[0].operations[0].operation_key, "destroy_all");
    assert_eq!(card.abilities[0].operations[0].operands.len(), 3);

    for (source, path) in [
        (
            ENTERS_TAPPED.replace("static enters_tapped", "static enters_tapped target"),
            "enters-tapped-extra.mtg",
        ),
        (
            ACTIVATED_DESTROY_ALL.replace("destroy_all card_types", "destroy_all card_colors"),
            "activated-destroy-all-selector.mtg",
        ),
    ] {
        assert_eq!(
            parse_input(&source, path)
                .expect_err("invalid typed form")
                .kind(),
            ComplianceErrorKind::Invalid
        );
    }
}
