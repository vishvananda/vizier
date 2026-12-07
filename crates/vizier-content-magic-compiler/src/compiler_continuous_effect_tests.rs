fn assert_typed_keyword_effect(ability: &crate::CompiledAbility) {
    assert!(matches!(
        ability.program.parameters.as_slice(),
        [target, definition]
            if target.value_type == vizier_rules::ValueType::Target
                && definition.value_type == vizier_rules::ValueType::Ability
    ));
    assert!(ability.program.operations.iter().any(|operation| {
        matches!(
            operation,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::CreateContinuousEffect,
                ..
            }
        )
    }));
    assert!(
        !ability
            .program
            .operations
            .iter()
            .any(|operation| matches!(operation, vizier_rules::Operation::NativeCall { .. }))
    );
    assert_eq!(
        ability
            .continuous_programs
            .iter()
            .map(crate::decode_static_operation)
            .collect::<Vec<_>>(),
        [Ok(crate::StaticOperation::GrantCapturedKeyword {
            target_capture: 0,
            keyword_capture: 1,
        })]
    );
}

fn assert_typed_unblockable_effect(ability: &crate::CompiledAbility) {
    assert!(matches!(
        ability.program.parameters.as_slice(),
        [target, definition]
            if target.value_type == vizier_rules::ValueType::Target
                && definition.value_type == vizier_rules::ValueType::Ability
    ));
    assert!(ability.program.operations.iter().any(|operation| {
        matches!(
            operation,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::CreateContinuousEffect,
                ..
            }
        )
    }));
    assert!(
        !ability
            .program
            .operations
            .iter()
            .any(|operation| matches!(operation, vizier_rules::Operation::NativeCall { .. }))
    );
    assert_eq!(
        ability
            .continuous_programs
            .iter()
            .map(crate::decode_static_operation)
            .collect::<Vec<_>>(),
        [Ok(crate::StaticOperation::CantBeBlocked {
            target_capture: 0,
        })]
    );
}

fn assert_typed_regeneration_prohibition(ability: &crate::CompiledAbility) {
    assert!(ability.program.operations.iter().any(|operation| {
        matches!(
            operation,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::CreateContinuousEffect,
                ..
            }
        )
    }));
    assert_eq!(
        ability
            .continuous_programs
            .iter()
            .map(crate::decode_static_operation)
            .collect::<Vec<_>>(),
        [Ok(crate::StaticOperation::CantBeRegenerated {
            target_capture: 0,
        })]
    );
}

fn assert_typed_color_effect(ability: &crate::CompiledAbility) {
    assert!(matches!(
        ability.program.parameters.as_slice(),
        [target, definition]
            if target.value_type == vizier_rules::ValueType::Target
                && definition.value_type == vizier_rules::ValueType::Ability
    ));
    assert!(ability.program.operations.iter().any(|operation| {
        matches!(
            operation,
            vizier_rules::Operation::ConstDuration {
                value: vizier_rules::DurationKind::Permanent,
                ..
            }
        )
    }));
    assert!(ability.program.operations.iter().any(|operation| {
        matches!(
            operation,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::CreateContinuousEffect,
                ..
            }
        )
    }));
    assert!(
        !ability
            .program
            .operations
            .iter()
            .chain(
                ability
                    .continuous_programs
                    .iter()
                    .flat_map(|program| program.operations.iter())
            )
            .any(|operation| matches!(operation, vizier_rules::Operation::NativeCall { .. }))
    );
    assert_eq!(
        ability
            .continuous_programs
            .iter()
            .map(crate::decode_static_operation)
            .collect::<Vec<_>>(),
        [Ok(crate::StaticOperation::SetCapturedColor {
            target_capture: 0,
            color_capture: 1,
        })]
    );

    let mut malformed = ability.continuous_programs[0].clone();
    let vizier_rules::Operation::LoadCapture { capture_tag, .. } = &mut malformed.operations[0]
    else {
        panic!("color contribution loads its captured color")
    };
    *capture_tag = 0;
    assert_eq!(
        crate::decode_static_operation(&malformed),
        Err(crate::StaticProgramError)
    );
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
