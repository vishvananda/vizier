use super::*;
use crate::{EffectPrimitive, NumberExpr};

pub(crate) fn assert_attached_damage_contract() {
    let cases = [
        (
            "When enchanted creature is dealt damage, destroy it.",
            TriggerSubject::DamageRecipientAttachedObject,
            None,
        ),
        (
            "Whenever enchanted creature deals damage to a creature, destroy the other creature.",
            TriggerSubject::AttachedObject,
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
        let ability = card
            .abilities
            .iter()
            .find(|ability| ability.spec.kind == crate::AbilityKind::Triggered)
            .expect("compiled attached damage trigger");
        let AbilityAst::TriggeredEffects {
            trigger, effects, ..
        } = &ability.ast
        else {
            panic!("expected attached damage trigger");
        };
        assert_eq!(trigger.event, TriggerEventKind::Damage);
        assert_eq!(trigger.subject, subject);
        assert_eq!(trigger.object_filter, filter);
        assert_eq!(trigger.controller_scope, TriggerControllerScope::Any);
        match subject {
            TriggerSubject::DamageRecipientAttachedObject => assert_eq!(
                effects.as_slice(),
                [EffectSpec::DestroyObject {
                    recipient: EffectRecipient::AttachedObject,
                    regeneration_allowed: true,
                }]
            ),
            TriggerSubject::AttachedObject if filter == Some(TargetSpecPredicate::Player) => {
                assert!(matches!(
                    effects.as_slice(),
                    [EffectSpec::Primitive(EffectPrimitive::ChosenDiscard {
                        count: NumberExpr::Constant(2),
                        player: EffectRecipient::TriggerEventPlayer,
                        chooser: EffectRecipient::TriggerEventPlayer,
                    })]
                ));
            }
            TriggerSubject::AttachedObject => assert_eq!(
                effects.as_slice(),
                [EffectSpec::DestroyObject {
                    recipient: EffectRecipient::TriggerEventObject,
                    regeneration_allowed: true,
                }]
            ),
            _ => unreachable!("every fixture specifies an attached damage event"),
        }
        let evidence = crate::draft_evidence(&[card]).unwrap();
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
        let mut pack = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
        let rendered = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&pack.catalog).unwrap(), text);
        // Labels cannot hide different operands, regeneration rules, or event axes.
        let original = pack.catalog.clone();
        for mutation in 0..3 {
            pack.catalog = original.clone();
            let ability = pack
                .catalog
                .abilities
                .iter_mut()
                .find(|a| a.trigger.is_some())
                .unwrap();
            let id = ability.programs.resolution.unwrap();
            if mutation == 0 {
                ability.trigger.as_mut().unwrap().exclude_source = true;
            } else {
                let program = pack
                    .catalog
                    .programs
                    .get_mut(usize::try_from(id.index()).unwrap())
                    .unwrap();
                if mutation == 1 {
                    for op in &mut program.operations {
                        match op {
                            vizier_rules::Operation::ConstBool { value, .. } => *value = false,
                            vizier_rules::Operation::ConstInt { value, .. } => *value = 3,
                            _ => {}
                        }
                    }
                } else {
                    program
                        .operations
                        .insert(0, vizier_rules::Operation::Return);
                }
            }
            assert!(
                !crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
                    .render_card(pack.catalog.cards[0].id)
                    .is_complete()
            );
        }
    }
}
