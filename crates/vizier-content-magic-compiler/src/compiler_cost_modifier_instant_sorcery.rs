//! Magic's typed spell-type filter feeds the existing mana cost pipeline.
#[cfg(test)]
pub(crate) mod tests {
    use crate::*;

    pub(crate) fn assert_support() {
        compiles_decodes_and_roundtrips_variable_reductions();
        refuses_malformed_reduction_programs();
    }

    fn compiles_decodes_and_roundtrips_variable_reductions() {
        let ruleset = default_ruleset().expect("ruleset");
        for amount in [1, 2, 7] {
            let text =
                format!("Instant and sorcery spells you cast cost {{{amount}}} less to cast.");
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-00000000c108",
                "name": "Generic Spell Cost Teacher", "layout": "normal",
                "mana_cost": "{2}", "type_line": "Artifact", "oracle_text": text,
            });
            let compiled =
                crate::compile_oracle_fixture(&source.to_string(), &ruleset).expect("compile");
            assert_eq!(
                decode_static_cost_modifier(&compiled.abilities[0].program),
                Ok(StaticCostModifier::InstantSorcerySpellReduction { generic: amount })
            );
            let linked =
                ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("link");
            let catalog = build_catalog(vec![compiled.clone()], &linked).expect("catalog");
            let evidence = draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
            let bytes = crate::compile_oracle_fixture_artifact(&source.to_string(), &evidence)
                .expect("encode");
            let loaded = load_cardpack(&bytes).expect("decode");
            assert_eq!(loaded.catalog, catalog);
            let decoded = loaded.catalog;
            let rendered = RulesTextRenderer::new(&decoded, ReminderPolicy::Standard)
                .render_card(decoded.cards[0].id)
                .plain_text(&decoded)
                .expect("render");
            assert_eq!(rendered, text);
        }
    }

    fn refuses_malformed_reduction_programs() {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000c108",
            "name": "Generic Spell Cost Teacher", "layout": "normal", "type_line": "Artifact",
            "oracle_text": "Instant and sorcery spells you cast cost {1} less to cast.",
        });
        let ruleset = default_ruleset().expect("ruleset");
        let card = crate::compile_oracle_fixture(&source.to_string(), &ruleset).expect("compile");
        let program = &card.abilities[0].program;
        for value in [0, -1, i64::MAX] {
            let mut bad = program.clone();
            let vizier_rules::Operation::ConstInt { value: amount, .. } = &mut bad.operations[0]
            else {
                panic!("amount")
            };
            *amount = value;
            assert!(decode_static_cost_modifier(&bad).is_err());
        }
        let mut bad = program.clone();
        let vizier_rules::Operation::EmitRestriction { inputs, .. } = &mut bad.operations[1] else {
            panic!("restriction")
        };
        inputs.clear();
        assert!(decode_static_cost_modifier(&bad).is_err());
        let mut bad = program.clone();
        bad.kind = vizier_rules::ProgramKind::Resolution;
        assert!(decode_static_cost_modifier(&bad).is_err());
    }
}
