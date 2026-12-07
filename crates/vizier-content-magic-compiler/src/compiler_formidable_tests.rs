use crate::{ActivationConditionValue, CoverageStatus, ReminderPolicy, RulesTextRenderer};

pub(crate) fn activations_roundtrip_and_render_without_changing_their_effects() {
    for (effect, bound) in [
        ("{T}: Add {C}{C}{C}.", 8),
        ("{1}{G}: Regenerate this creature.", 8),
        ("{4}{G}: This creature gets +4/+4 until end of turn.", 8),
        (
            "{3}{R}{R}: Creatures you control gain menace until end of turn.",
            8,
        ),
        ("{T}: Add {G}.", 13),
    ] {
        for prefix in ["Formidable — ", ""] {
            let text = format!(
                "{prefix}{effect} Activate only if creatures you control have total power {bound} or greater."
            );
            let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000007801", "name":"Generic Threshold", "layout":"normal", "type_line":"Creature", "oracle_text":text, "power":"2", "toughness":"4", "keywords": if prefix.is_empty() { vec![] } else { vec!["Formidable"] }}).to_string();
            let compiled =
                crate::compile_json_line(&source, &crate::default_ruleset().unwrap()).unwrap();
            assert_ne!(
                compiled.coverage.status,
                CoverageStatus::Unsupported,
                "{text}: {:?}",
                compiled.coverage
            );
            let evidence = crate::draft_evidence(&[compiled]).unwrap();
            let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
            let pack = crate::load_cardpack(&bytes).unwrap();
            let condition = pack
                .catalog
                .abilities
                .iter()
                .find_map(|a| a.activation.as_ref())
                .unwrap()
                .conditions[0];
            assert_eq!(
                condition.value,
                ActivationConditionValue::ActivatorCreatureTotalPower
            );
            assert_eq!(condition.operand, bound);
            let reencoded = crate::encode_cardpack(&pack).unwrap();
            assert_eq!(
                crate::load_cardpack(&reencoded).unwrap().catalog,
                pack.catalog
            );
            let report = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
                .render_card(pack.catalog.cards[0].id);
            assert!(report.is_complete(), "{text}: {:?}", report.errors);
            assert_eq!(report.plain_text(&pack.catalog).unwrap(), text);
        }
    }
}
