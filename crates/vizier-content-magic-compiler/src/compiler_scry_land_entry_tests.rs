use crate::{AbilityAst, AbilityZone, TriggerEventKind, TriggerSubject};
use vizier_rules::{ActionKind, MAXIMUM_BOUNDED_ITEMS, Operation, ProgramKind};

pub(super) fn check_land_entry_scry() {
    land_entry_scry_compiles_renders_and_roundtrips_without_identity();
}

fn land_entry_scry_compiles_renders_and_roundtrips_without_identity() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    for count in [1, 2, 3, MAXIMUM_BOUNDED_ITEMS] {
        for tapped in [false, true] {
            let oracle = format!(
                "{}When this land enters, scry {count}.\n{{T}}: Add {{C}}.",
                if tapped {
                    "This land enters tapped.\n"
                } else {
                    ""
                }
            );
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-00000000a932",
                "name": "Generic Scry Land", "layout": "normal", "type_line": "Land",
                "oracle_text": oracle,
                "keywords": ["Scry"]
            })
            .to_string();
            let compiled = crate::compile_json_line(&source, &ruleset).expect("compiled land");
            let ability = compiled
                .abilities
                .iter()
                .find(|ability| ability.program.kind == ProgramKind::TriggerResolution)
                .expect("entry trigger");
            assert_eq!(ability.syntax_form, "trigger.source_enters_scry");
            assert_eq!(ability.mechanic_id, ability.syntax_form);
            assert!(matches!(
                &ability.ast,
                AbilityAst::TriggeredEffects { trigger, effects, .. }
                    if trigger.event == TriggerEventKind::ZoneChange
                        && trigger.subject == TriggerSubject::Source
                        && trigger.from_zone.is_none()
                        && trigger.to_zone == Some(AbilityZone::Battlefield)
                        && effects.as_slice() == [super::super::scry_effect(count)]
            ));
            assert!(
                ability
                    .program
                    .operations
                    .iter()
                    .any(|operation| matches!(operation,
                Operation::ApplyAction { kind: ActionKind::ReorderRegionTop, item_bound, .. }
                    if *item_bound == count))
            );
            let evidence = crate::draft_evidence(&[compiled]).expect("evidence");
            let bytes = crate::compile_cardpack_artifact(&source, &evidence).expect("artifact");
            let pack = crate::load_cardpack(&bytes).expect("decoded artifact");
            crate::catalog_ability_shapes(&pack.catalog).expect("typed shapes");
            let rendered =
                crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
                    .render_card(pack.catalog.cards[0].id);
            assert!(rendered.is_complete(), "{:?}", rendered.errors);
            assert_eq!(rendered.plain_text(&pack.catalog).expect("text"), oracle);
        }
    }
}
