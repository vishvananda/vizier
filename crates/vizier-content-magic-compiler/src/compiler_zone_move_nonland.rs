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
    use vizier_rules::{ActionKind, Operation, QueryKind};

    use crate::{EffectSpec, ZoneMoveDestination};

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
        for card_type in ["Instant", "Sorcery"] {
            let compiled = crate::compile_json_line(&source(RETURN, card_type), &ruleset).unwrap();
            let ability = &compiled.abilities[0];
            assert_eq!(ability.spec.targets.len(), 1);
            assert_eq!(ability.spec.targets[0].predicate, super::predicate());
            assert_eq!(
                ability.spec.effects,
                vec![EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(
                    ZoneMoveDestination::OwnerHand.into()
                ))]
            );
            assert!(ability.program.operations.iter().any(|op| matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::RelocateObject,
                    ..
                }
            )));
            assert!(ability.program.operations.iter().any(|op| matches!(
                op,
                Operation::Query {
                    kind: QueryKind::Owner,
                    ..
                }
            )));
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

    fn move_then_surveil_renderer_rejects_changed_operands_and_extra_effects() {
        let ruleset = crate::default_ruleset().unwrap();
        let compiled = crate::compile_json_line(
            &source(&format!("{RETURN} Surveil 2."), "Instant"),
            &ruleset,
        )
        .unwrap();
        let original = crate::compile_catalog(
            &ruleset,
            vec![compiled],
            None,
            crate::CatalogRulesTextPolicy::RequireComplete,
        )
        .unwrap()
        .catalog;
        for mutation in 0..5 {
            let mut catalog = original.clone();
            let id = catalog.abilities[0].programs.resolution.unwrap();
            let program = &mut catalog.programs[id.index() as usize];
            match mutation {
                0 => {
                    let Operation::Query { inputs, .. } = &mut program.operations[1] else {
                        panic!("owner query");
                    };
                    inputs.clear();
                }
                1 => {
                    let Operation::ResolveRegion { kind, .. } = &mut program.operations[8] else {
                        panic!("surveil destination");
                    };
                    *kind = vizier_rules::RegionKind::Hand;
                }
                2 => {
                    let Operation::ConstInt { value, .. } = &mut program.operations[9] else {
                        panic!("surveil count");
                    };
                    *value = 0;
                }
                3 => program.operations.insert(12, program.operations[6].clone()),
                4 => program.operations.swap(6, 11),
                _ => unreachable!(),
            }
            let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(!report.is_complete(), "mutation {mutation}");
        }
    }

    pub(crate) fn assert_nonland_return_contract() {
        nonland_return_lowers_to_existing_typed_owner_move();
        nonland_return_composes_and_renders_from_typed_catalog();
        move_then_surveil_renderer_rejects_changed_operands_and_extra_effects();
    }
}
