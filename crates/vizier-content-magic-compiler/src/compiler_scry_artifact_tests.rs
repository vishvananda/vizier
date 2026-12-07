use crate::{AbilityAst, AbilityZone, EffectSpec, TriggerEventKind, TriggerSubject};
use vizier_rules::{ActionKind, MAXIMUM_BOUNDED_ITEMS, Operation};

pub(super) fn check_artifact_entry_scry() {
    artifact_entry_scry_uses_source_trigger_and_existing_library_action();
}

fn artifact_entry_scry_uses_source_trigger_and_existing_library_action() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    for count in [1, 2, 3, MAXIMUM_BOUNDED_ITEMS] {
        let oracle = format!("When this artifact enters, scry {count}.");
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000001",
            "name": "Generic Entry Scry Artifact", "layout": "normal",
            "type_line": "Artifact", "keywords": ["Scry"],
            "oracle_text": oracle
        })
        .to_string();
        let card = crate::compile_json_line(&source, &ruleset).expect("entry scry");
        assert!(matches!(&card.abilities[0].ast,
            AbilityAst::TriggeredEffects { trigger, effects, .. }
            if trigger.subject == TriggerSubject::Source
                && trigger.event == TriggerEventKind::ZoneChange
                && trigger.from_zone.is_none()
                && trigger.to_zone == Some(AbilityZone::Battlefield)
                && matches!(effects.as_slice(), [EffectSpec::ReorderRegionTop { count: n, .. }] if *n == count)
        ));
        assert!(
            card.abilities[0]
                .program
                .operations
                .iter()
                .any(|op| matches!(op,
                    Operation::ApplyAction { kind: ActionKind::ReorderRegionTop, item_bound, .. }
                    if *item_bound == count
                ))
        );
        let linked =
            crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("linked");
        let catalog = crate::build_catalog(vec![card], &linked).expect("catalog");
        crate::catalog_ability_shapes(&catalog).expect("decode existing typed trigger");
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).expect("text"), oracle);
    }
}
