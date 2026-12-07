//! CR 702.129: a sorcery-timed graveyard activation with copiable exceptions.
use crate::{AbilityAst, AbilityZone, ActivationSourceDisposition, ActivationTiming};

pub(crate) fn eternalize(cost: crate::ManaCostExpr) -> (AbilityAst, &'static str, &'static str) {
    let mut activation = crate::ability_spec::ordinary_activation(cost, false);
    activation.active_zones = Some(vec![AbilityZone::Graveyard]);
    activation.source_disposition = ActivationSourceDisposition::Exile;
    activation.timing = ActivationTiming::Sorcery;
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: Vec::new(),
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![crate::EffectSpec::Primitive(crate::EffectPrimitive::Copy {
                subject: crate::EffectRecipient::Source,
                copy: crate::compiler_copy_token::CopyTokenSpec {
                    exception:
                        crate::compiler_copy_token::CopyTokenException::TokenCharacteristics {
                            power: 4,
                            toughness: 4,
                        },
                    token: crate::TokenSpec {
                        mana_cost: None,
                        name: "Copy Token".to_owned(),
                        transform_into: None,
                        entry_mode: crate::TokenEntryMode::Standard,
                        copy_target: true,
                        colors: vec![crate::ManaColor::Black],
                        supertypes: Vec::new(),
                        permanent_types: vec![crate::PermanentType::Creature],
                        subtypes: vec!["Zombie".to_owned()],
                        power: 4,
                        toughness: 4,
                        keywords: Vec::new(),
                        abilities: Vec::new(),
                        abilities_as_sentence: false,
                        self_reference_is_creature: false,
                    },
                },
            })],
            duration: None,
        },
        "keyword.eternalize_mana",
        "card_flow.eternalize",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn printed_keyword_catalog_codec_and_rendering() {
        let base = crate::default_ruleset().unwrap();
        for (cost, types) in [
            ("{4}{U}{U}", "Human Warrior"),
            ("{0}", "Zombie"),
            ("{W/U}", "Cat"),
        ] {
            let text = format!(
                "Eternalize {cost} ({cost}, Exile this card from your graveyard: Create a token that's a copy of it, except it's a 4/4 black Zombie{} with no mana cost. Eternalize only as a sorcery.)",
                if types == "Zombie" {
                    String::new()
                } else {
                    format!(" {types}")
                }
            );
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000007129",
                "name": "Generic Eternal Subject", "layout": "normal", "mana_cost": "{U}",
                "type_line": format!("Creature — {types}"), "power": "1", "toughness": "2",
                "oracle_text": text, "keywords": ["Eternalize"],
            })
            .to_string();
            let card = crate::compile_json_line(&source, &base).unwrap();
            let spec = &card.abilities[0].spec;
            assert_eq!(spec.active_zones, [AbilityZone::Graveyard]);
            let activation = spec.activation.as_ref().expect("eternalize activation");
            assert_eq!(activation.timing, ActivationTiming::Sorcery);
            assert_eq!(
                activation.source_disposition,
                ActivationSourceDisposition::Exile
            );
            assert!(
                card.coverage.diagnostics.is_empty(),
                "{:?}",
                card.coverage.diagnostics
            );
            let evidence = crate::draft_evidence(std::slice::from_ref(&card)).unwrap();
            let artifact = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
            let loaded = crate::load_cardpack(&artifact).unwrap();
            assert_eq!(crate::encode_cardpack(&loaded).unwrap(), artifact);
            for (policy, expected) in [
                (crate::ReminderPolicy::None, format!("Eternalize {cost}")),
                (crate::ReminderPolicy::Standard, text),
            ] {
                let report = crate::RulesTextRenderer::new(&loaded.catalog, policy)
                    .render_card(loaded.catalog.cards[0].id);
                assert!(report.is_complete(), "{:?}", report.errors);
                assert_eq!(report.plain_text(&loaded.catalog).unwrap(), expected);
            }
        }
    }
}
