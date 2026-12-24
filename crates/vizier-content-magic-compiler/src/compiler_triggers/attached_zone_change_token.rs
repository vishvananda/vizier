//! Create defined tokens when the creature enchanted by an Aura changes zones.

#[cfg(test)]
pub(crate) mod tests {

    pub(crate) fn attached_token_oracle_text_compiles_renders_and_roundtrips_without_identity() {
        let cases = [
            (
                "00000000-0000-4000-8000-00000000fa11",
                "Generic Griffin Aura",
                "Enchant creature\nEnchanted creature gets +2/+2 and has flying.\nWhen enchanted creature dies, create a 2/2 white Griffin creature token with flying.",
            ),
            (
                "00000000-0000-4000-8000-00000000fa12",
                "Generic Soldier Aura",
                "Enchant creature you control\nWhen enchanted creature dies, create X 1/1 white Soldier creature tokens, where X is its power.",
            ),
            (
                "00000000-0000-4000-8000-00000000fa13",
                "Generic Spirit Aura",
                "Enchant creature\nEnchanted creature gets +1/+1.\nWhen enchanted creature leaves the battlefield, create a 1/1 white Spirit creature token with flying.",
            ),
        ];
        for (id, name, oracle_text) in cases {
            let source = serde_json::json!({
                "oracle_id": id,
                "name": name,
                "layout": "normal",
                "type_line": "Enchantment — Aura",
                "oracle_text": oracle_text,
                "keywords": ["Enchant"]
            })
            .to_string();
            let compiled =
                crate::compile_oracle_fixture(&source, &crate::default_ruleset().expect("ruleset"))
                    .unwrap_or_else(|failure| {
                        panic!("Oracle compilation failed: {:#?}", failure.diagnostics)
                    });
            assert_eq!(compiled.coverage.status, crate::CoverageStatus::Parsed);
            let evidence = crate::draft_evidence(&[compiled]).expect("card evidence");
            let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence)
                .expect("compile cardpack artifact");
            let loaded = crate::load_cardpack(&bytes).expect("load cardpack artifact");
            assert_eq!(
                crate::encode_cardpack(&loaded).expect("encode cardpack"),
                bytes
            );
            crate::catalog_ability_shapes(&loaded.catalog).expect("catalog ability shapes");
            let report =
                crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
                    .render_card(loaded.catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert_eq!(report.plain_text(&loaded.catalog).unwrap(), oracle_text);
        }
    }
}
