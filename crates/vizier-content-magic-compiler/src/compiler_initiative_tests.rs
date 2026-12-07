use super::*;
use vizier_rules::Operation;

pub(crate) fn entry_wordings_and_self_references_share_one_primitive_and_action() {
    assert_undercity_room_rendering();
    let mut builder = crate::default_ruleset().unwrap().to_builder();
    builder.provide_capability(Capability::CoreAction(ActionKind::TakeExclusiveDesignation));
    let rules = builder.freeze().unwrap();
    for (subject, entry) in [
        ("this creature", "enters"),
        ("Generic Initiative Subject", "enters the battlefield"),
        ("Generic Initiative Subject, Guide", "enters"),
    ] {
        let text = format!("When {subject} {entry}, you take the initiative.");
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000725",
            "name": "Generic Initiative Subject, Guide",
            "layout": "normal", "type_line": "Creature", "power": "2", "toughness": "3",
            "oracle_text": text,
        });
        let compiled = crate::compile_oracle_fixture(&source.to_string(), &rules)
            .expect("initiative compiles");
        let ability = &compiled.abilities[0];
        assert_eq!(ability.spec.effects, [effect()]);
        let program = &ability.program;
        rules.verify(program).unwrap();
        assert_eq!(program.kind, ProgramKind::TriggerResolution);
        assert!(matches!(
            program.operations[1],
            Operation::ApplyAction {
                kind: ActionKind::TakeExclusiveDesignation,
                continuation_slot: None,
                ..
            }
        ));
    }
}

pub(crate) fn keyword_composition_renders_from_typed_ir_and_refuses_mutated_actions() {
    let mut builder = crate::default_ruleset().unwrap().to_builder();
    builder.provide_capability(Capability::CoreAction(ActionKind::TakeExclusiveDesignation));
    let rules = builder.freeze().unwrap();
    for keyword in ["Flying", "Menace", "Trample", "Vigilance"] {
        let text = format!("{keyword}\nWhen this creature enters, you take the initiative.");
        let source = serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-000000000725",
            "name":"Generic Initiative Subject", "layout":"normal",
            "type_line":"Creature", "power":"2", "toughness":"3",
            "oracle_text":text, "keywords":[keyword],
        })
        .to_string();
        let compiled = crate::compile_json_line(&source, &rules).unwrap();
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
        let mut catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{keyword}: {:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).unwrap(), text);
        let ability = catalog
            .abilities
            .iter()
            .find(|ability| ability.trigger.is_some())
            .unwrap();
        let program = ability.programs.resolution.unwrap();
        let Operation::ConstInt { value, .. } =
            &mut catalog.programs[program.index() as usize].operations[0]
        else {
            panic!("designation operand");
        };
        *value = 2;
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(!report.is_complete());
    }
}

fn assert_undercity_room_rendering() {
    let rules = crate::default_ruleset().unwrap();
    let source = include_str!("../../../fixtures/cards/undercity.jsonl").trim();
    let compiled = crate::compile_json_line(source, &rules).unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
    let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(
        report.is_complete(),
        "Undercity room rendering: {:?}",
        report.errors
    );
    let oracle: serde_json::Value = serde_json::from_str(source).unwrap();
    assert_eq!(
        report.plain_text(&catalog).unwrap(),
        oracle["oracle_text"].as_str().unwrap()
    );
}
