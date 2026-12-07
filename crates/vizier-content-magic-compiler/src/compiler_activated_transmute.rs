//! CR 702.53: a sorcery-speed hand activation, with discard paid as a cost.
use crate::{
    AbilityAst, ActivationTiming, EffectPlayer, EffectSpec, ResolutionObjectChoiceSpec,
    TargetSpecPredicate, TriggerPlayer, ZoneMoveDestination, ZoneMovePlacement,
};

pub(crate) fn transmute(
    mut activation: crate::ActivationSpec,
) -> (AbilityAst, &'static str, &'static str) {
    activation.timing = ActivationTiming::Sorcery;
    activation.resolution_object_choice = Some(Box::new(ResolutionObjectChoiceSpec {
        predicate: TargetSpecPredicate::SourceControllerLibraryCardWithSourceManaValue,
        source_player: TriggerPlayer::AbilityController,
        chooser: TriggerPlayer::AbilityController,
        minimum: 0,
        maximum: 1,
        reveal: true,
    }));
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: Vec::new(),
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::Primitive(
                crate::EffectPrimitive::SearchRegion {
                    plan: crate::LibrarySearchPlan::Fixed {
                        owner: EffectPlayer::AbilityController,
                        count: 1,
                    },
                    destination: ZoneMoveDestination::PlayerRegion {
                        region: vizier_rules::RegionKind::Hand,
                        player: EffectPlayer::AbilityController,
                        placement: ZoneMovePlacement::Top,
                    },
                    optional: false,
                },
            )],
            duration: None,
        },
        "keyword.transmute_mana",
        "card_flow.transmute",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{
        ReminderPolicy, RulesTextRenderer, build_catalog, compile_json_line, default_ruleset,
        ruleset_for_cards,
    };

    pub(crate) fn transmute_compiles_renders_and_roundtrips_on_every_card_type() {
        let base = default_ruleset().unwrap();
        for (kind, cost) in [
            ("Creature", "{2}{U}"),
            ("Instant", "{U}{U}"),
            ("Sorcery", "{3}{B}"),
            ("Land", ""),
        ] {
            let text = "Transmute {1}{U}{U} ({1}{U}{U}, Discard this card: Search your library for a card with the same mana value as this card, reveal it, put it into your hand, then shuffle. Transmute only as a sorcery.)";
            let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000f053", "name":"Generic Transmuter", "layout":"normal", "type_line":kind, "mana_cost":cost, "oracle_text":text, "power":"2", "toughness":"2", "keywords":["Transmute"]});
            let compiled = compile_json_line(&source.to_string(), &base).unwrap();
            let spec = &compiled.abilities[0].spec;
            assert_eq!(spec.active_zones, [crate::AbilityZone::Hand]);
            let activation = spec.activation.as_ref().expect("transmute activation");
            assert_eq!(activation.timing, ActivationTiming::Sorcery);
            assert_eq!(
                activation.source_disposition,
                crate::ActivationSourceDisposition::Discard
            );
            let choice = activation
                .resolution_object_choice
                .as_ref()
                .expect("search choice");
            assert_eq!(
                choice.predicate,
                TargetSpecPredicate::SourceControllerLibraryCardWithSourceManaValue
            );
            assert_eq!(
                (choice.minimum, choice.maximum, choice.reveal),
                (0, 1, true)
            );
            let ruleset = ruleset_for_cards(&base, std::slice::from_ref(&compiled)).unwrap();
            let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
            let bytes = crate::compile_cardpack_artifact(&source.to_string(), &evidence).unwrap();
            let loaded = crate::load_cardpack(&bytes).unwrap();
            assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
            let catalog = build_catalog(vec![compiled], &ruleset).unwrap();
            assert_eq!(loaded.catalog, catalog);
            for policy in [ReminderPolicy::None, ReminderPolicy::Standard] {
                let report =
                    RulesTextRenderer::new(&catalog, policy).render_card(catalog.cards[0].id);
                assert!(report.is_complete(), "{:?}", report.errors);
                let rendered = report.plain_text(&catalog).unwrap();
                assert_eq!(
                    rendered,
                    if policy == ReminderPolicy::None {
                        "Transmute {1}{U}{U}"
                    } else {
                        text
                    }
                );
            }
        }
    }
}
