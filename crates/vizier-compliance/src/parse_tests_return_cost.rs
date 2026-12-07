use super::{parse_input, proto};

pub(super) fn assert_return_cost_choice_accepts_multiple_object_aliases() {
    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/sets/VIS/infernal-harvest.mtg"
    ));
    let input = parse_input(source, "infernal-harvest.mtg").expect("return cost choices");
    let Some(proto::action::Kind::Cast(cast)) = input.actions[0].kind.as_ref() else {
        panic!("cast action")
    };
    assert_eq!(
        cast.choices
            .as_ref()
            .and_then(|choices| choices.payment.as_ref())
            .map(|payment| {
                payment
                    .sacrifices
                    .iter()
                    .map(String::as_str)
                    .collect::<Vec<_>>()
            }),
        Some(vec!["swamp1", "swamp2", "swamp3"])
    );
}
