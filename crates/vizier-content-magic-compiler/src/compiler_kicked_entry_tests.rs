use super::*;

pub(crate) fn kicked_entry_variants_compile_render_and_roundtrip() {
    for clause in [
        "If this creature was kicked, it enters with two +1/+1 counters on it.",
        "If this creature was kicked, it enters with three +1/+1 counters on it.",
        "If this creature was kicked, it enters with a +1/+2 counter on it.",
        "If this creature was kicked, it enters with two +1/+1 counters on it and with fear.",
    ] {
        let text = format!("Kicker {{2}}\n{clause}");
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000006901", "name":"Generic Kicked Entry", "layout":"normal", "mana_cost":"{1}", "type_line":"Creature", "oracle_text":text, "power":"2", "toughness":"3", "keywords":["Kicker"]}).to_string();
        let card =
            crate::compile_json_line(&source, &crate::default_ruleset().unwrap()).expect(clause);
        assert_ne!(
            card.coverage.status,
            crate::CoverageStatus::Unsupported,
            "{:?}",
            card.coverage
        );
        if clause.ends_with("and with fear.") {
            let entry = card
                .abilities
                .iter()
                .find(|ability| ability.spec.kind == crate::AbilityKind::Static)
                .expect("kicked entry replacement");
            kicked_entry_rejects_malformed_typed_riders(&entry.program);
        }
        let evidence = crate::draft_evidence(&[card]).unwrap();
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        let report = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&loaded.catalog).unwrap(), text);
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
    }
}

fn kicked_entry_rejects_malformed_typed_riders(program: &vizier_rules::Program) {
    assert!(matches!(
        crate::decode_static_operation(program),
        Ok(crate::StaticOperation::EntersWithCountersIfKicked {
            count: 2,
            keyword: Some(crate::GrantedKeyword::Fear),
            ..
        })
    ));
    let mut bad = program.clone();
    if let Operation::If {
        else_operations, ..
    } = &mut bad.operations[1]
    {
        else_operations.push(Operation::Return);
    }
    assert!(crate::decode_static_operation(&bad).is_err());
    let mut bad = program.clone();
    if let Operation::If {
        then_operations, ..
    } = &mut bad.operations[1]
        && let Operation::ConstInt { value, .. } = &mut then_operations[3]
    {
        *value = i64::MAX;
    }
    assert!(crate::decode_static_operation(&bad).is_err());
    let mut bad = program.clone();
    if let Operation::If {
        then_operations, ..
    } = &mut bad.operations[1]
        && let Operation::ApplyAction { inputs, .. } = &mut then_operations[4]
    {
        inputs.swap(0, 1);
    }
    assert!(crate::decode_static_operation(&bad).is_err());
}
