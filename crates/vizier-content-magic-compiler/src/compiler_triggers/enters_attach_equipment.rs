#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn assert_equipment_entry_attachment_compiles_and_renders() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000e017","name":"Generic Entry Equipment","layout":"normal","mana_cost":"{1}","type_line":"Artifact — Equipment","oracle_text":"When this Equipment enters, attach it to target creature you control.\nEquipped creature gets +1/+1.\nEquip {2}"}"#;
        let ruleset = crate::default_ruleset().expect("ruleset");
        let node = crate::compile_json_line(source, &ruleset).expect("equipment compiles");
        let result = crate::compile_catalog(
            &ruleset,
            vec![node],
            None,
            crate::CatalogRulesTextPolicy::AllowSyntheticOverlay,
        )
        .expect("catalog");
        let catalog = result.catalog;
        let rendered = vizier_content_magic::RulesTextRenderer::new(
            &catalog,
            vizier_content_magic::ReminderPolicy::None,
        )
        .render_card(catalog.cards[0].id);
        assert!(rendered.errors.is_empty(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&catalog).expect("plain text"),
            "When this Equipment enters, attach it to target creature you control.\nEquipped creature gets +1/+1.\nEquip {2}"
        );
    }
}
