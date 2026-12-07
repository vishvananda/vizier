//! Entry token quantities conditional on the source spell's emerge payment.
use crate::{AbilityAst, EffectSpec, ResolutionNumberExpression};

pub(super) fn source_entry(
    otherwise: i64,
    token: crate::TokenSpec,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::compiler_triggers::source_entry_trigger_ast(
            None,
            None,
            vec![EffectSpec::CreateToken {
                count: ResolutionNumberExpression::EmergeSacrificeToughness {
                    object_index: 0,
                    otherwise,
                },
                token,
            }],
        ),
        "trigger.emerge_tokens",
        "object.create_token",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn conditional_tokens_keep_their_quantity() {
        let text = "When this creature enters, create a 2/2 white Alien creature token. If this creature's emerge cost was paid, instead create X of those tokens, where X is the sacrificed creature's toughness.";
        let rules = crate::default_ruleset().unwrap();
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000007120", "name": "Generic Emerge Brood",
            "layout": "normal", "mana_cost": "{7}", "type_line": "Creature — Alien",
            "oracle_text": format!("Emerge {{5}}{{W}}\n{text}"), "power": "2", "toughness": "2", "keywords": ["Emerge"]
        }).to_string();
        let compiled = crate::compile_json_line(&source, &rules).unwrap();
        let evidence = crate::draft_evidence(&[compiled]).unwrap();
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
        let pack = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
        let trigger = pack
            .catalog
            .abilities
            .iter()
            .find_map(|ability| ability.trigger.as_ref())
            .unwrap();
        assert_eq!(
            trigger.captures,
            [crate::TriggerCapture::ZoneChangePredecessor]
        );
        let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&pack.catalog).unwrap(),
            format!("Emerge {{5}}{{W}}\n{text}")
        );
    }
}
