//! Optional step-triggered counter placement uses the ordinary counter primitive.
use crate::{CounterChangeAmount, EffectPrimitive, EffectSpec};

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn optional_upkeep_counter_compiles_and_roundtrips() {
        for (kind, subject) in [
            ("Enchantment", "this enchantment"),
            ("Artifact", "this artifact"),
            ("Land", "this land"),
        ] {
            for (quantity, amount) in [("a", 1), ("two", 2)] {
                let text = format!(
                    "At the beginning of your upkeep, you may put {quantity} verse counter{} on {subject}.",
                    if amount == 1 { "" } else { "s" }
                );
                let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000001391", "name":"Generic Verse Source", "layout":"normal", "type_line":kind, "oracle_text":text}).to_string();
                let card =
                    crate::compile_json_line(&source, &crate::default_ruleset().unwrap()).unwrap();
                assert!(
                    matches!(&card.abilities[0].spec.effects[..], [EffectSpec::Primitive(EffectPrimitive::ChangeObjectCounters { optional: true, amount: CounterChangeAmount::Fixed(n), .. })] if *n == amount)
                );
                let evidence = crate::draft_evidence(&[card]).unwrap();
                let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
                let loaded = crate::load_cardpack(&bytes).unwrap();
                assert!(
                    loaded.catalog.abilities[0]
                        .traits
                        .contains(&crate::AbilityTrait::OptionalResolution)
                );
                let report =
                    crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
                        .render_card(loaded.catalog.cards[0].id);
                assert!(report.is_complete(), "{:?}", report.errors);
                assert_eq!(report.plain_text(&loaded.catalog).unwrap(), text);
            }
        }
    }
}
