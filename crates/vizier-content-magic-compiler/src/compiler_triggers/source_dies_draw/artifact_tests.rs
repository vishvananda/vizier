use crate::{
    AbilityAst, AbilityZone, CoverageStatus, EffectSpec, ReminderPolicy, RulesTextRenderer,
    TriggerControllerScope, TriggerPlayer, TriggerSubject,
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
        assert!(matches!(&card.abilities[0].ast,
            AbilityAst::TriggeredEffects { trigger, effects, .. }
            if trigger.subject == TriggerSubject::Source
                && trigger.from_zone == Some(AbilityZone::Battlefield)
                && trigger.to_zone == Some(AbilityZone::Graveyard)
                && trigger.controller_scope == TriggerControllerScope::Any
                && trigger.object_filter.is_none()
                && effects == &[EffectSpec::TriggerPlayerDraw { player: TriggerPlayer::AbilityController, count: 1 }]
        ));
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
