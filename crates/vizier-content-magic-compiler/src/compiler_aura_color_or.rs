#[cfg(test)]
pub(super) fn assert_support() {
    tests::controlled_instincts_text_compiles_and_renders_without_card_identity();
}

#[cfg(test)]
pub(super) mod tests {
    pub(super) fn controlled_instincts_text_compiles_and_renders_without_card_identity() {
        use vizier_rules::ObjectPredicate;
        let ruleset = crate::default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000009341","name":"Generic Color Aura","layout":"normal","mana_cost":"{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant red or green creature\nEnchanted creature doesn't untap during its controller's untap step.","keywords":["Enchant"]}"#;
        let compiled = crate::compile_json_line(source, &ruleset).expect("color Aura");
        let [target] = compiled.abilities[0].spec.targets.as_slice() else {
            panic!("one Aura target");
        };
        let crate::TargetSpecPredicate::ObjectMatching {
            domain: vizier_content_magic::TargetObjectDomain::Permanent,
            predicate: vizier_rules::ObjectPredicate::All(parts),
            inputs,
        } = &target.predicate
        else {
            panic!("expected colored creature predicate");
        };
        assert!(inputs.is_empty());
        assert_eq!(parts.len(), 2);
        assert!(parts.contains(&ObjectPredicate::CardTypes(
            crate::PermanentType::Creature.runtime_bit(),
        )));
        let colors = parts
            .iter()
            .find_map(|part| match part {
                ObjectPredicate::Any(colors) => Some(colors),
                _ => None,
            })
            .expect("color alternatives");
        assert_eq!(colors.len(), 2);
        assert!(colors.contains(&ObjectPredicate::Colors(
            crate::ManaColor::Red.runtime_bit()
        )));
        assert!(colors.contains(&ObjectPredicate::Colors(
            crate::ManaColor::Green.runtime_bit()
        )));
        let evidence = crate::draft_evidence(&[compiled]).expect("draft evidence");
        let bytes = crate::compile_cardpack_artifact(source, &evidence).expect("artifact");
        let loaded = crate::load_cardpack(&bytes).expect("load artifact");
        let report = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&loaded.catalog).expect("rendered text"),
            "Enchant red or green creature\nEnchanted creature doesn't untap during its controller's untap step."
        );
    }
}
