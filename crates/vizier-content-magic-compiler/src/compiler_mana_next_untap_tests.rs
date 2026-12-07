use super::*;
use crate::{
    CoverageStatus, ReminderPolicy, RulesTextRenderer, build_catalog, compile_oracle_fixture,
    default_ruleset, ruleset_for_cards,
};

fn source(text: &str, kind: &str) -> String {
    serde_json::json!({ "oracle_id": "00000000-0000-4000-8000-000000000701", "name": "Generic Resting Mana Source", "layout": "normal", "type_line": kind, "oracle_text": text, "power": "1", "toughness": "1" }).to_string()
}

pub(crate) fn choices_lower_through_existing_owners_and_round_trip() {
    let ruleset = default_ruleset().unwrap();
    for (first, second) in [("W", "U"), ("U", "B"), ("B", "R"), ("R", "G"), ("G", "W")] {
        for (kind, noun) in [
            ("Land", "land"),
            ("Artifact", "artifact"),
            ("Creature", "creature"),
        ] {
            let text = format!(
                "{{T}}: Add {{C}}.\n{{T}}: Add {{{first}}} or {{{second}}}. This {noun} doesn't untap during your next untap step."
            );
            let compiled = compile_oracle_fixture(&source(&text, kind), &ruleset).unwrap();
            assert_eq!(compiled.coverage.status, CoverageStatus::Parsed);
            let ability = &compiled.abilities[1];
            assert!(ability.spec.activation.as_ref().unwrap().mana_ability);
            assert!(matches!(
                ability.spec.effects.as_slice(),
                [
                    EffectSpec::Primitive(EffectPrimitive::ProduceResources { .. }),
                    EffectSpec::ReplacementEffect(
                        ReplacementEffectSpec::UntapDuringControllersUntapStep {
                            recipient: EffectRecipient::Source
                        }
                    )
                ]
            ));
            assert!(ability.program.operations.iter().any(|op| matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::RestrictObjectUntap,
                    ..
                }
            )));
            assert!(
                !ability
                    .program
                    .operations
                    .iter()
                    .any(|op| matches!(op, Operation::NativeCall { .. }))
            );
            let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
            let catalog = build_catalog(vec![compiled.clone()], &linked).unwrap();
            let rendered = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_card(catalog.cards[0].id)
                .plain_text(&catalog)
                .unwrap();
            assert_eq!(rendered, text);
            let input = source(&text, kind);
            let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
            let bytes = crate::compile_oracle_fixture_artifact(&input, &evidence).unwrap();
            let loaded = crate::load_cardpack(&bytes).unwrap();
            assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        }
    }
}

pub(crate) fn ordinary_mana_leaves_untap_unrestricted() {
    let ruleset = default_ruleset().unwrap();
    let ordinary = compile_oracle_fixture(&source("{T}: Add {C}.", "Land"), &ruleset).unwrap();
    assert_eq!(ordinary.coverage.status, CoverageStatus::Parsed);
    assert!(
        !ordinary.abilities[0]
            .program
            .operations
            .iter()
            .any(|op| matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::RestrictObjectUntap,
                    ..
                }
            ))
    );
}
