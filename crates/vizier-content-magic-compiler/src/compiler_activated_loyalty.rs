use crate::{AbilityAst, ActivationSpec};
#[cfg(test)]
use crate::{ActivationTiming, ActivationTracking};
#[cfg(test)]
use vizier_content_magic::LoyaltyCost;

/// Reuse a verified effect sequence with an activation's announcement and cost.
pub(crate) fn activate_spell(
    mut activation: ActivationSpec,
    ast: AbilityAst,
) -> Option<AbilityAst> {
    let derived = crate::AbilitySpec::from_ast(&ast);
    let AbilityAst::SpellEffects(spell) = ast else {
        return None;
    };
    if spell.casting_restriction.is_some()
        || spell.variable_definition.is_some()
        || spell.variable_maximum.is_some()
        || spell.target_count_cost_increase.is_some()
        || spell.resolution_sacrifice.is_some()
    {
        return None;
    }
    activation.resolution_payment = spell.resolution_payment;
    activation.resolution_object_choice = derived.resolution_object_choice.map(Box::new);
    Some(AbilityAst::ActivatedEffects {
        activation,
        additional_costs: spell.additional_costs,
        targets: spell.targets,
        mode_choice: spell.mode_choice,
        effects: spell.effects,
        duration: spell.duration,
    })
}

#[cfg(test)]
#[path = "compiler_activated_loyalty_self_reference_tests.rs"]
mod self_reference_tests;

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn loyalty_costs_compile_lower_decode_and_render_without_card_identity() {
        super::self_reference_tests::named_damage_subjects_survive_artifact_and_text_round_trips();
        object_set_pump_capitalization_survives_artifact_round_trip();
        let ruleset = crate::default_ruleset().expect("ruleset");
        for (prefix, cost) in [
            ("+2", LoyaltyCost::Fixed(2)),
            ("−2", LoyaltyCost::Fixed(-2)),
            ("0", LoyaltyCost::Fixed(0)),
            ("−X", LoyaltyCost::RemoveChosenX),
        ] {
            let oracle = format!("{prefix}: You gain 1 life.");
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-00000000f606",
                "name": "Generic Loyalty Subject", "layout": "normal",
                "mana_cost": "{0}", "type_line": "Planeswalker", "loyalty": "5",
                "oracle_text": oracle,
            })
            .to_string();
            let compiled =
                crate::compile_oracle_fixture(&source, &ruleset).expect("loyalty compilation");
            assert_eq!(
                compiled.abilities[0]
                    .spec
                    .activation
                    .as_ref()
                    .unwrap()
                    .loyalty_cost,
                Some(cost)
            );
            let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
                .expect("linked ruleset");
            let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
            assert!(
                catalog.abilities[0]
                    .traits
                    .contains(&crate::AbilityTrait::LoyaltyAbility)
            );
            crate::catalog_ability_shapes(&catalog).expect("source-blind decoding");
            let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert_eq!(rendered.plain_text(&catalog).expect("rules text"), oracle);
        }
    }

    fn object_set_pump_capitalization_survives_artifact_round_trip() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        for (type_line, oracle) in [
            (
                "Planeswalker",
                "−4: Creatures you control get +3/+3 and gain trample until end of turn.",
            ),
            (
                "Instant",
                "Creatures you control get +3/+3 and gain trample until end of turn.",
            ),
            (
                "Instant",
                "Attacking creatures you control get +1/+1 until end of turn.",
            ),
        ] {
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-00000000f608",
                "name": "Generic Team Pump", "layout": "normal",
                "mana_cost": "{0}", "type_line": type_line, "loyalty": "5",
                "oracle_text": oracle,
            })
            .to_string();
            let compiled = crate::compile_oracle_fixture(&source, &ruleset).expect("team pump");
            let evidence = crate::draft_evidence(&[compiled]).expect("evidence");
            let bytes =
                crate::compile_oracle_fixture_artifact(&source, &evidence).expect("artifact");
            let mut pack = crate::load_cardpack(&bytes).expect("loaded artifact");
            let render = |catalog: &crate::DefinitionCatalog| {
                let report = crate::RulesTextRenderer::new(catalog, crate::ReminderPolicy::None)
                    .render_card(catalog.cards[0].id);
                assert!(report.is_complete(), "{:?}", report.errors);
                report.plain_text(catalog).expect("source-blind rules text")
            };
            assert_eq!(render(&pack.catalog), oracle);
            // The same typed pump with an ordinary activation retains sentence capitalization.
            if type_line == "Planeswalker" {
                let activation = pack.catalog.abilities[0].activation.as_mut().unwrap();
                activation.loyalty_cost = None;
                activation.taps_source = true;
                activation.timing = ActivationTiming::Any;
                activation.tracking = ActivationTracking::None;
                assert_eq!(
                    render(&pack.catalog),
                    "{T}: Creatures you control get +3/+3 and gain trample until end of turn."
                );
            }
        }
    }
    #[cfg(feature = "oracle-grammar")]
    #[test]
    fn chosen_loyalty_binds_mass_damage_x() {
        let printing_clause = "−X: Chandra deals X damage to each creature.";
        let fixture = |oracle: &str| {
            serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-00000000f609",
                "name": "Chandra, Flamecaller",
                "layout": "normal",
                "mana_cost": "{4}{R}{R}",
                "type_line": "Legendary Planeswalker — Chandra",
                "loyalty": "4",
                "oracle_text": oracle,
                "keywords": [],
            })
            .to_string()
        };
        let ruleset = crate::default_ruleset().expect("ruleset");
        let source = fixture(printing_clause);
        let compiled = crate::compile_oracle_fixture(&source, &ruleset)
            .expect("negative X binds the amount for the printed mass damage clause");
        assert_eq!(
            compiled.abilities[0]
                .spec
                .activation
                .as_ref()
                .unwrap()
                .loyalty_cost,
            Some(LoyaltyCost::RemoveChosenX),
        );
        let evidence = crate::draft_evidence(&[compiled]).expect("evidence");
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).expect("artifact");
        let pack = crate::load_cardpack(&bytes).expect("verified pack");
        let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&pack.catalog).expect("rules text"),
            printing_clause
        );
        assert!(
            crate::compile_oracle_fixture(
                &fixture("−2: Chandra deals X damage to each creature."),
                &ruleset,
            )
            .is_err()
        );
    }

    pub(crate) fn printed_planeswalker_exemplar_clauses_compile() {
        let ruleset = crate::default_ruleset().unwrap();
        let mut failures = Vec::new();
        for oracle in [
            "+1: Creatures you control get +1/+1 and gain haste until end of turn.",
            "−1: Creatures your opponents control get -1/-1 until end of turn.",
            "+1: Attacking creatures you control get +1/+1 until end of turn.",
            "Creatures you control have menace.\n−2: Amass Zombies 2.",
            "+2: Each player draws a card.\n−1: Target player draws a card.\n−10: Target player mills twenty cards.",
            "+1: Draw a card.\n+1: Untap all creatures you control.\n−9: Gain control of up to three target creatures.",
            "Creatures you control have haste.\n−1: Target creature gets +2/+1 and gains haste until end of turn. Scry 1.",
        ] {
            let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000f607","name":"Generic Printed Subject","layout":"normal","mana_cost":"{0}","type_line":"Planeswalker","loyalty":"5","oracle_text":oracle}).to_string();
            let compiled = match crate::compile_oracle_fixture(&source, &ruleset) {
                Ok(card) => card,
                Err(e) => {
                    failures.push(format!("{oracle}: {e:?}"));
                    continue;
                }
            };
            let linked =
                crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
            let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
            crate::catalog_ability_shapes(&catalog).unwrap_or_else(|e| panic!("{oracle}: {e:?}"));
            let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id)
                .plain_text(&catalog)
                .unwrap();
            if rendered.replace(
                " (They can't be blocked except by two or more creatures.)",
                "",
            ) != oracle
            {
                failures.push(format!("{oracle}: rendered {rendered:?}"));
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }
}
