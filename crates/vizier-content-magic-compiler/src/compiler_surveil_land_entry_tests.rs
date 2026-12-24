use crate::{AbilityZone, TriggerEventKind, TriggerSubject};
use vizier_rules::{ActionKind, MAXIMUM_BOUNDED_ITEMS, Operation, ProgramKind};

pub(super) fn assert_land_entry_surveil_contract() {
    land_entry_surveil_compiles_roundtrips_and_renders_composed_lands();
}

fn land_entry_surveil_compiles_roundtrips_and_renders_composed_lands() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    for count in [1, 2, 3, MAXIMUM_BOUNDED_ITEMS] {
        for (type_line, prefix, mana_reminder) in [
            ("Land", "", ""),
            (
                "Land — Mountain Forest",
                "This land enters tapped.\n",
                "\n({T}: Add {R} or {G}.)",
            ),
            (
                "Land — Mountain Plains",
                "This land enters tapped.\n",
                "\n({T}: Add {W} or {R}.)",
            ),
            (
                "Land — Forest Island",
                "This land enters tapped.\n",
                "\n({T}: Add {U} or {G}.)",
            ),
            (
                "Land — Forest Plains",
                "This land enters tapped.\n",
                "\n({T}: Add {W} or {G}.)",
            ),
        ] {
            let oracle = format!("{prefix}When this land enters, surveil {count}.");
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000000001",
                "name": "Generic Surveilling Land", "layout": "normal",
                "type_line": type_line, "keywords": ["Surveil"],
                "oracle_text": oracle
            })
            .to_string();
            let compiled = crate::compiler::compile_oracle_fixture(&source, &ruleset)
                .expect("land entry surveil");
            let ability = compiled
                .abilities
                .iter()
                .find(|ability| ability.spec.trigger.is_some())
                .expect("entry trigger");
            let trigger = ability.spec.trigger.as_ref().expect("entry trigger");
            assert_eq!(trigger.event, TriggerEventKind::ZoneChange);
            assert_eq!(trigger.subject, TriggerSubject::Source);
            assert_eq!(trigger.from_zone, None);
            assert_eq!(trigger.to_zone, Some(AbilityZone::Battlefield));
            assert_eq!(ability.program.kind, ProgramKind::TriggerResolution);
            for kind in [ActionKind::InspectLibraryTop, ActionKind::ReorderRegionTop] {
                assert!(ability.program.operations.iter().any(|op| matches!(op,
                    Operation::ApplyAction { kind: found, item_bound, .. }
                        if *found == kind && *item_bound == count)));
            }
            // The artifact compiles through the default pipeline.
            let compiled = crate::compile_json_line(&source, &ruleset).expect("default pipeline");
            let evidence = crate::draft_evidence(&[compiled]).expect("evidence");
            let bytes = crate::compile_cardpack_artifact(&source, &evidence).expect("artifact");
            let pack = crate::load_cardpack(&bytes).expect("roundtrip");
            crate::catalog_ability_shapes(&pack.catalog).expect("typed trigger");
            let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
                .render_card(pack.catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert_eq!(
                report.plain_text(&pack.catalog).expect("text"),
                format!("{oracle}{mana_reminder}")
            );
        }
    }
}
