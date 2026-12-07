//! Station and its striations share tap costs, counter proposals and static gates.
use crate::{AbilityAst, EffectCondition, EffectSpec, StaticPermanentSelector};

pub(super) fn symbol(clause: &str) -> Option<(u32, &str)> {
    let (number, text) = clause.split_once("+ |")?;
    Some((number.parse().ok()?, text.trim()))
}

pub(super) fn activation() -> AbilityAst {
    let mut activation = crate::ability_spec::ordinary_activation(
        crate::ManaCostExpr {
            symbols: Vec::new(),
        },
        false,
    );
    activation.timing = crate::ActivationTiming::Sorcery;
    let predicate = crate::TargetSpecPredicate::PermanentCharacteristics {
        required_types: vec![crate::PermanentType::Creature],
        required_supertypes: Vec::new(),
        required_subtypes: Vec::new(),
        required_keywords: Vec::new(),
        required_colors: Vec::new(),
        excluded_types: Vec::new(),
        excluded_colors: Vec::new(),
        excluded_supertypes: Vec::new(),
        excluded_subtypes: Vec::new(),
        excluded_keywords: Vec::new(),
        controller: crate::TargetSpecControllerRelation::SourceController,
        owner: crate::TargetSpecOwnerRelation::Any,
        nontoken: false,
        attacking: None,
        exclude_source: true,
        comparisons: Vec::new(),
    };
    AbilityAst::ActivatedEffects {
        activation,
        additional_costs: vec![crate::AdditionalCostSpec::Exhaust(predicate)],
        targets: Vec::new(),
        mode_choice: None,
        effects: vec![EffectSpec::Primitive(
            crate::EffectPrimitive::ChangeObjectCounters {
                optional: false,
                counter: Some(crate::CounterKind::Charge),
                amount: crate::CounterChangeAmount::AdditionalCostObjectPower,
                recipient: crate::EffectRecipient::Source,
            },
        )],
        duration: None,
    }
}

pub(super) fn animation(count: u32, power: i64, toughness: i64) -> AbilityAst {
    gated(
        count,
        EffectSpec::StaticAnimateBasicLand {
            power,
            toughness,
            color: None,
            selector: selector(),
        },
    )
}

pub(super) fn keyword_stage(count: u32, keywords: Vec<crate::GrantedKeyword>) -> AbilityAst {
    gated(
        count,
        EffectSpec::StaticSelectedPermanentEffects {
            selector: selector(),
            effects: keywords
                .into_iter()
                .map(crate::StaticPermanentEffect::GrantKeyword)
                .collect(),
        },
    )
}

pub(super) fn granted_stage(count: u32, granted_ability_ordinal: u32) -> AbilityAst {
    gated(
        count,
        EffectSpec::StaticGrantAbility {
            selector: selector(),
            granted_ability_ordinal,
        },
    )
}

fn selector() -> StaticPermanentSelector {
    StaticPermanentSelector {
        permanent_types: Vec::new(),
        excluded_permanent_types: Vec::new(),
        subtypes: Vec::new(),
        supertype: None,
        color: None,
        color_negated: false,
        controller: crate::StaticControllerScope::Any,
        tapped: None,
        source_tapped: None,
        with_counter: None,
        attacking: false,
        blocking: false,
        object_relation: crate::StaticObjectRelation::Source,
    }
}

fn gated(count: u32, effect: EffectSpec) -> AbilityAst {
    crate::ability_spec::static_effect_ast(EffectSpec::Conditional {
        condition: EffectCondition::SourceCounterCountAtLeast {
            counter: crate::CounterKind::Charge,
            count,
        },
        effect: Box::new(effect),
        otherwise: None,
    })
}

pub(super) fn apply(card: &mut crate::source::NormalizedCard) {
    for face in &mut card.faces {
        if face
            .oracle_text
            .lines()
            .any(|line| line == "Station" || line.starts_with("Station ("))
        {
            face.power = None;
            face.toughness = None;
            for line in face
                .oracle_text
                .lines()
                .filter_map(symbol)
                .map(|(_, text)| text)
            {
                for keyword in line.split(',').map(str::trim) {
                    card.keywords
                        .retain(|entry| !entry.eq_ignore_ascii_case(keyword));
                }
            }
        }
    }
    card.keywords.retain(|keyword| keyword != "Station");
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn station_compiles_typed_cost_and_conditional_characteristics() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        for text in [
            "Station\n3+ | Flying, haste",
            "Station (Tap another creature you control: Put charge counters equal to its power on this Spacecraft. Station only as a sorcery. It's an artifact creature at 3+.)\n3+ | Flying, haste",
        ] {
            let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000000184", "name":"Generic Station", "layout":"normal", "type_line":"Artifact — Spacecraft", "mana_cost":"{2}", "oracle_text":text, "power":"4", "toughness":"5", "keywords":["Station"]});
            let compiled =
                crate::compile_json_line(&source.to_string(), &ruleset).expect("station compiles");
            assert!(compiled.card.faces[0].power.is_none());
            assert!(compiled.card.keywords.is_empty());
            assert_eq!(compiled.abilities.len(), 3);
            assert!(
                matches!(&compiled.abilities[0].ast, AbilityAst::ActivatedEffects { activation, additional_costs, .. }
                if activation.timing == crate::ActivationTiming::Sorcery && matches!(additional_costs.as_slice(), [crate::AdditionalCostSpec::Exhaust(crate::TargetSpecPredicate::PermanentCharacteristics { exclude_source: true, .. })]))
            );
            let ordinals = compiled
                .abilities
                .iter()
                .map(|ability| ability.ordinal)
                .collect::<std::collections::BTreeSet<_>>();
            if text.contains("All artifacts") {
                assert_eq!(
                    ordinals.len(),
                    compiled.abilities.len() - 1,
                    "only the animation and its printed striation share an ordinal"
                );
            }
            let evidence =
                crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
            let bytes =
                crate::compile_cardpack_artifact(&source.to_string(), &evidence).expect("artifact");
            let decoded = crate::load_cardpack(&bytes).expect("decode");
            assert_eq!(crate::encode_cardpack(&decoded).expect("reencode"), bytes);
            let linked =
                crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("link");
            let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
            let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.errors.is_empty(), "{:?}", report.errors);
            let rendered = report.plain_text(&catalog).expect("rendered text");
            assert_eq!(
                crate::normalize_oracle_for_comparison(&rendered, &["Station".to_owned()]).unwrap(),
                crate::normalize_oracle_for_comparison(text, &["Station".to_owned()]).unwrap()
            );
            assert!(rendered.contains("Flying") && rendered.contains("haste"));
        }
        let bad = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000000185", "name":"Generic Near Miss", "layout":"normal", "type_line":"Artifact", "oracle_text":"Stationary", "keywords":["Station"]});
        assert!(crate::compile_json_line(&bad.to_string(), &ruleset).is_err());
    }
    #[test]
    fn printed_planet_station_preserves_counted_mana_payment() {
        let source = r#"{"oracle_id":"df08ac72-010f-42f8-beb3-6d645c638e1e","name":"Uthros, Titanic Godcore","layout":"normal","mana_cost":"","type_line":"Land — Planet","oracle_text":"This land enters tapped.\n{T}: Add {U}.\nStation (Tap another creature you control: Put charge counters equal to its power on this Planet. Station only as a sorcery.)\n12+ | {U}, {T}: Add {U} for each artifact you control.","colors":[],"color_identity":["U"],"keywords":["Station"]}"#;
        let ruleset = crate::default_ruleset().expect("ruleset");
        let non_planet = source.replace("Land — Planet", "Land — Forest");
        assert!(crate::compile_json_line(&non_planet, &ruleset).is_err());
        let compiled = crate::compile_json_line(source, &ruleset).expect("printed Planet");
        assert!(compiled.abilities.iter().any(|ability| matches!(
            &ability.ast,
            AbilityAst::ActivatedEffects { activation, .. }
                if activation.mana_ability
                    && activation.taps_source
                    && activation.mana_cost.as_ref().is_some_and(|cost| cost.symbols == [crate::ManaSymbol::Kind(crate::ManaKind::Blue)])
        )), "threshold ability must retain its blue cost");
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
        let bytes = crate::compile_cardpack_artifact(source, &evidence).expect("artifact");
        let pack = crate::load_cardpack(&bytes).expect("decode");
        assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
        let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        let rendered = report.plain_text(&pack.catalog).unwrap();
        assert_eq!(
            rendered,
            "This land enters tapped.\n{T}: Add {U}.\nStation\n12+ | {U}, {T}: Add {U} for each artifact you control."
        );
    }
    #[test]
    fn specimen_freighter_printed_defender_mill_has_captured_player_and_roundtrips() {
        let source = r#"{"oracle_id":"fb84b94c-dc8c-4182-9b96-abd092b20981","name":"Specimen Freighter","layout":"normal","mana_cost":"{5}{U}","type_line":"Artifact — Spacecraft","oracle_text":"When this Spacecraft enters, return up to two target non-Spacecraft creatures to their owners' hands.\nStation (Tap another creature you control: Put charge counters equal to its power on this Spacecraft. Station only as a sorcery. It's an artifact creature at 9+.)\n9+ | Flying\nWhenever this Spacecraft attacks, defending player mills four cards.","power":"4","toughness":"7","keywords":["Station","Mill"],"colors":["U"],"color_identity":["U"]}"#;
        let ruleset = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_json_line(source, &ruleset).expect("printed full card");
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
        let bytes = crate::compile_cardpack_artifact(source, &evidence).expect("artifact");
        let mut pack = crate::load_cardpack(&bytes).expect("decode");
        assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
        assert!(
            pack.catalog
                .abilities
                .iter()
                .any(
                    |ability| ability.trigger.as_ref().is_some_and(|trigger| trigger.event
                        == crate::TriggerEventKind::AttackersDeclared
                        && trigger.subject == crate::TriggerSubject::Source
                        && trigger.captures == [crate::TriggerCapture::DefendingPlayer])
                )
        );
        let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&pack.catalog).unwrap(),
            "When this Spacecraft enters, return up to two target non-Spacecraft creatures to their owners' hands.\nStation\n9+ | Flying\nWhenever this Spacecraft attacks, defending player mills four cards."
        );
        let standard =
            crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::Standard)
                .render_card(pack.catalog.cards[0].id);
        assert!(standard.errors.is_empty(), "{:?}", standard.errors);
        let printed: serde_json::Value = serde_json::from_str(source).unwrap();
        assert_eq!(
            standard.plain_text(&pack.catalog).unwrap(),
            printed["oracle_text"].as_str().unwrap()
        );
        // An independently printed equal-threshold stage is not a continuation.
        let separate = source.replace(
            r"\nWhenever this Spacecraft attacks",
            r"\n9+ | Whenever this Spacecraft attacks",
        );
        assert_ne!(separate, source);
        let separate_card = crate::compile_json_line(&separate, &ruleset).expect("separate stages");
        let linked =
            crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&separate_card)).unwrap();
        let catalog = crate::build_catalog(vec![separate_card], &linked).unwrap();
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert!(
            report
                .plain_text(&catalog)
                .unwrap()
                .contains("9+ | Flying\n9+ | Whenever")
        );
        // A controller-mill program without the defender capture must not render as this rule.
        let trigger = pack
            .catalog
            .abilities
            .iter_mut()
            .filter_map(|ability| ability.trigger.as_mut())
            .find(|trigger| trigger.captures == [crate::TriggerCapture::DefendingPlayer])
            .expect("defending-player trigger");
        trigger.captures.clear();
        let mutated = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(
            !mutated.errors.is_empty(),
            "missing defender capture must be rejected"
        );
    }
}
