use crate::*;

pub(crate) fn cast_token_envelope_uses_typed_spell_subjects_and_embedded_training() {
    let ruleset = default_ruleset().unwrap();
    for (lead, scope, filter) in [
        (
            "you cast a creature spell",
            TriggerControllerScope::SourceController,
            TargetSpecPredicate::SpellType(PermanentType::Creature),
        ),
        (
            "an opponent casts an artifact spell",
            TriggerControllerScope::OpponentOfSourceController,
            TargetSpecPredicate::SpellType(PermanentType::Artifact),
        ),
        (
            "a player casts a spell",
            TriggerControllerScope::Any,
            TargetSpecPredicate::Spell,
        ),
    ] {
        let text = format!(
            "Whenever {lead}, create a 1/1 green and white Human Soldier creature token with training."
        );
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000ca57",
            "name": "Generic Cast Observer", "layout": "normal", "type_line": "Enchantment",
            "oracle_text": text,
        })
        .to_string();
        let card = compile_json_line(&source, &ruleset).unwrap();
        let trigger = card.abilities[0].spec.trigger.as_ref().unwrap();
        assert_eq!(trigger.event, TriggerEventKind::SpellCast);
        assert_eq!(trigger.controller_scope, scope);
        assert_eq!(trigger.object_filter, Some(filter));
        let evidence = draft_evidence(std::slice::from_ref(&card)).unwrap();
        let bytes = compile_cardpack_artifact(&source, &evidence).unwrap();
        let loaded = load_cardpack(&bytes).unwrap();
        assert_eq!(encode_cardpack(&loaded).unwrap(), bytes);
        let report = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&loaded.catalog).unwrap(), text);
        assert_eq!(
            loaded
                .catalog
                .abilities
                .iter()
                .filter(|ability| is_training_keyword(&loaded.catalog, ability))
                .count(),
            1
        );
    }
}
