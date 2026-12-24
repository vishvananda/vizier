#[cfg(test)]
pub(super) mod tests {
    use crate::PermanentType;

    pub(crate) fn attached_enchantment_control_compiles_and_renders() {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000928",
            "name": "Generic Enchantment Control Aura",
            "layout": "normal",
            "type_line": "Enchantment — Aura",
            "mana_cost": "{U}{U}",
            "keywords": ["Enchant"],
            "oracle_text": "Enchant enchantment\nYou control enchanted enchantment."
        })
        .to_string();
        crate::compiler::assert_packet_artifact_round_trip(&source);
        let rules = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_json_line(&source, &rules).expect("card compiles");
        assert_eq!(
            crate::decode_static_operation(&compiled.abilities[1].program),
            Ok(crate::StaticOperation::SetControllerToSourceController)
        );
        let selector = compiled.abilities[1]
            .static_selector
            .as_ref()
            .expect("selector");
        assert_eq!(selector.permanent_types, [PermanentType::Enchantment]);
        assert_eq!(
            selector.object_relation,
            crate::StaticObjectRelation::AttachedToSource
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled))
            .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).expect("rendered rules text"),
            "Enchant enchantment\nYou control enchanted enchantment."
        );
    }

    pub(crate) fn attached_artifact_creature_control_compiles_and_renders() {
        use vizier_rules::ObjectPredicate;
        let rules = crate::default_ruleset().expect("ruleset");
        let oracle_text = "Enchant artifact creature\nYou control enchanted artifact creature.";
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000001202",
            "name": "Generic Artifact Creature Control Aura",
            "layout": "normal",
            "type_line": "Enchantment — Aura",
            "oracle_text": oracle_text,
            "keywords": ["Enchant"]
        })
        .to_string();
        crate::compiler::assert_packet_artifact_round_trip(&source);
        let compiled = crate::compile_json_line(&source, &rules)
            .unwrap_or_else(|failure| panic!("compile control Aura: {:#?}", failure.diagnostics));
        assert_eq!(
            crate::decode_static_operation(&compiled.abilities[1].program),
            Ok(crate::StaticOperation::SetControllerToSourceController)
        );
        let crate::TargetSpecPredicate::ObjectMatching {
            domain: vizier_content_magic::TargetObjectDomain::Permanent,
            predicate: ObjectPredicate::All(types),
            ..
        } = &compiled.abilities[0].spec.targets[0].predicate
        else {
            panic!("artifact creature target");
        };
        assert_eq!(types.len(), 2);
        for kind in [PermanentType::Artifact, PermanentType::Creature] {
            assert!(types.contains(&ObjectPredicate::CardTypes(kind.runtime_bit())));
        }
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled))
            .expect("link Aura ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("build catalog");
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).expect("plain text"),
            oracle_text
        );
    }
}

#[cfg(test)]
pub(super) fn assert_support() {
    permanent_tests::generic_control_aura_compiles_and_renders_control_of_a_permanent();
}

#[cfg(test)]
pub(super) mod permanent_tests {
    pub(super) fn generic_control_aura_compiles_and_renders_control_of_a_permanent() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000009343","name":"Generic Permanent Control Aura","layout":"normal","mana_cost":"{4}{U}{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant permanent\nYou control enchanted permanent.","keywords":["Enchant"]}"#;
        let ruleset = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_json_line(source, &ruleset).expect("control Aura");
        assert_eq!(
            crate::decode_static_operation(&compiled.abilities[1].program),
            Ok(crate::StaticOperation::SetControllerToSourceController)
        );
        let selector = compiled.abilities[1]
            .static_selector
            .as_ref()
            .expect("selector");
        assert_eq!(selector.permanent_types, crate::PermanentType::ALL);
        assert_eq!(
            selector.object_relation,
            crate::StaticObjectRelation::AttachedToSource
        );
        let evidence = crate::draft_evidence(&[compiled]).expect("draft evidence");
        let bytes = crate::compile_cardpack_artifact(source, &evidence).expect("artifact");
        let loaded = crate::load_cardpack(&bytes).expect("load artifact");
        let report = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&loaded.catalog).expect("rendered text"),
            "Enchant permanent\nYou control enchanted permanent."
        );
    }
}
