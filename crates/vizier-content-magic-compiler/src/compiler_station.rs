//! Station and its striations share tap costs, counter proposals and static gates.
#[cfg(test)]
use crate::AbilityAst;

pub(super) fn symbol(clause: &str) -> Option<(u32, &str)> {
    let (number, text) = clause.split_once("+ |")?;
    Some((number.parse().ok()?, text.trim()))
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
        // Oracle Grammar refuses it: the printed box cannot name the one
        // stage that animates.
        let separate = source.replace(
            r"\nWhenever this Spacecraft attacks",
            r"\n9+ | Whenever this Spacecraft attacks",
        );
        assert_ne!(separate, source);
        let refused = crate::compile_json_line(&separate, &ruleset).expect_err("separate stages");
        assert!(
            refused
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.detail.contains("Station box")),
            "{refused:?}"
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
