//! Life-gain observation and an ordinary fixed counter change on the source.

#[cfg(test)]
pub(super) mod tests {
    use crate::TriggerEventKind;

    pub(crate) fn life_gain_counter_compiles_and_renders() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        for (name, reference, counter) in [
            ("Generic Observer", "this creature", "+1/+1"),
            ("Generic Observer", "Generic Observer", "+2/+2"),
            ("Generic Observer, Ascendant", "Generic Observer", "+1/+1"),
            (
                "Generic Observer, Ascendant",
                "Generic Observer, Ascendant",
                "+2/+2",
            ),
        ] {
            let text = format!("Whenever you gain life, put a {counter} counter on {reference}.");
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000001a22",
                "name": name, "layout": "normal", "mana_cost": "{W}",
                "type_line": "Creature — Cat", "oracle_text": text, "power": "2", "toughness": "3"
            })
            .to_string();
            let card = crate::compile_json_line(&source, &ruleset).expect("compiled trigger");
            assert_eq!(
                card.abilities[0].spec.trigger.as_ref().unwrap().event,
                TriggerEventKind::LifeGain
            );
            assert!(
                card.abilities[0]
                    .program
                    .operations
                    .iter()
                    .any(|op| matches!(
                        op,
                        vizier_rules::Operation::ProposeEvent {
                            kind: vizier_rules::ProposalKind::CounterChange,
                            ..
                        }
                    ))
            );
            let linked =
                crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("linked");
            let catalog = crate::build_catalog(vec![card], &linked).expect("catalog");
            let rendered = vizier_content_magic::RulesTextRenderer::new(
                &catalog,
                vizier_content_magic::ReminderPolicy::None,
            )
            .render_card(catalog.cards[0].id)
            .plain_text(&catalog)
            .expect("rendered");
            assert_eq!(rendered, text);
        }
    }
}
