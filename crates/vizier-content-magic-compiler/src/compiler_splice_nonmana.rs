//! Nonmana splice delegates selection to the shared grammar and payment to printed costs.

#[cfg(test)]
pub(crate) mod tests {

    pub(crate) fn sacrifice_splice_catalog_hash_roundtrip_and_render() {
        let ruleset = crate::default_ruleset().unwrap();
        for (subject, count) in [
            ("Mountains", "two"),
            ("Forests", "three"),
            ("Plains", "two"),
            ("snow lands", "two"),
            ("artifacts", "two"),
            ("creature", "a"),
        ] {
            let text = format!("You gain 3 life.\nSplice onto Arcane—Sacrifice {count} {subject}.");
            let json = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000004748", "name":"Generic Sacrifice Splice", "layout":"normal", "mana_cost":"{R}", "type_line":"Instant — Arcane", "oracle_text":text, "keywords":["Splice"]}).to_string();
            let card = crate::compile_json_line(&json, &ruleset).expect("compile");
            let original = card.structured_evidence_hash();
            let mut mutant = card.clone();
            mutant.card.faces[0].splice[0].additional_costs.clear();
            assert_ne!(original, mutant.structured_evidence_hash());
            let evidence = crate::draft_evidence(&[card]).unwrap();
            let bytes = crate::compile_cardpack_artifact(&json, &evidence).expect("encode");
            let pack = crate::load_cardpack(&bytes).expect("decode");
            assert_eq!(pack.catalog.faces[0].splice[0].additional_costs.len(), 1);
            let rendered =
                crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
                    .render_card(pack.catalog.cards[0].id)
                    .plain_text(&pack.catalog)
                    .unwrap();
            assert_eq!(rendered, text);
        }
    }
}
