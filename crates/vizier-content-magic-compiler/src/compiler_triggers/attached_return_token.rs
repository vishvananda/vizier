//! An attached creature's death returns its Aura and creates a token.

#[cfg(test)]
pub(crate) mod tests {

    pub(crate) fn nurgles_rot_oracle_compiles() {
        let source = serde_json::json!({
            "oracle_id": "1b01dcff-0639-4ed0-bd9e-f28429cb803d",
            "name": "Nurgle's Rot",
            "layout": "normal",
            "mana_cost": "{B}",
            "type_line": "Enchantment — Aura",
            "oracle_text": "Enchant creature an opponent controls\nWhen enchanted creature dies, return this card to its owner's hand and you create a 1/3 black Demon creature token named Plaguebearer of Nurgle.",
            "keywords": ["Enchant"],
        })
        .to_string();
        let compiled =
            crate::compile_oracle_fixture(&source, &crate::default_ruleset().expect("ruleset"))
                .unwrap_or_else(|error| panic!("Nurgle's Rot: {error:#?}"));
        let evidence = crate::draft_evidence(&[compiled]).expect("draft evidence");
        let artifact =
            crate::compile_oracle_fixture_artifact(&source, &evidence).expect("cardpack");
        let catalog = crate::load_cardpack(&artifact)
            .expect("decoded cardpack")
            .catalog;
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).expect("rendered text"),
            "Enchant creature an opponent controls\nWhen enchanted creature dies, return this card to its owner's hand and you create a 1/3 black Demon creature token named Plaguebearer of Nurgle."
        );
    }
}
