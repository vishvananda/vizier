use super::*;
use crate::{EffectRecipient, EffectSpec, NumberExpr, TriggerEventKind};

pub(crate) fn assert_spell_cast_pump_contract() {
    cast_pump_compiles_lowers_renders_and_roundtrips();
}

fn cast_pump_compiles_lowers_renders_and_roundtrips() {
    let base = crate::default_ruleset().unwrap();
    for (power, toughness) in [(3, 0), (2, 0), (1, 2), (7, 4)] {
        for prefix in ["", "Flying\n"] {
            let text = format!(
                "{prefix}Whenever you cast an instant or sorcery spell, this creature gets +{power}/+{toughness} until end of turn."
            );
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-00000000a835",
                "name": "Generic Spell Cast Pump Subject", "layout": "normal",
                "type_line": "Creature — Wizard", "power": "1", "toughness": "3",
                "oracle_text": text,
                "keywords": if prefix.is_empty() { vec![] } else { vec!["Flying"] }
            })
            .to_string();
            let card = crate::compile_oracle_fixture(&source, &base)
                .unwrap_or_else(|e| panic!("{text}: {e:?}"));
            let ast = &card.abilities.last().unwrap().ast;
            let AbilityAst::TriggeredEffects {
                trigger,
                targets,
                effects,
                duration,
                ..
            } = ast
            else {
                panic!("expected typed trigger: {ast:?}");
            };
            assert_eq!(trigger.event, TriggerEventKind::SpellCast);
            assert!(trigger.additional_events.is_empty());
            assert_eq!(
                trigger.controller_scope,
                TriggerControllerScope::SourceController
            );
            assert_eq!(
                trigger.object_filter,
                Some(TargetSpecPredicate::SpellCardTypes(vec![
                    "Instant".to_owned(),
                    "Sorcery".to_owned()
                ]))
            );
            assert!(targets.is_empty());
            assert_eq!(*duration, Some(EffectDuration::UntilEndOfTurn));
            assert_eq!(
                *effects,
                vec![EffectSpec::Pump {
                    power: NumberExpr::Constant(power),
                    toughness: NumberExpr::Constant(toughness),
                    recipient: EffectRecipient::Source,
                }]
            );
            let evidence = crate::draft_evidence(std::slice::from_ref(&card)).unwrap();
            let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
            let loaded = crate::load_cardpack(&bytes).unwrap();
            assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
            let trigger = loaded
                .catalog
                .abilities
                .last()
                .unwrap()
                .trigger
                .as_ref()
                .unwrap();
            assert!(trigger.observes(TriggerEventKind::SpellCast));
            assert!(!trigger.observes(TriggerEventKind::SpellCopied));
            let report =
                crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
                    .render_card(loaded.catalog.cards[0].id);
            assert!(report.is_complete(), "{text}: {:?}", report.errors);
            assert_eq!(report.plain_text(&loaded.catalog).unwrap(), text);
        }
    }
}
