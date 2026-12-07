/// Channel is an ability word (CR 207.2c), with no independent rules meaning.
/// Its printed costs and effects use the ordinary activated-ability compiler.
/// In particular, discarding the source, not this label, makes it work in hand.
#[cfg(test)]
pub(crate) mod tests {
    use crate::{
        AbilityZone, ActivationSourceDisposition, ReminderPolicy, RulesTextRenderer, build_catalog,
        compile_json_line, default_ruleset, ruleset_for_cards,
    };

    pub(crate) fn channel_activations() {
        for body in [
            "{1}{W}, Discard this card: You gain 4 life.",
            "{R}, Discard this card: Target creature gains haste until end of turn.",
            "{U}, Discard this card: Target creature gains flying until end of turn.",
            "{4}{G}, Discard this card: Destroy target creature with flying.",
        ] {
            let oracle = format!("Channel — {body}");
            assert_eq!(render(&oracle, &["Channel"]), oracle);
        }
        let composed = "Cycling {2}\n{W}, {T}: You gain 2 life.\nChannel — {1}{W}, Discard this card: You gain 4 life.";
        assert_eq!(render(composed, &["Channel", "Cycling"]), composed);
        let unlabelled = "Discard this card: Draw a card.";
        assert_eq!(render(unlabelled, &[]), unlabelled);
    }

    fn render(oracle: &str, keywords: &[&str]) -> String {
        let base = default_ruleset().expect("ruleset");
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000c207",
            "name": "Generic Channel Subject", "layout": "normal",
            "type_line": "Creature — Spirit", "power": "2", "toughness": "2",
            "oracle_text": oracle, "keywords": keywords,
        })
        .to_string();
        let compiled = compile_json_line(&source, &base).expect("channel Oracle");
        let discards_source = oracle.contains("Discard this card:");
        let body = if discards_source {
            "Discard this card:"
        } else {
            ": "
        };
        let ability = compiled
            .abilities
            .iter()
            .find(|ability| ability.source.contains(body) && ability.spec.activation.is_some())
            .expect("printed activation");
        let activation = ability
            .spec
            .activation
            .as_ref()
            .expect("printed activation");
        let (disposition, zone) = if discards_source {
            (ActivationSourceDisposition::Discard, AbilityZone::Hand)
        } else {
            (ActivationSourceDisposition::None, AbilityZone::Battlefield)
        };
        assert_eq!(activation.source_disposition, disposition);
        assert_eq!(ability.spec.active_zones, [zone]);
        let ruleset =
            ruleset_for_cards(&base, std::slice::from_ref(&compiled)).expect("card ruleset");
        let catalog = build_catalog(vec![compiled], &ruleset).expect("catalog");
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        report.plain_text(&catalog).expect("typed rules text")
    }
}
