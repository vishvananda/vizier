use crate::{
    AbilityAst, AbilityZone, SourceTapCondition, TriggerControllerScope, TriggerEventKind,
    TriggerStep,
};
use vizier_rules::{ActionKind, MAXIMUM_BOUNDED_ITEMS, Operation, ProgramKind};

pub(super) fn upkeep_surveil_compiles_roundtrips_and_renders_without_card_identity() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    for count in [1, 2, 3, MAXIMUM_BOUNDED_ITEMS] {
        for type_line in ["Enchantment", "Artifact", "Creature — Wizard"] {
            let oracle = format!("At the beginning of your upkeep, surveil {count}.");
            let mut source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000000001",
                "name": "Generic Upkeep Survey", "layout": "normal",
                "type_line": type_line, "keywords": ["Surveil"],
                "oracle_text": oracle
            });
            if type_line.starts_with("Creature") {
                source["power"] = "1".into();
                source["toughness"] = "3".into();
            }
            let source = source.to_string();
            let compiled = crate::compile_json_line(&source, &ruleset).expect("upkeep surveil");
            let ability = &compiled.abilities[0];
            assert!(matches!(
                &ability.ast,
                AbilityAst::TriggeredEffects { trigger, active_zones, targets, effects, .. }
                    if trigger.event == TriggerEventKind::StepOrPhase
                    && trigger.step == Some(TriggerStep::Upkeep)
                    && trigger.controller_scope == TriggerControllerScope::SourceController
                    && trigger.source_tap_condition == SourceTapCondition::Any
                    && active_zones == &[AbilityZone::Battlefield]
                    && targets.is_empty()
                    && effects == &[super::super::effect(count)]
            ));
            assert_eq!(ability.mechanic_id, "trigger.upkeep_controller_surveil");
            assert_eq!(ability.program.kind, ProgramKind::TriggerResolution);
            for kind in [ActionKind::InspectLibraryTop, ActionKind::ReorderRegionTop] {
                assert!(ability.program.operations.iter().any(|op| matches!(op,
                    Operation::ApplyAction { kind: found, item_bound, .. }
                        if *found == kind && *item_bound == count)));
            }
            let evidence = crate::draft_evidence(&[compiled]).expect("evidence");
            let bytes = crate::compile_cardpack_artifact(&source, &evidence).expect("artifact");
            let pack = crate::load_cardpack(&bytes).expect("roundtrip");
            crate::catalog_ability_shapes(&pack.catalog).expect("typed trigger");
            let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
                .render_card(pack.catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert_eq!(report.plain_text(&pack.catalog).expect("text"), oracle);
        }
    }
}
