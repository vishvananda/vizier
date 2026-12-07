use super::parse_input;
use vizier_protocol::vizier::test::compliance::v1 as proto;

fn source(action: &str, version: u32) -> String {
    format!(
        r#"compliance = {version};
id = "foundation.granted.parser";
case = "granted activation reference";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
state {{ mana A = {{ black: 1 }}; }}
actions {{ {action} }}
"#
    )
}

#[test]
fn granted_reference_preserves_source_effect_slot_and_target() {
    let input = parse_input(
        &source(
            "A activate $source ability granted $grant slot 1 targeting $target;",
            5,
        ),
        "granted.mtg",
    )
    .unwrap();
    let Some(proto::action::Kind::Activate(action)) = input.actions[0].kind.as_ref() else {
        panic!("activate")
    };
    assert_eq!(action.source, "source");
    let Some(proto::ability_reference::Kind::Granted(reference)) = action
        .ability
        .as_ref()
        .and_then(|value| value.kind.as_ref())
    else {
        panic!("granted")
    };
    assert_eq!(reference.effect, "grant");
    assert_eq!(reference.slot, 1);
    assert_eq!(
        action.choices.as_ref().unwrap().target_groups[0]
            .targets
            .len(),
        1
    );
}

#[test]
fn granted_reference_rejects_missing_or_invalid_provenance_and_slot() {
    for action in [
        "A activate $source ability granted grant slot 1;",
        "A activate $source ability granted @grant slot 1;",
        "A activate $source ability granted $grant slot 0;",
        "A activate $source ability granted $grant slot -1;",
        "A activate $source ability granted $grant slot 4294967296;",
        "A activate $source ability granted $grant 1;",
        "A activate $source ability granted $grant slot;",
    ] {
        assert!(
            parse_input(&source(action, 5), "invalid-granted.mtg").is_err(),
            "{action}"
        );
    }
    assert!(
        parse_input(
            &source("A activate $source ability granted $grant slot 1;", 3),
            "v3.mtg"
        )
        .is_err()
    );
    assert!(
        parse_input(
            &source("A activate $source ability printed 1;", 3),
            "printed.mtg"
        )
        .is_ok()
    );
}
