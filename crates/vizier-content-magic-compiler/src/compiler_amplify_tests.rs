use super::*;
use crate::{
    ReminderPolicy, RulesTextRenderer, StaticOperation, build_catalog, compile_oracle_fixture,
    default_ruleset, ruleset_for_cards,
};

pub(crate) fn numeric_amplify_is_typed_rendered_and_round_tripped() {
    let base = default_ruleset().unwrap();
    for (text, expected) in [
        ("Amplify 0", vec![0]),
        ("Amplify 1", vec![1]),
        ("Amplify 2", vec![2]),
        ("Amplify 3", vec![3]),
        ("Amplify 12", vec![12]),
        ("Flying, amplify 2", vec![2]),
        ("Amplify 1\nAmplify 3", vec![1, 3]),
        (
            "Amplify 2 (As this creature enters, put two +1/+1 counters on it for each Beast card you reveal in your hand.)",
            vec![2],
        ),
    ] {
        let keywords = if text.contains("Flying") {
            vec!["Flying", "Amplify"]
        } else {
            vec!["Amplify"]
        };
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000d082",
            "name":"Generic Amplify Subject", "layout":"normal", "type_line":"Creature — Beast",
            "oracle_text":text, "power":"1", "toughness":"2", "keywords":keywords})
        .to_string();
        let compiled = compile_oracle_fixture(&source, &base).expect("typed amplify");
        let values = compiled
            .abilities
            .iter()
            .filter_map(
                |ability| match crate::decode_static_operation(&ability.program) {
                    Ok(StaticOperation::Amplify { multiplier }) => Some(multiplier),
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
            !plain.lines().any(|line| line.trim() == "Amplify"),
            "duplicate metadata: {plain}"
        );
        let keywords = keywords.into_iter().map(str::to_owned).collect::<Vec<_>>();
        assert_eq!(
            crate::normalize_oracle_for_comparison(&plain, &keywords).unwrap(),
            crate::normalize_oracle_for_comparison(text, &keywords).unwrap()
        );
        if text.contains(", amplify ") {
            // A keyword list keeps the printed comma and lower-case word.
            assert_eq!(plain, text);
        } else {
            for multiplier in expected {
                assert!(plain.contains(&format!("Amplify {multiplier}")));
            }
        }
    }
    let mut encoded = program(3);
    assert_eq!(
        crate::decode_static_operation(&encoded),
        Ok(StaticOperation::Amplify { multiplier: 3 })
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

pub(crate) fn amplify_near_misses_and_missing_numeric_text_are_refused() {
    let base = default_ruleset().unwrap();
    for text in [
        "",
        "Amplify",
        "Amplify X",
        "Amplify artifact 2",
        "Amplify -1",
        "Amplify +2",
        "Amplify 4294967296",
        "Amplify 2 damage",
        "Whenever this creature enters, amplify 2.",
    ] {
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000d083",
            "name":"Generic Near Miss", "layout":"normal", "type_line":"Creature",
            "oracle_text":text, "power":"1", "toughness":"2", "keywords":["Amplify"]})
        .to_string();
        assert!(compile_oracle_fixture(&source, &base).is_err(), "{text}");
    }
}
