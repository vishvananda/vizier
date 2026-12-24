use super::*;
use crate::{
    ReminderPolicy, RulesTextRenderer, StaticOperation, build_catalog, compile_oracle_fixture,
    default_ruleset, ruleset_for_cards,
};

pub(crate) fn numeric_devour_is_typed_rendered_and_round_tripped() {
    let base = default_ruleset().unwrap();
    for (text, expected) in [
        ("Devour 0", vec![0]),
        ("Devour 1", vec![1]),
        ("Devour 2", vec![2]),
        ("Devour 3", vec![3]),
        ("Devour 12", vec![12]),
        ("Flying, devour 2", vec![2]),
        ("Devour 1\nDevour 3", vec![1, 3]),
        (
            "Devour 3 (As this creature enters, you may sacrifice any number of creatures. It enters with three times that many +1/+1 counters on it.)",
            vec![3],
        ),
    ] {
        let keywords = if text.contains("Flying") {
            vec!["Flying", "Devour"]
        } else {
            vec!["Devour"]
        };
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000d082",
            "name":"Generic Devour Subject", "layout":"normal", "type_line":"Creature",
            "oracle_text":text, "power":"1", "toughness":"2", "keywords":keywords})
        .to_string();
        let compiled = compile_oracle_fixture(&source, &base).expect("typed devour");
        let values = compiled
            .abilities
            .iter()
            .filter_map(
                |ability| match crate::decode_static_operation(&ability.program) {
                    Ok(StaticOperation::Devour { multiplier, .. }) => Some(multiplier),
                    _ => None,
                },
            )
            .collect::<Vec<_>>();
        assert_eq!(values, expected);
        let ruleset = ruleset_for_cards(&base, std::slice::from_ref(&compiled)).unwrap();
        let catalog = build_catalog(vec![compiled], &ruleset).unwrap();
        let rendered =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        let plain = rendered.plain_text(&catalog).unwrap();
        assert!(
            !plain.lines().any(|line| line.trim() == "Devour"),
            "duplicate metadata: {plain}"
        );
        let keywords = keywords.into_iter().map(str::to_owned).collect::<Vec<_>>();
        assert_eq!(
            crate::normalize_oracle_for_comparison(&plain, &keywords).unwrap(),
            crate::normalize_oracle_for_comparison(text, &keywords).unwrap()
        );
        for multiplier in expected {
            // A comma-separated keyword keeps its printed lower case.
            let word = if text.contains(", devour") {
                "devour"
            } else {
                "Devour"
            };
            assert!(plain.contains(&format!("{word} {multiplier}")), "{plain}");
        }
    }
    let mut encoded = program(3);
    assert_eq!(
        crate::decode_static_operation(&encoded),
        Ok(StaticOperation::Devour {
            multiplier: 3,
            quality: vizier_content_magic::DevourQuality::Creature,
        })
    );
    encoded.kind = ProgramKind::Resolution;
    assert!(crate::decode_static_operation(&encoded).is_err());
    encoded.kind = ProgramKind::Replacement;
    encoded.operations[0] = Operation::ConstInt {
        out: Register::new(1, ValueType::Int),
        value: -1,
    };
    assert!(crate::decode_static_operation(&encoded).is_err());
}

pub(crate) fn devour_near_misses_and_missing_numeric_text_are_refused() {
    let base = default_ruleset().unwrap();
    for text in [
        "",
        "Devour",
        "Devour X",
        "Devour planeswalker 2",
        "Devour -1",
        "Devour +2",
        "Devour 4294967296",
        "Devour 2 damage",
        "Whenever this creature enters, devour 2.",
    ] {
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000d083",
            "name":"Generic Near Miss", "layout":"normal", "type_line":"Creature",
            "oracle_text":text, "power":"1", "toughness":"2", "keywords":["Devour"]})
        .to_string();
        assert!(compile_oracle_fixture(&source, &base).is_err(), "{text}");
    }
}
