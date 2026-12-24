use crate::{
    CoverageStatus, EffectRecipient, EffectSpec, PermanentType, ReminderPolicy, RulesTextRenderer,
    TargetSpecPredicate, build_catalog, compile_json_line, default_ruleset, ruleset_for_cards,
};
use vizier_rules::{ActionKind, Operation};

fn source(name: &str, type_line: &str, text: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000d001",
        "name": name,
        "layout": "normal",
        "mana_cost": "{1}{B}",
        "type_line": type_line,
        "oracle_text": text,
    })
    .to_string()
}

pub(super) fn creature_destruction_lowers_and_renders_without_card_identity() {
    let base = default_ruleset().expect("ruleset");
    for name in ["Generic Creature Removal", "Another Creature Removal"] {
        for type_line in ["Instant", "Sorcery"] {
            for (text, regeneration_allowed) in [
                ("Destroy target creature.", true),
                ("Destroy target creature. It can't be regenerated.", false),
            ] {
                let compiled = compile_json_line(&source(name, type_line, text), &base)
                    .expect("creature destruction compiles");
                assert_eq!(compiled.coverage.status, CoverageStatus::Parsed);
                let ability = &compiled.abilities[0];
                assert_eq!(compiled.abilities.len(), 1);
                assert_eq!(ability.spec.targets.len(), 1);
                let target = &ability.spec.targets[0];
                assert_eq!(
                    target.predicate,
                    TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature])
                );
                assert_eq!((target.minimum, target.maximum), (1, 1));
                if !crate::catalog_builder::display::is_node_lowered(ability) {
                    assert_eq!(
                        ability.spec.effects,
                        [EffectSpec::DestroyObject {
                            recipient: EffectRecipient::Target,
                            regeneration_allowed,
                        }]
                    );
                }
                assert!(matches!(
                    ability.program.operations.as_slice(),
                    [
                        Operation::ValidateTarget { .. },
                        Operation::ConstBool { value, .. },
                        Operation::ApplyAction {
                            kind: ActionKind::DestroyObject,
                            ..
                        },
                        Operation::Return,
                    ] if *value == regeneration_allowed
                ));
                let linked = ruleset_for_cards(&base, std::slice::from_ref(&compiled))
                    .expect("linked ruleset");
                let catalog = build_catalog(vec![compiled], &linked).expect("catalog");
                let report = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                    .render_card(catalog.cards[0].id);
                assert!(report.is_complete(), "{:?}", report.errors);
                assert_eq!(report.plain_text(&catalog).expect("rules text"), text);
            }
        }
    }
}
