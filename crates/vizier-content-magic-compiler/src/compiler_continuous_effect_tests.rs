fn assert_typed_regeneration_prohibition(ability: &crate::CompiledAbility) {
    let operations = &ability.program.operations;
    let rule = operations.iter().find_map(|operation| match operation {
        vizier_rules::Operation::ConstCapturedRule {
            out,
            value: vizier_rules::CapturedRuleKind::CantRegenerate,
        } => Some(*out),
        _ => None,
    }).expect("regeneration prohibition");
    let duration = operations.iter().find_map(|operation| match operation {
        vizier_rules::Operation::ConstDuration {
            out,
            value: vizier_rules::DurationKind::UntilEndOfTurn,
        } => Some(*out),
        _ => None,
    }).expect("end of turn duration");
    assert!(operations.iter().any(|operation| matches!(
        operation,
        vizier_rules::Operation::ApplyAction {
            kind: vizier_rules::ActionKind::CreateRuleEffect,
            inputs,
            ..
        } if inputs.as_slice() == [rule, ability.program.parameters[0], duration]
    )));
}

fn assert_artifact_control_modifier_roundtrip() {
    let rules = crate::default_ruleset().expect("rules");
    for (index, text) in [
        "As long as you control an artifact, this creature gets +1/+0.",
        "As long as you control an artifact, this creature gets +2/+3.",
    ]
    .into_iter()
    .enumerate()
    {
        let source = serde_json::json!({
            "oracle_id": format!("00000000-0000-4000-8000-{:012}", 9200 + index),
            "name": format!("Independent Artifact Observer {index}"),
            "layout": "normal",
            "type_line": "Creature — Artificer",
            "power": "1",
            "toughness": "4",
            "oracle_text": text,
        });
        let compiled = crate::compile_json_line(&source.to_string(), &rules).expect("compiled");
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
        let bytes = crate::compile_cardpack_artifact(&source.to_string(), &evidence)
            .expect("compiled artifact");
        let loaded = crate::load_cardpack(&bytes).expect("loaded artifact");
        assert_eq!(crate::encode_cardpack(&loaded).expect("encoded"), bytes);
        let report = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        let rendered = report.plain_text(&loaded.catalog).expect("rendered text");
        assert_eq!(rendered, text);
    }
}
