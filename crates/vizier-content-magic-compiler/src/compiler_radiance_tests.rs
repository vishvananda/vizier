use crate::{compile_json_line, default_ruleset};

pub(crate) fn radiance_forms_roundtrip_and_refuse_mutants() {
    let rules = default_ruleset().unwrap();
    for body in [
        "Destroy target enchantment and each other enchantment that shares a color with it.",
        "Target creature and each other creature that shares a color with it get +1/+1 until end of turn.",
        "Target creature and each other creature that shares a color with it gain haste until end of turn.",
        "Generic Prism deals 2 damage to target creature and each other creature that shares a color with it.",
    ] {
        for labelled in [true, false] {
            let text = format!("{}{body}", if labelled { "Radiance — " } else { "" });
            let source = |text: &str| {
                serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000009331", "name":"Generic Prism", "layout":"normal", "type_line":"Instant", "mana_cost":"{R}", "oracle_text":text, "keywords":if labelled { vec!["Radiance"] } else { vec![] }}).to_string()
            };
            let compiled = compile_json_line(&source(&text), &rules)
                .unwrap_or_else(|e| panic!("{text}: {e:?}"));
            let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
            let catalog = crate::build_catalog(vec![compiled.clone()], &linked).unwrap();
            let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(
                report.is_complete(),
                "{text}: {:?} ability={:?} programs={:?}",
                report.errors,
                catalog.abilities[0],
                catalog.programs
            );
            assert_eq!(report.plain_text(&catalog).unwrap(), text);
            let evidence = crate::draft_evidence(&[compiled]).unwrap();
            let artifact = crate::compile_cardpack_artifact(&source(&text), &evidence).unwrap();
            let loaded = crate::load_cardpack(&artifact).unwrap();
            assert_eq!(crate::encode_cardpack(&loaded).unwrap(), artifact);
            for mutant in [
                text.replace("shares a color", "shares a creature type"),
                text.replace("each other", "another"),
                text.replace("with it", "with this spell"),
            ] {
                assert!(
                    compile_json_line(&source(&mutant), &rules).is_err(),
                    "{mutant}"
                );
            }
            let id = catalog.abilities[0].programs.resolution.unwrap().index() as usize;
            for operation in [1, 3, 4, 5] {
                let mut mutant = catalog.clone();
                mutant.programs[id].operations.remove(operation);
                assert!(
                    !crate::RulesTextRenderer::new(&mutant, crate::ReminderPolicy::None)
                        .render_card(mutant.cards[0].id)
                        .is_complete()
                );
            }
        }
    }
}
