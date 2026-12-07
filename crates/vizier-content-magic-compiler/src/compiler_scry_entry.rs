//! Entry scry uses the same library action as spell and activated scry.

#[cfg(test)]
#[path = "compiler_scry_artifact_tests.rs"]
mod artifact_tests;
#[cfg(test)]
#[path = "compiler_scry_land_entry_tests.rs"]
mod land_tests;

#[cfg(test)]
pub(super) mod tests {

    pub(crate) fn check_entry_scry() {
        entry_scry_class_decoder_requires_exact_controller_library_action();
        super::land_tests::check_land_entry_scry();
        super::artifact_tests::check_artifact_entry_scry();
        entry_scry_compiles_and_renders_through_shared_action();
    }
    use vizier_rules::{ActionKind, MAXIMUM_BOUNDED_ITEMS, Operation, ProgramKind, ValueType};

    fn entry_scry_compiles_and_renders_through_shared_action() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        for count in [1, 2, 3, MAXIMUM_BOUNDED_ITEMS] {
            let oracle = format!("When this creature enters, scry {count}.");
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000000001",
                "name": "Generic Entry Scry Creature",
                "layout": "normal", "type_line": "Creature — Wizard",
                "power": "1", "toughness": "3", "keywords": ["Scry"],
                "oracle_text": oracle
            })
            .to_string();
            let compiled = crate::compile_json_line(&source, &ruleset).expect("entry scry");
            let ability = &compiled.abilities[0];
            let trigger = ability.spec.trigger.as_ref().expect("entry trigger");
            assert_eq!(trigger.event, crate::TriggerEventKind::ZoneChange);
            assert_eq!(trigger.subject, crate::TriggerSubject::Source);
            assert_eq!(trigger.from_zone, None);
            assert_eq!(trigger.to_zone, Some(crate::AbilityZone::Battlefield));
            assert_eq!(ability.spec.effects, [super::super::scry_effect(count)]);
            let program = &ability.program;
            assert_eq!(program.kind, ProgramKind::TriggerResolution);
            assert_eq!(program.parameters.len(), 1);
            assert_eq!(program.parameters[0].value_type, ValueType::Player);
            assert!(
                program
                    .operations
                    .iter()
                    .any(|operation| matches!(operation,
                Operation::ApplyAction { kind: ActionKind::ReorderRegionTop, item_bound, .. }
                    if *item_bound == count))
            );
            let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
                .expect("linked");
            let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
            crate::catalog_ability_shapes(&catalog).expect("typed trigger");
            let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{:?}", rendered.errors);
            assert_eq!(rendered.plain_text(&catalog).expect("text"), oracle);
        }
    }

    fn entry_scry_class_decoder_requires_exact_controller_library_action() {
        let ruleset = crate::default_ruleset().unwrap();
        for count in [1, 2, 3, MAXIMUM_BOUNDED_ITEMS] {
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000000001",
                "name": "Generic Entry Scry Creature", "layout": "normal",
                "type_line": "Creature — Wizard", "power": "1", "toughness": "3",
                "mana_cost": "{U}", "keywords": ["Flying", "Scry"],
                "oracle_text": format!("Flying\nWhen this creature enters, scry {count}.")
            });
            let compiled = crate::compile_json_line(&source.to_string(), &ruleset).unwrap();
            let linked =
                crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
            let mut catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
            let ability = catalog
                .abilities
                .iter()
                .find(|ability| ability.kind == crate::AbilityKind::Triggered)
                .unwrap()
                .clone();
            assert_eq!(crate::decode_enters_scry(&catalog, &ability), Some(count));
            let program_id = ability.programs.resolution.unwrap();
            let program = &mut catalog.programs[usize::try_from(program_id.index()).unwrap()];
            if let Operation::ApplyAction { inputs, .. } = &mut program.operations[2] {
                inputs[3] = vizier_rules::Register::new(9, ValueType::Region);
            }
            assert_eq!(crate::decode_enters_scry(&catalog, &ability), None);
        }
    }
}
