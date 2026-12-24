use crate::{PermanentType, TargetSpecPredicate};

pub(crate) fn predicate() -> TargetSpecPredicate {
    TargetSpecPredicate::PermanentCharacteristics {
        required_types: Vec::new(),
        required_colors: Vec::new(),
        required_subtypes: Vec::new(),
        required_keywords: Vec::new(),
        required_supertypes: Vec::new(),
        excluded_types: vec![PermanentType::Land],
        excluded_colors: Vec::new(),
        excluded_supertypes: Vec::new(),
        excluded_subtypes: Vec::new(),
        excluded_keywords: Vec::new(),
        controller: crate::TargetSpecControllerRelation::Any,
        owner: crate::TargetSpecOwnerRelation::Any,
        nontoken: false,
        attacking: None,
        exclude_source: false,
        comparisons: Vec::new(),
    }
}

#[cfg(test)]
pub(super) mod tests {
    use vizier_rules::{Operation, QueryKind};

    const RETURN: &str = "Return target nonland permanent to its owner's hand.";

    fn source(text: &str, card_type: &str) -> String {
        serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000987",
            "name": "Generic Nonland Return",
            "layout": "normal",
            "mana_cost": "{U}",
            "type_line": card_type,
            "oracle_text": text,
            "keywords": [],
        })
        .to_string()
    }

    fn nonland_return_lowers_to_existing_typed_owner_move() {
        let ruleset = crate::default_ruleset().unwrap();
        // Spells and activations lower through their nodes: the target reads
        // the object predicate and the program moves it to its owner's hand.
        for (text, card_type) in [
            (RETURN.to_owned(), "Instant"),
            (RETURN.to_owned(), "Sorcery"),
            (format!("{{U}}: {RETURN}"), "Artifact"),
        ] {
            let compiled = crate::compile_json_line(&source(&text, card_type), &ruleset).unwrap();
            let ability = &compiled.abilities[0];
            assert_eq!(
                ability.spec.targets[0].predicate,
                crate::TargetSpecPredicate::ObjectMatching {
                    domain: vizier_content_magic::TargetObjectDomain::Permanent,
                    predicate: vizier_rules::ObjectPredicate::Not(Box::new(
                        vizier_rules::ObjectPredicate::CardTypes(
                            crate::PermanentType::Land.runtime_bit()
                        )
                    )),
                    inputs: Vec::new(),
                }
            );
            assert!(ability.program.operations.iter().any(|op| matches!(
                op,
                Operation::Query {
                    kind: QueryKind::Owner,
                    ..
                }
            )));
            assert!(
                crate::compiler_drk_capability_tests::steps(ability).contains(
                    &crate::compiler_drk_capability_tests::Step::Event(
                        vizier_rules::ProposalKind::ZoneMove
                    )
                )
            );
        }
    }

    fn nonland_return_composes_and_renders_from_typed_catalog() {
        let ruleset = crate::default_ruleset().unwrap();
        for (text, card_type) in [
            (RETURN.to_owned(), "Instant"),
            (format!("{RETURN} Surveil 1."), "Sorcery"),
            (format!("{{U}}: {RETURN}"), "Artifact"),
        ] {
            let compiled = crate::compile_json_line(&source(&text, card_type), &ruleset).unwrap();
            let catalog = crate::compile_catalog(
                &ruleset,
                vec![compiled],
                None,
                crate::CatalogRulesTextPolicy::RequireComplete,
            )
            .unwrap()
            .catalog;
            let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{text}: {report:?}");
            assert_eq!(report.plain_text(&catalog).unwrap(), text);
        }
    }

    pub(crate) fn assert_nonland_return_contract() {
        nonland_return_lowers_to_existing_typed_owner_move();
        nonland_return_composes_and_renders_from_typed_catalog();
    }
}
