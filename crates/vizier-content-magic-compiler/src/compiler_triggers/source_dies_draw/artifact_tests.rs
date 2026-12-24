use crate::{
    AbilityZone, CoverageStatus, ReminderPolicy, RulesTextRenderer, TriggerControllerScope,
    TriggerSubject,
};

const TEXT: &str = "When this artifact is put into a graveyard from the battlefield, draw a card.";

pub(super) fn artifact_death_draw_compiles_renders_and_roundtrips() {
    for name in ["Generic Memorial", "Another Unrelated Artifact"] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000f199",
            "name": name, "layout": "normal", "mana_cost": "{1}",
            "type_line": "Artifact", "oracle_text": TEXT,
        })
        .to_string();
        let card =
            crate::compile_oracle_fixture(&source, &crate::default_ruleset().unwrap()).unwrap();
        assert_eq!(card.coverage.status, CoverageStatus::Parsed);
        let ability = &card.abilities[0];
        let trigger = ability.spec.trigger.as_ref().unwrap();
        assert_eq!(trigger.subject, TriggerSubject::Source);
        assert_eq!(trigger.from_zone, Some(AbilityZone::Battlefield));
        assert_eq!(trigger.to_zone, Some(AbilityZone::Graveyard));
        assert_eq!(trigger.controller_scope, TriggerControllerScope::Any);
        assert!(trigger.object_filter.is_none());
        let evidence = crate::draft_evidence(&[card]).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        let report = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&loaded.catalog).unwrap(), TEXT);
    }
}
