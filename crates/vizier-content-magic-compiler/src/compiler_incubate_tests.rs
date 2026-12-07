use crate::{ReminderPolicy, RulesTextRenderer, compile_json_line, default_ruleset};

fn source(text: &str, kind: &str, index: usize) -> String {
    serde_json::json!({
        "oracle_id": format!("00000000-0000-4000-8000-{:012}", 71100 + index),
        "name": format!("Generic Incubation {index}"), "layout": "normal",
        "type_line": kind, "oracle_text": text, "keywords": ["Incubate", "Transform"],
        "power": if kind.starts_with("Creature") { Some("2") } else { None },
        "toughness": if kind.starts_with("Creature") { Some("3") } else { None },
    })
    .to_string()
}

pub(crate) fn incubate_round_trips_typed_faces_and_rules_text() {
    let texts = [
        ("Incubate 0.", "Sorcery"),
        ("Incubate 1.", "Sorcery"),
        ("Incubate 3.", "Instant"),
        ("Incubate 4 twice.", "Sorcery"),
        ("{1}: Incubate 2.", "Artifact"),
        ("When this creature enters, incubate 5.", "Creature — Beast"),
        (
            "When this Vehicle enters, incubate 2.",
            "Artifact — Vehicle",
        ),
        ("When this creature dies, incubate 3.", "Creature — Knight"),
        ("Exile target creature. Incubate 3.", "Instant"),
        ("Exile target artifact. Incubate 3.", "Instant"),
        (
            "Return target creature to its owner's hand. Incubate 2.",
            "Instant",
        ),
    ];
    let rules = default_ruleset().expect("rules");
    for (index, (text, kind)) in texts.iter().enumerate() {
        let source = source(text, kind, index);
        let compiled =
            compile_json_line(&source, &rules).unwrap_or_else(|error| panic!("{text}: {error:?}"));
        assert_eq!(compiled.tokens.len(), 2);
        let evidence = crate::draft_evidence(&[compiled]).expect("evidence");
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).expect("encode");
        let loaded = crate::load_cardpack(&bytes).expect("decode");
        let front = loaded
            .catalog
            .tokens
            .iter()
            .find(|token| token.transform_into.is_some())
            .expect("front");
        let back = loaded
            .catalog
            .token(front.transform_into.expect("back id"))
            .expect("back");
        assert_eq!(front.abilities.len(), 1);
        assert!(front.power.is_none());
        assert_eq!(back.power, Some(crate::NumberExpr::Constant(0)));
        assert!(back.abilities.is_empty());
        let report = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(report.is_complete(), "{text}: {:?}", report.errors);
        let rendered = report.plain_text(&loaded.catalog).expect("text");
        assert!(rendered.starts_with(text), "{text} -> {rendered}");
    }
}

pub(crate) fn incubate_rejects_nearby_wordings() {
    let rules = default_ruleset().expect("rules");
    for text in [
        "Incubation 3.",
        "Incubate -1.",
        "Incubate 3 creatures.",
        "When another creature enters, incubate 3.",
    ] {
        assert!(
            compile_json_line(&source(text, "Artifact", 88), &rules).is_err(),
            "{text}"
        );
    }
}

#[test]
fn printed_glistening_dawn_queries_controlled_lands_once_for_both_incubations() {
    use vizier_rules::{ActionKind, Operation, QueryKind, ValueType};
    let text = "Incubate X twice, where X is the number of lands you control. (To incubate X, create an Incubator token with X +1/+1 counters on it and \"{2}: Transform this token.\" It transforms into a 0/0 Phyrexian artifact creature.)";
    let source = serde_json::json!({
        "oracle_id": "13ee85c3-a16a-41ac-bbaa-c7549c700a03",
        "name": "Glistening Dawn", "layout": "normal", "mana_cost": "{2}{G}{G}",
        "type_line": "Sorcery", "oracle_text": text, "keywords": ["Incubate", "Transform"], "colors": ["G"], "color_identity": ["G"]
    })
    .to_string();
    let rules = default_ruleset().unwrap();
    let compiled = compile_json_line(&source, &rules).expect("complete printed Glistening Dawn");
    let program = &compiled.abilities[0].program;
    let [definition, controller, object] = program.parameters.as_slice() else {
        panic!("token, controller, and resolving source");
    };
    assert_eq!(
        [
            definition.value_type,
            controller.value_type,
            object.value_type
        ],
        [ValueType::Definition, ValueType::Player, ValueType::Object]
    );
    let [
        Operation::ConstInt {
            out: selector,
            value,
        },
        Operation::Query {
            out: count,
            kind: QueryKind::ObjectCharacteristicCount,
            inputs,
        },
        Operation::ApplyAction {
            kind: ActionKind::Incubate,
            inputs: first,
            ..
        },
        Operation::ApplyAction {
            kind: ActionKind::Incubate,
            inputs: second,
            ..
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        panic!("one land query followed by two incubations");
    };
    assert_eq!(
        *value,
        crate::CharacteristicCount::SourceControllerLands.runtime_tag()
    );
    assert_eq!(inputs, &[*object, *selector]);
    assert_eq!(first, &[*definition, *controller, *count]);
    assert_eq!(second, first);
    let evidence = crate::draft_evidence(&[compiled]).unwrap();
    let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
    let pack = crate::load_cardpack(&bytes).unwrap();
    let rendered = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::Standard)
        .render_card(pack.catalog.cards[0].id)
        .plain_text(&pack.catalog)
        .unwrap();
    assert_eq!(rendered, text);
    let opponents = source.replace("lands you control", "lands your opponents control");
    assert!(
        compile_json_line(&opponents, &rules).is_err(),
        "opponents' land count is a different query"
    );
}
