use crate::ability_spec::activated_effects;
use crate::{AbilityAst, EffectDuration, EffectRecipient, EffectSpec, GrantedKeyword};

pub(crate) fn source_shroud_untap(
    activation: crate::ActivationSpec,
    explicit_source: bool,
) -> (AbilityAst, &'static str, &'static str) {
    (
        activated_effects(
            activation,
            Vec::new(),
            vec![
                EffectSpec::GrantKeyword {
                    keyword: GrantedKeyword::Shroud,
                    recipient: EffectRecipient::Source,
                },
                EffectSpec::ReplacementEffect(
                    crate::ReplacementEffectSpec::UntapDuringControllersUntapStep {
                        recipient: EffectRecipient::Source,
                    },
                ),
                EffectSpec::SetTapped {
                    tapped: true,
                    recipient: EffectRecipient::Source,
                },
            ],
            Some(EffectDuration::UntilEndOfTurn),
        ),
        "activated.source_shroud_untap_and_tap",
        if explicit_source {
            "continuous.source_shroud_and_untap_restriction_explicit_source"
        } else {
            "continuous.source_shroud_and_untap_restriction"
        },
    )
}

#[cfg(test)]
mod tests {

    #[test]
    fn source_shroud_untap_compiles_as_a_complete_artifact() {
        let oracle_prefix = "{U}: This creature gains shroud until end of turn and doesn't untap during your next untap step.";
        let source_line = |oracle_id: &str, name: &str, ending: &str| {
            serde_json::json!({
                "id": null,
                "oracle_id": oracle_id,
                "name": name,
                "original_set_codes": ["FEM"],
                "layout": "normal",
                "mana_cost": "{4}{U}",
                "type_line": "Creature — Homarid Warrior",
                "oracle_text": format!("{oracle_prefix} {ending}"),
                "power": "3",
                "toughness": "3",
                "loyalty": null,
                "defense": null,
                "keywords": [],
                "produced_mana": null,
                "colors": ["U"],
                "color_identity": ["U"],
                "color_indicator": null,
                "games": ["paper"],
                "set": "FEM",
                "collector_number": "22a",
                "scryfall_uri": null,
                "all_parts": [],
                "card_faces": []
            })
            .to_string()
        };
        let source = [
            source_line(
                "6facb0f6-fa49-4ce6-9f95-15bb3ce4bcf2",
                "Pronoun Shroud",
                "Tap it.",
            ),
            source_line(
                "d1aba343-d85a-4829-bdfe-db31fcb3c320",
                "Explicit Shroud",
                "Tap this creature.",
            ),
        ]
        .join("\n");
        let ruleset = crate::default_ruleset().expect("ruleset");
        let cards = source
            .lines()
            .map(|line| crate::compile_oracle_fixture(line, &ruleset).expect("compiled card"))
            .collect::<Vec<_>>();
        assert_eq!(cards[0].abilities[0].ast, cards[1].abilities[0].ast);
        assert_eq!(cards[0].abilities[0].program, cards[1].abilities[0].program);
        let evidence = crate::draft_evidence(&cards).expect("evidence");
        let artifact = crate::compile_oracle_fixture_artifact(&source, &evidence)
            .expect("valid shroud artifact");
        let pack = crate::load_cardpack(&artifact).expect("load shroud artifact");
        let renderer = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None);
        let rules_texts = pack
            .catalog
            .cards
            .iter()
            .map(|card| {
                renderer
                    .render_card(card.id)
                    .plain_text(&pack.catalog)
                    .expect("render shroud ability")
            })
            .collect::<Vec<_>>();

        assert_eq!(
            rules_texts,
            [
                format!("{oracle_prefix} Tap it."),
                format!("{oracle_prefix} Tap this creature."),
            ]
        );
    }
}
