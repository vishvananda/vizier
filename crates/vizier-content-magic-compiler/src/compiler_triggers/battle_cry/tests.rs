use crate::*;

fn source(text: &str, keywords: &[&str]) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000b091",
        "name": "Generic Attack Support", "layout": "normal",
        "type_line": "Creature", "power": "2", "toughness": "3",
        "oracle_text": text, "keywords": keywords,
    })
    .to_string()
}

fn oracle_forms_compile_render_and_roundtrip_shared_set_modifier() {
    let ruleset = default_ruleset().unwrap();
    for (text, count) in [
        ("Battle cry", 1),
        (
            "Battle cry (Whenever this creature attacks, each other attacking creature gets +1/+0 until end of turn.)",
            1,
        ),
        ("Battle cry\nBattle cry", 2),
        ("Battle cry, battle cry", 2),
        ("Battle cry\nThis creature attacks each combat if able.", 1),
    ] {
        // Oracle text, including a compound line, is sufficient without metadata.
        let source = source(text, &[]);
        let compiled = compile_json_line(&source, &ruleset).unwrap();
        let battle_cry = compiled
            .abilities
            .iter()
            .filter(|a| a.mechanic_id == "keyword.attack_other_power")
            .collect::<Vec<_>>();
        assert_eq!(battle_cry.len(), count, "{text}");
        for ability in battle_cry {
            assert_eq!(
                ability.spec.trigger.as_ref().unwrap().subject,
                TriggerSubject::Source
            );
            assert!(ability.spec.targets.is_empty());
            assert_eq!(ability.spec.duration, Some(EffectDuration::UntilEndOfTurn));
            assert!(matches!(
                ability.spec.effects.as_slice(),
                [EffectSpec::Primitive(
                    EffectPrimitive::ModifyCharacteristicsOfSet {
                        changes: CharacteristicValues {
                            values: [NumberExpr::Constant(1), NumberExpr::Constant(0)],
                            ..
                        },
                        selection: MagicCharacteristicSetSelection {
                            attacking: true,
                            blocking: false,
                            exclude_source: true,
                            color: None,
                            selector: None,

                            relation: crate::MagicCharacteristicSetRelation::Any,
                        },
                        scale_by_count: false,
                        rider: None,
                    }
                )]
            ));
        }
        let evidence = draft_evidence(&[compiled]).unwrap();
        let bytes = compile_cardpack_artifact(&source, &evidence).unwrap();
        let loaded = load_cardpack(&bytes).unwrap();
        assert_eq!(encode_cardpack(&loaded).unwrap(), bytes);
        for policy in [ReminderPolicy::None, ReminderPolicy::Standard] {
            let report = RulesTextRenderer::new(&loaded.catalog, policy)
                .render_card(loaded.catalog.cards[0].id);
            assert!(report.is_complete(), "{text}: {:?}", report.errors);
            let rendered = report.plain_text(&loaded.catalog).unwrap();
            assert_eq!(rendered.matches("Battle cry").count(), count, "{rendered}");
            assert_eq!(
                rendered.contains("each other attacking creature"),
                policy == ReminderPolicy::Standard
            );
        }
    }
}

fn metadata_does_not_compile_near_misses() {
    let ruleset = default_ruleset().unwrap();
    for text in [
        "Battle",
        "Battle crying",
        "Battle cry 2",
        "Battle cry whenever it blocks.",
    ] {
        assert!(
            compile_json_line(&source(text, &["Battle Cry"]), &ruleset).is_err(),
            "{text}"
        );
    }
}

fn renders(catalog: &DefinitionCatalog) -> bool {
    RulesTextRenderer::new(catalog, ReminderPolicy::Standard)
        .render_card(catalog.cards[0].id)
        .is_complete()
}

fn decoder_refuses_changed_trigger_selection_amount_duration_and_riders() {
    let ruleset = default_ruleset().unwrap();
    let compiled = compile_json_line(&source("Battle cry", &["Battle Cry"]), &ruleset).unwrap();
    let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
    let catalog = build_catalog(vec![compiled], &linked).unwrap();
    assert!(renders(&catalog));
    for subject in [TriggerSubject::Any, TriggerSubject::LoneAttacker] {
        let mut changed = catalog.clone();
        changed.abilities[0].trigger.as_mut().unwrap().subject = subject;
        assert!(!renders(&changed));
    }
    let mut changed = catalog.clone();
    changed.abilities[0].programs.continuous.clear();
    assert!(!renders(&changed));
    let resolution =
        usize::try_from(catalog.abilities[0].programs.resolution.unwrap().index()).unwrap();
    for index in [3, 4] {
        let mut changed = catalog.clone();
        let vizier_rules::Operation::Select { selector, .. } =
            &mut changed.programs[resolution].operations[index]
        else {
            panic!("selector");
        };
        *selector = vizier_rules::SelectorKind::ObjectsInSetBlocking;
        assert!(!renders(&changed));
    }
    for mutation in 0..4 {
        let mut changed = catalog.clone();
        let vizier_rules::Operation::ForEach { operations, .. } =
            &mut changed.programs[resolution].operations[5]
        else {
            panic!("loop");
        };
        match mutation {
            0 => {
                operations[1] = vizier_rules::Operation::ConstInt {
                    out: vizier_rules::Register::new(9, vizier_rules::ValueType::Int),
                    value: 2,
                }
            }
            1 => operations[2] = operations[1].clone(),
            2 => operations[6] = vizier_rules::Operation::Return,
            3 => operations.push(vizier_rules::Operation::Return),
            _ => unreachable!(),
        }
        assert!(!renders(&changed));
    }
}

// Keep these focused assertions in the retained keyword test inventory.
pub(crate) fn assert_battle_cry_contract() {
    oracle_forms_compile_render_and_roundtrip_shared_set_modifier();
    metadata_does_not_compile_near_misses();
    decoder_refuses_changed_trigger_selection_amount_duration_and_riders();
}
