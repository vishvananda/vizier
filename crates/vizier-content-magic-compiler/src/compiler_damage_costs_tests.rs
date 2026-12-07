use crate::{AdditionalCostSpec, NumberExpr, NumberVariable, TargetSpecPredicate, default_ruleset};

pub(super) fn assert_assigned_x_damage_oracle_sources_compile() {
    for (sources, oracle_id) in [
        (
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../fixtures/cards/sets/VIS/candidates.jsonl"
            )),
            "b8c8cde9-34db-4185-86f5-4289969880c5",
        ),
        (
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../fixtures/cards/sets/ONE/candidates.jsonl"
            )),
            "a84cc828-8d1b-4e61-a13f-60124e2ee35f",
        ),
    ] {
        let source = sources
            .lines()
            .find(|line| line.contains(oracle_id))
            .expect("assigned Oracle source");
        let compiled = crate::compile_oracle_fixture(source, &default_ruleset().expect("ruleset"))
            .unwrap_or_else(|_| panic!("assigned Oracle source {oracle_id} must compile"));
        let evidence =
            crate::draft_evidence(std::slice::from_ref(&compiled)).expect("draft evidence");
        let bytes = crate::compile_oracle_fixture_artifact(source, &evidence)
            .unwrap_or_else(|error| panic!("{oracle_id}: {error}"));
        let loaded = crate::load_cardpack(&bytes).expect("assigned cardpack loads");
        let source_value = serde_json::from_str::<serde_json::Value>(source).expect("Oracle JSON");
        let expected = source_value
            .get("oracle_text")
            .and_then(serde_json::Value::as_str)
            .expect("Oracle text");
        let rendered = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id)
            .plain_text(&loaded.catalog)
            .expect("plain text");
        assert_eq!(rendered, expected, "{oracle_id}");
    }
}

pub(super) fn assert_x_damage_cards_keep_their_additional_costs_in_the_typed_ability() {
    for (index, oracle_text) in [
        (
            1,
            "As an additional cost to cast this spell, return X Islands you control to their owner's hand.\nThis spell deals X damage divided as you choose among any number of target creatures.",
        ),
        (
            2,
            "As an additional cost to cast this spell, sacrifice an artifact or creature with mana value X.\nThis spell deals X damage divided as you choose among any number of target creatures.",
        ),
    ] {
        let source = format!(
            r#"{{"oracle_id":"00000000-0000-4000-8000-0000000003{index:02}","name":"Generic Chosen-Damage Spell","layout":"normal","mana_cost":"{{1}}{{R}}","type_line":"Sorcery","oracle_text":"{}"}}"#,
            oracle_text.replace('\n', "\\n")
        );
        let compiled = crate::compile_oracle_fixture(&source, &default_ruleset().expect("ruleset"))
            .expect("chosen-damage spell compiles");
        assert_eq!(compiled.abilities.len(), 1, "{oracle_text}\n{compiled:#?}");
        let [cost] = compiled.abilities[0].spec.additional_costs.as_slice() else {
            panic!(
                "additional cost missing from typed ability for:\n{oracle_text}\n{:#?}",
                compiled.abilities[0].ast
            );
        };
        match (index, cost) {
            (
                1,
                AdditionalCostSpec::Extension(
                    crate::AdditionalCostExtension::ReturnPermanentsToHand { predicate, count },
                ),
            ) => {
                assert_eq!(count, &NumberExpr::Variable(NumberVariable::ChosenX));
                assert!(matches!(
                    predicate,
                    TargetSpecPredicate::PermanentSubtypes(subtypes)
                        if subtypes == &["Island"]
                ));
            }
            (
                2,
                AdditionalCostSpec::Extension(
                    crate::AdditionalCostExtension::SacrificePermanentWithManaValue {
                        predicate,
                        mana_value,
                    },
                ),
            ) => {
                assert_eq!(mana_value, &NumberExpr::Variable(NumberVariable::ChosenX));
                assert!(matches!(
                    predicate,
                    TargetSpecPredicate::PermanentTypes(types)
                        if types == &[crate::PermanentType::Artifact, crate::PermanentType::Creature]
                ));
            }
            _ => panic!("unexpected cost for:\n{oracle_text}\n{cost:#?}"),
        }
    }
}
