use crate::*;

pub(crate) fn scavenge_compiles_renders_and_roundtrips() {
    let base = default_ruleset().unwrap();
    for cost in ["{0}", "{5}{G}", "{4}{G}{G}", "{6}{B}", "{B/G}"] {
        let reminder = format!(
            "Scavenge {cost} ({cost}, Exile this card from your graveyard: Put a number of +1/+1 counters equal to this card's power on target creature. Scavenge only as a sorcery.)"
        );
        for text in [format!("Scavenge {cost}"), reminder.clone()] {
            let source = serde_json::json!({
                "oracle_id":"00000000-0000-4000-8000-000000009797", "name":"Generic Scavenger",
                "layout":"normal", "mana_cost":"{1}{G}", "type_line":"Creature",
                "power":"3", "toughness":"2", "oracle_text":text, "keywords":["Scavenge"]
            })
            .to_string();
            let compiled = compile_json_line(&source, &base).unwrap();
            let AbilityAst::ActivatedEffects {
                activation,
                targets,
                ..
            } = &compiled.abilities[0].ast
            else {
                panic!();
            };
            assert_eq!(activation.active_zones, Some(vec![AbilityZone::Graveyard]));
            assert_eq!(activation.timing, ActivationTiming::Sorcery);
            assert_eq!(
                activation.source_disposition,
                ActivationSourceDisposition::Exile
            );
            assert_eq!(targets.len(), 1);
            assert!(matches!(
                &compiled.abilities[0].program.operations[..],
                [vizier_rules::Operation::ValidateTarget { .. },
                 vizier_rules::Operation::Query { kind: vizier_rules::QueryKind::ObjectPower, .. },
                 ..,
                 vizier_rules::Operation::If { then_operations, .. },
                 vizier_rules::Operation::Return]
                    if matches!(then_operations.as_slice(),
                        [vizier_rules::Operation::ProposeEvent {
                            kind: vizier_rules::ProposalKind::CounterChange, ..
                        }])
            ));
            let evidence = draft_evidence(std::slice::from_ref(&compiled)).unwrap();
            let bytes = compile_cardpack_artifact(&source, &evidence).unwrap();
            let loaded = load_cardpack(&bytes).unwrap();
            assert_eq!(encode_cardpack(&loaded).unwrap(), bytes);
            let catalog = &loaded.catalog;
            for (policy, expected) in [
                (ReminderPolicy::None, format!("Scavenge {cost}")),
                (ReminderPolicy::Standard, reminder.clone()),
            ] {
                let rendered =
                    RulesTextRenderer::new(catalog, policy).render_card(catalog.cards[0].id);
                assert!(rendered.is_complete(), "{:?}", rendered.errors);
                assert_eq!(rendered.plain_text(catalog).unwrap(), expected);
            }
            let mut mutant = catalog.clone();
            let id = mutant.abilities[0].programs.resolution.unwrap();
            let program = &mut mutant.programs[id.index() as usize];
            if let vizier_rules::Operation::Query { kind, .. } = &mut program.operations[1] {
                *kind = vizier_rules::QueryKind::ObjectToughness;
            }
            let rendered = RulesTextRenderer::new(&mutant, ReminderPolicy::Standard)
                .render_card(mutant.cards[0].id);
            assert!(!rendered.is_complete());
        }
    }
}

#[cfg(feature = "oracle-grammar")]
#[test]
fn varolz_grants_source_cost_scavenge_to_own_graveyard_creature_cards() {
    let source = include_str!("testdata/varolz-exact.jsonl");
    let rules = default_ruleset().unwrap();
    let card = compile_oracle_fixture(source, &rules).unwrap();
    let granted = card
        .abilities
        .iter()
        .find(|ability| !ability.intrinsic && ability.mechanic_id == "keyword.scavenge.reminder")
        .unwrap();
    let activation = granted.spec.activation.as_ref().unwrap();
    assert_eq!(
        activation.dynamic_mana_cost,
        Some(ActivationManaCost::SourceObjectManaCost)
    );
    assert_eq!(activation.mana_cost, None);
    assert_eq!(activation.active_zones, Some(vec![AbilityZone::Graveyard]));
    assert_eq!(activation.timing, ActivationTiming::Sorcery);
    assert_eq!(
        activation.source_disposition,
        ActivationSourceDisposition::Exile
    );
    assert_eq!(granted.spec.targets.len(), 1);
    assert!(granted.program.operations.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::Query {
            kind: vizier_rules::QueryKind::ObjectPower,
            ..
        }
    )));
    let regeneration = card
        .abilities
        .iter()
        .find(|a| a.intrinsic && a.ordinal == 1)
        .expect("the printed regeneration ability remains present");
    assert!(
        matches!(regeneration.spec.additional_costs.as_slice(), [AdditionalCostSpec::Extension(
        AdditionalCostExtension::SacrificeAnotherPermanent(TargetSpecPredicate::PermanentTypes(types))
    )] if types == &[PermanentType::Creature])
    );
    assert!(regeneration.spec.targets.is_empty());
    assert!(regeneration.program.operations.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::ApplyAction {
            kind: vizier_rules::ActionKind::RegenerateObject,
            ..
        }
    )));
    let linked = ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = build_catalog(vec![card], &linked).unwrap();
    let selector = &catalog.abilities[0].static_contributions[0].selector;
    assert_eq!(
        selector.object_relation,
        StaticObjectRelation::CardsInSourceControllerGraveyard
    );
    assert_eq!(selector.controller, StaticControllerScope::Any);
    assert_eq!(
        selector.permanent_types,
        [catalog.registries.card_types.id_for("Creature").unwrap()]
    );
}

#[cfg(feature = "oracle-grammar")]
#[test]
fn varolz_granted_scavenge_renders_from_typed_operands() {
    let source = include_str!("testdata/varolz-exact.jsonl");
    let original: serde_json::Value = serde_json::from_str(source).unwrap();
    let expected = original["oracle_text"].as_str().unwrap();
    let rules = default_ruleset().unwrap();
    let mut card = compile_oracle_fixture(source, &rules).expect("pinned Varolz compiles");
    for ability in &mut card.abilities {
        ability.source.clear();
    }
    let linked = ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = build_catalog(vec![card], &linked).unwrap();
    for policy in [ReminderPolicy::None, ReminderPolicy::Standard] {
        let rendered = RulesTextRenderer::new(&catalog, policy).render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), expected);
    }
    // The typed presentation marker is source-specific: no reminder is added
    // under None when the input does not include one.
    let mut without = original.clone();
    let full = original["oracle_text"].as_str().unwrap();
    let start = full.find(" (Exile a creature card").unwrap();
    let end = full[start..].find(')').unwrap() + start + 1;
    let plain = format!("{}{}", &full[..start], &full[end..]);
    without["oracle_text"] = plain.clone().into();
    let mut no_reminder = compile_oracle_fixture(&without.to_string(), &rules).unwrap();
    for ability in &mut no_reminder.abilities {
        ability.source.clear();
    }
    let no_reminder_rules = ruleset_for_cards(&rules, std::slice::from_ref(&no_reminder)).unwrap();
    let no_reminder_catalog = build_catalog(vec![no_reminder], &no_reminder_rules).unwrap();
    let rendered = RulesTextRenderer::new(&no_reminder_catalog, ReminderPolicy::None)
        .render_card(no_reminder_catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(rendered.plain_text(&no_reminder_catalog).unwrap(), plain);
    let mut mutant = catalog.clone();
    let program_id = mutant
        .abilities
        .iter()
        .find(|ability| {
            ability.activation.as_ref().is_some_and(|a| {
                a.dynamic_mana_cost == Some(ActivationManaCost::SourceObjectManaCost)
            })
        })
        .and_then(|ability| ability.programs.resolution)
        .expect("linked scavenge program");
    let program = &mut mutant.programs[program_id.index() as usize];
    let vizier_rules::Operation::Query { kind, .. } = &mut program.operations[1] else {
        panic!("source query")
    };
    *kind = vizier_rules::QueryKind::ObjectToughness;
    let rendered =
        RulesTextRenderer::new(&mutant, ReminderPolicy::Standard).render_card(mutant.cards[0].id);
    assert!(
        !rendered.is_complete(),
        "a changed source operand must not render as scavenge"
    );
}
