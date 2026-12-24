use crate::{
    CoverageStatus, ReminderPolicy, RulesTextRenderer, TargetSpecPredicate, compile_json_line,
    default_ruleset,
};
use vizier_rules::{ActionKind, ObjectPredicate, Operation};

fn source(name: &str, type_line: &str, text: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000da77",
        "name": name, "layout": "normal", "mana_cost": "{1}{B}",
        "type_line": type_line, "oracle_text": text,
    })
    .to_string()
}

pub(super) fn tapped_destruction_compiles_lowers_renders_and_roundtrips() {
    let base = default_ruleset().expect("ruleset");
    for name in ["Generic Tapped Removal", "Another Tapped Removal"] {
        for type_line in ["Instant", "Sorcery", "Artifact"] {
            for regeneration_allowed in [true, false] {
                let text = format!(
                    "{}Destroy target tapped creature.{}",
                    if type_line == "Artifact" {
                        "{2}, {T}: "
                    } else {
                        ""
                    },
                    if regeneration_allowed {
                        ""
                    } else {
                        " It can't be regenerated."
                    },
                );
                let json = source(name, type_line, &text);
                let card = compile_json_line(&json, &base).expect("tapped destruction");
                assert_eq!(card.coverage.status, CoverageStatus::Parsed);
                assert_eq!(card.abilities.len(), 1);
                let ability = &card.abilities[0];
                assert_eq!(ability.spec.targets.len(), 1);
                let target = &ability.spec.targets[0];
                assert_eq!((target.minimum, target.maximum), (1, 1));
                // Spells and activations lower through their nodes: the
                // target reads the object predicate and the program is the
                // behavior.
                assert_eq!(
                    target.predicate,
                    TargetSpecPredicate::ObjectMatching {
                        domain: vizier_content_magic::TargetObjectDomain::Permanent,
                        predicate: ObjectPredicate::All(vec![
                            ObjectPredicate::CardTypes(
                                crate::PermanentType::Creature.runtime_bit()
                            ),
                            ObjectPredicate::Tapped,
                        ]),
                        inputs: Vec::new(),
                    }
                );
                assert!(ability.spec.effects.is_empty());
                assert!(matches!(ability.program.operations.as_slice(), [
                    Operation::ValidateTarget { .. },
                    Operation::ConstBool { value, .. },
                    Operation::ApplyAction { kind: ActionKind::DestroyObject, .. },
                    Operation::Return,
                ] if *value == regeneration_allowed));
                let evidence = crate::draft_evidence(&[card]).expect("evidence");
                let bytes = crate::compile_cardpack_artifact(&json, &evidence).expect("artifact");
                let pack = crate::load_cardpack(&bytes).expect("decode");
                assert_eq!(crate::encode_cardpack(&pack).expect("encode"), bytes);
                let report = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
                    .render_card(pack.catalog.cards[0].id);
                assert!(report.is_complete(), "{:?}", report.errors);
                let rendered = report.plain_text(&pack.catalog).expect("text");
                assert_eq!(rendered, text);
            }
        }
    }
}
