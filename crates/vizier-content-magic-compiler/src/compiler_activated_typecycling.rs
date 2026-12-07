use crate::compiler_clause_parts::valid_subtype;
use crate::{
    AbilityAst, AbilityZone, ActivationSpec, EffectPlayer, EffectSpec, PermanentType,
    ResolutionObjectChoiceSpec, TargetSpecPredicate, TriggerPlayer, ZoneMoveDestination,
    ZoneMovePlacement,
};

fn searched_type(label: &str) -> Option<(Vec<PermanentType>, Vec<String>, Vec<String>)> {
    let result = match label {
        "Basic land" => (
            vec![PermanentType::Land],
            vec!["Basic".to_owned()],
            Vec::new(),
        ),
        "Artifact" => (vec![PermanentType::Artifact], Vec::new(), Vec::new()),
        "Creature" => (vec![PermanentType::Creature], Vec::new(), Vec::new()),
        "Enchantment" => (vec![PermanentType::Enchantment], Vec::new(), Vec::new()),
        "Land" => (vec![PermanentType::Land], Vec::new(), Vec::new()),
        "Planeswalker" | "Instant" | "Sorcery" => return None,
        subtype
            if valid_subtype(subtype)
                && (crate::compiler_clause_parts::recognized_creature_subtype(subtype)
                    || matches!(
                        subtype,
                        "Plains" | "Island" | "Swamp" | "Mountain" | "Forest"
                    )) =>
        {
            (Vec::new(), Vec::new(), vec![subtype.to_owned()])
        }
        _ => return None,
    };
    Some(result)
}

pub(crate) fn source_keyword(keyword: &str) -> bool {
    keyword == "Typecycling"
        || keyword
            .strip_suffix("cycling")
            .is_some_and(|label| searched_type(label).is_some())
}

pub(crate) fn predicate(label: &str) -> Option<TargetSpecPredicate> {
    let (card_types, required_supertypes, required_subtypes) = searched_type(label)?;
    Some(TargetSpecPredicate::ZoneCards {
        zone: AbilityZone::Library,
        card_types,
        required_supertypes,
        required_subtypes,
    })
}

pub(crate) fn search(
    mut activation: ActivationSpec,
    predicate: TargetSpecPredicate,
) -> (AbilityAst, &'static str, &'static str) {
    activation.resolution_object_choice = Some(Box::new(ResolutionObjectChoiceSpec {
        predicate,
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
        "keyword.typecycling_mana",
        "card_flow.typecycling",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{
        ReminderPolicy, RulesTextRenderer, build_catalog, compile_json_line, default_ruleset,
        ruleset_for_cards,
    };

    pub(crate) fn typecycling_compiles_and_renders_from_typed_search() {
        let base = default_ruleset().expect("ruleset");
        for (label, keyword) in [
            ("Wizard", "Wizardcycling"),
            ("Plains", "Plainscycling"),
            ("Basic land", "Basic landcycling"),
        ] {
            let oracle_text = format!("{label}cycling {{2}}");
            let source = format!(
                r#"{{"oracle_id":"00000000-0000-4000-8000-00000000c129","name":"Generic Typecycler","layout":"normal","type_line":"Creature — Wizard","oracle_text":"{oracle_text}","power":"2","toughness":"2","keywords":["{keyword}","Typecycling"]}}"#
            );
            let compiled = compile_json_line(&source, &base).expect("typecycling Oracle text");
            let spec = &compiled.abilities[0].spec;
            assert_eq!(spec.active_zones, [AbilityZone::Hand]);
            let activation = spec.activation.as_ref().expect("typecycling activation");
            assert_eq!(
                activation.source_disposition,
                crate::ActivationSourceDisposition::Discard
            );
            assert!(activation.resolution_object_choice.is_some());
            assert!(matches!(
                spec.effects.as_slice(),
                [EffectSpec::Primitive(
                    crate::EffectPrimitive::SearchRegion { .. }
                )]
            ));
            let ruleset =
                ruleset_for_cards(&base, std::slice::from_ref(&compiled)).expect("card ruleset");
            let catalog = build_catalog(vec![compiled], &ruleset).expect("catalog");
            for policy in [ReminderPolicy::None, ReminderPolicy::Standard] {
                let report =
                    RulesTextRenderer::new(&catalog, policy).render_card(catalog.cards[0].id);
                assert!(report.is_complete(), "{:?}", report.errors);
                let rendered = report.plain_text(&catalog).expect("rendered text");
                assert!(rendered.starts_with(&oracle_text), "{label}: {rendered}");
            }
        }
    }

    pub(crate) fn step_through_compiles_both_clauses() {
        let base = default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"c4fa89c7-f00d-42ef-bd67-407a288cd054","name":"Step Through","layout":"normal","mana_cost":"{3}{U}{U}","type_line":"Sorcery","oracle_text":"Return two target creatures to their owners' hands.\nWizardcycling {2} ({2}, Discard this card: Search your library for a Wizard card, reveal it, put it into your hand, then shuffle.)","keywords":["Wizardcycling","Typecycling","Cycling"]}"#;
        let compiled = compile_json_line(source, &base).expect("Step Through Oracle text");
        let ruleset =
            ruleset_for_cards(&base, std::slice::from_ref(&compiled)).expect("card ruleset");
        let catalog = build_catalog(vec![compiled], &ruleset).expect("catalog");
        let report = RulesTextRenderer::new(&catalog, ReminderPolicy::Standard)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        let rendered = report.plain_text(&catalog).expect("rendered text");
        assert!(
            rendered.starts_with(
                "Return two target creatures to their owners' hands.\nWizardcycling {2}"
            ),
            "{rendered}"
        );
    }
}
