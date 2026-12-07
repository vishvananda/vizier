#[cfg(test)]
pub(crate) mod tests {
    use crate::{AdditionalCostSpec, PermanentType, TargetSpecPredicate};

    pub(crate) fn compiles_a_spell_with_the_sacrifice_or_pay_cost() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-0000000000a1","name":"Generic Dr. Cinder","layout":"normal","mana_cost":"{1}{B}","type_line":"Instant","oracle_text":"As an additional cost to cast this spell, sacrifice a creature or enchantment or pay {2}.\nGeneric Dr. Cinder deals 5 damage to target creature. If that creature would die this turn, exile it instead."}"#;
        let compiled = crate::compile_oracle_fixture(source, &ruleset)
            .expect("generic sacrifice-or-pay spell");
        assert!(matches!(
            compiled.abilities[0].spec.additional_costs.as_slice(),
            [AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::SacrificePermanentOrPay {
                    predicate: TargetSpecPredicate::PermanentTypes(types),
                    amount: 2,
                }
            )] if types == &[PermanentType::Creature, PermanentType::Enchantment]
        ));
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        let report = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(report.is_complete(), "{report:?}");
        let source: serde_json::Value = serde_json::from_str(source).unwrap();
        assert_eq!(
            report.plain_text(&loaded.catalog).unwrap(),
            source["oracle_text"].as_str().unwrap()
        );
    }
    #[test]
    fn printed_eaten_alive_preserves_colored_alternative_and_rendering() {
        let source = r#"{"oracle_id":"d437ecc2-2fd3-4ad3-b23e-217f55e58dae","name":"Eaten Alive","layout":"normal","mana_cost":"{B}","type_line":"Sorcery","oracle_text":"As an additional cost to cast this spell, sacrifice a creature or pay {3}{B}.\nExile target creature or planeswalker."}"#;
        let ruleset = crate::default_ruleset().unwrap();
        let compiled = crate::compile_oracle_fixture(source, &ruleset).unwrap();
        let [
            AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::SacrificePermanentOrPayMana { predicate, mana },
            ),
        ] = compiled.abilities[0].spec.additional_costs.as_slice()
        else {
            panic!("typed sacrifice-or-pay cost");
        };
        assert_eq!(
            *predicate,
            TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature])
        );
        assert_eq!(
            mana.symbols,
            vec![
                crate::ManaSymbol::Generic(3),
                crate::ManaSymbol::Kind(crate::ManaKind::Black)
            ]
        );
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        let report = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(report.is_complete(), "{report:?}");
        let parsed: serde_json::Value = serde_json::from_str(source).unwrap();
        assert_eq!(
            report.plain_text(&loaded.catalog).unwrap(),
            parsed["oracle_text"].as_str().unwrap()
        );
    }
}
