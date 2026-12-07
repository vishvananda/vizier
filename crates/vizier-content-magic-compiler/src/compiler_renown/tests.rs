use super::*;
use crate::{ReminderPolicy, RulesTextRenderer};

pub(crate) fn numbers_composition_reminders_and_catalog_roundtrip() {
    let renown = super::renown(1).0;
    let mut bargain = renown.clone();
    let AbilityAst::TriggeredEffects { trigger, .. } = &mut bargain else {
        panic!("trigger");
    };
    trigger.intervening_condition = Some(TriggerConditionSpec::SourceWasBargained);
    assert_ne!(
        crate::hash::ability_ast_hash(&renown),
        crate::hash::ability_ast_hash(&bargain)
    );
    let rules = crate::default_ruleset().unwrap();
    for (text, keywords, count) in [
        ("Renown 0", vec![], 1),
        ("Renown 1", vec!["Renown"], 1),
        ("Renown 7", vec![], 1),
        (
            "Renown 3 (When this creature deals combat damage to a player, if it isn't renowned, put three +1/+1 counters on it and it becomes renowned.)",
            vec![],
            1,
        ),
        ("Renown 1\nRenown 2", vec!["Renown"], 2),
        (
            "Haste\nRenown 1 (When this creature deals combat damage to a player, if it isn't renowned, put a +1/+1 counter on it and it becomes renowned.)",
            vec!["Renown", "Haste"],
            1,
        ),
        (
            "Trample\nRenown 2 (When this creature deals combat damage to a player, if it isn't renowned, put two +1/+1 counters on it and it becomes renowned.)",
            vec!["Renown", "Trample"],
            1,
        ),
    ] {
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000a112", "name":"Generic Renown Subject", "layout":"normal", "type_line":"Creature", "power":"2", "toughness":"3", "oracle_text":text, "keywords":keywords}).to_string();
        let compiled =
            crate::compile_json_line(&source, &rules).unwrap_or_else(|e| panic!("{text}: {e:?}"));
        assert_eq!(compiled.abilities.len(), count);
        for ability in &compiled.abilities {
            assert!(ability.program.operations.iter().any(|op| matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::Renown,
                    ..
                }
            )));
        }
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        assert_eq!(
            loaded.catalog.abilities[0]
                .trigger
                .as_ref()
                .unwrap()
                .intervening_condition,
            Some(crate::TriggerConditionDefinition::SourceNotRenowned)
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{text}: {:?}", report.errors);
        let rendered = report.plain_text(&catalog).unwrap();
        assert_eq!(rendered.matches("Renown ").count(), count, "{rendered}");
        assert!(!rendered.lines().any(|line| line == "Renown"));
        if text.contains("(When") {
            assert_eq!(rendered, text);
        }
        crate::catalog_ability_shapes(&catalog).unwrap();
    }
}

pub(crate) fn refuses_malformed_quantities_and_mislabelled_ir() {
    let rules = crate::default_ruleset().unwrap();
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000a112","name":"Generic Renown Subject","layout":"normal","type_line":"Creature","power":"2","toughness":"3","oracle_text":"Renown 1"}"#;
    let compiled = crate::compile_json_line(source, &rules).unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
    let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
    for mutation in 0..3 {
        let mut changed = catalog.clone();
        match mutation {
            0 => {
                changed.abilities[0]
                    .trigger
                    .as_mut()
                    .unwrap()
                    .intervening_condition = None;
            }
            1 => changed.abilities[0].trigger.as_mut().unwrap().subject = TriggerSubject::Source,
            _ => {
                let id = changed.abilities[0].programs.resolution.unwrap();
                if let Operation::ApplyAction { kind, .. } =
                    &mut changed.programs[id.index() as usize].operations[1]
                {
                    *kind = ActionKind::Monstrosity;
                }
            }
        }
        assert!(
            !RulesTextRenderer::new(&changed, ReminderPolicy::None)
                .render_card(changed.cards[0].id)
                .is_complete()
        );
    }
}
