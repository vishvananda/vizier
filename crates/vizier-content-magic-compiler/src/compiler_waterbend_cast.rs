//! Mandatory waterbend costs are cast-time payment metadata, never an entry effect.
#[cfg(test)]
pub(crate) mod tests {
    use crate::{ReminderPolicy, RulesTextRenderer};

    fn spell_source(cost: &str) -> String {
        serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000002672",
            "name": "Generic Waterbend Spell", "layout": "normal",
            "type_line": "Sorcery", "mana_cost": "{U}", "keywords": ["Waterbend"],
            "oracle_text": format!("{cost}\nDraw a card."),
        })
        .to_string()
    }

    pub(crate) fn casting_cost_composes_with_keywords_and_entry_and_roundtrips() {
        let base = crate::default_ruleset().unwrap();
        let fixture = include_str!("../../../fixtures/cards/waterbend-casting.jsonl");
        let mut source: serde_json::Value = serde_json::from_str(fixture).unwrap();
        source["keywords"] = serde_json::json!(["Scry", "Flying", "Ward", "Waterbend"]);
        source["oracle_text"] = serde_json::json!(
            "As an additional cost to cast this spell, waterbend {2}.\nFlying, ward {2}\nWhen this creature enters, scry 2."
        );
        let source = source.to_string();
        let compiled = crate::compile_json_line(&source, &base).unwrap();
        assert_eq!(compiled.abilities.len(), 3);
        assert_eq!(
            compiled.abilities[0].spec.additional_costs,
            [crate::AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::Waterbend(2)
            )]
        );
        assert_eq!(
            compiled.abilities[0].program.operations,
            [vizier_rules::Operation::Return]
        );
        let evidence = crate::draft_evidence(&[compiled]).unwrap();
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        let catalog = &loaded.catalog;
        let rendered =
            RulesTextRenderer::new(catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(catalog).unwrap(),
            "As an additional cost to cast this spell, waterbend {2}.\nFlying, ward {2}\nWhen this creature enters, scry 2."
        );
        let spell = crate::compile_oracle_fixture(
            &spell_source("As an additional cost to cast this spell, waterbend {2}."),
            &base,
        )
        .expect("waterbend and draw compile together");
        let [body] = spell.abilities.as_slice() else {
            panic!("one spell body");
        };
        let body = &body.spec;
        assert_eq!(
            body.effects.len(),
            1,
            "the casting cost must not discard a joined spell body"
        );
        assert_eq!(
            body.additional_costs,
            [crate::AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::Waterbend(2)
            )]
        );
    }

    pub(crate) fn casting_cost_requires_its_whole_printed_generic_cost() {
        let base = crate::default_ruleset().unwrap();
        for clause in [
            "As an additional cost to cast this spell, waterbend {W}.",
            "As an additional cost to cast this spell, waterbend {X}.",
            "As an additional cost to cast this spell, waterbend {2} sometimes.",
            "As an additional cost to cast this spell, waterbend {2}",
        ] {
            assert!(
                crate::compile_oracle_fixture(&spell_source(clause), &base).is_err(),
                "{clause}"
            );
        }
        for amount in [0, 1, 2, 5, 10] {
            let cost = format!("As an additional cost to cast this spell, waterbend {{{amount}}}.");
            let compiled = crate::compile_oracle_fixture(&spell_source(&cost), &base)
                .unwrap_or_else(|coverage| panic!("{cost}: {coverage:?}"));
            assert_eq!(
                compiled.abilities[0].spec.additional_costs,
                [crate::AdditionalCostSpec::Extension(
                    crate::AdditionalCostExtension::Waterbend(amount)
                )]
            );
        }
    }
}
