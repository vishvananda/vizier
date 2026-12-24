use super::{TargetSpecPredicate, TriggerEventKind, TriggerSubject};

pub(crate) fn assert_attached_damage_contract() {
    let cases = [
        (
            "When enchanted creature is dealt damage, destroy it.",
            TriggerSubject::DamageRecipientAttachedObject,
            None,
        ),
        (
            "Whenever enchanted creature deals damage to a creature, destroy the other creature.",
            TriggerSubject::AttachedDamageRecipientObject,
            Some(TargetSpecPredicate::PermanentTypes(vec![
                crate::PermanentType::Creature,
            ])),
        ),
        (
            "Whenever enchanted creature deals damage to a player, that player discards two cards.",
            TriggerSubject::AttachedObject,
            Some(TargetSpecPredicate::Player),
        ),
    ];
    for (text, subject, filter) in cases {
        let text = format!("Enchant creature\n{text}");
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000b506",
            "name": "Generic Attached Damage Observer", "layout": "normal",
            "type_line": "Enchantment — Aura", "oracle_text": text,
        })
        .to_string();
        let ruleset = crate::default_ruleset().unwrap();
        let card = crate::compile_json_line(&source, &ruleset).unwrap();
        assert_eq!(card.coverage.status, crate::CoverageStatus::Parsed);
        let actual = card
            .abilities
            .iter()
            .find(|ability| ability.spec.kind == crate::AbilityKind::Triggered)
            .expect("compiled attached damage trigger");
        let trigger = actual.spec.trigger.as_ref().expect("damage trigger");
        assert_eq!(trigger.event, TriggerEventKind::Damage);
        assert_eq!(trigger.subject, subject);
        assert_eq!(trigger.object_filter, filter);
        assert!(actual.display.is_some());
        if subject == TriggerSubject::AttachedObject {
            assert_eq!(
                actual.trigger_captures,
                Some(vec![crate::TriggerCapture::DefendingPlayer])
            );
        }
        if subject == TriggerSubject::AttachedDamageRecipientObject {
            assert!(
                matches!(actual.program.parameters.as_slice(), [object] if object.value_type == vizier_rules::ValueType::Object)
            );
            assert!(actual.program.operations.iter().any(|op| matches!(op, vizier_rules::Operation::AsTarget { input, .. } if *input == actual.program.parameters[0])));
        }
        let evidence = crate::draft_evidence(&[card]).unwrap();
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
        let pack = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
        let rendered = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&pack.catalog).unwrap(), text);
    }
}
