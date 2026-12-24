use super::*;
use serde_json::json;
use vizier_content_magic_compiler::OracleGrammarCompiler;

fn catalog(text: &str, keywords: &[&str], changes: &serde_json::Value) -> DefinitionCatalog {
    let mut source = json!({
        "oracle_id": "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa",
        "name": "Template Subject", "layout": "normal", "mana_cost": "{3}{U}",
        "type_line": "Creature — Drake", "power": "2", "toughness": "4",
        "oracle_text": text, "keywords": keywords,
    });
    source
        .as_object_mut()
        .unwrap()
        .extend(changes.as_object().unwrap().clone());
    let ruleset = default_ruleset().unwrap();
    let compiled = OracleGrammarCompiler::shared()
        .unwrap()
        .compile(&serde_json::from_value(source).unwrap(), &ruleset)
        .unwrap_or_else(|error| panic!("Oracle fixture {text:?}: {error:?}"));
    compile_catalog(
        &ruleset,
        vec![compiled],
        None,
        CatalogRulesTextPolicy::AllowSyntheticOverlay,
    )
    .unwrap()
    .catalog
}

/// The one unit a report prints at `index`, as the generator's shape name
/// and parameters.
fn printed(index: u32, parameters: UnitParameters) -> PrintedUnit {
    PrintedUnit {
        index,
        shape: parameters.shape(),
        parameters,
    }
}

/// The parameters of the card's one unit, when it prints exactly one.
fn only_unit(shape: Option<CardShape>) -> Option<UnitParameters> {
    let mut units = shape?.abilities;
    (units.len() == 1).then(|| units.remove(0).parameters)
}

#[test]
fn venture_subject_is_found_by_oracle_id_behind_its_dungeons() {
    // A venture card compiles with its dungeon dependencies ahead of it, so the
    // first catalog card is a dungeon, not the source: the sweep of 2026-10-10
    // read the dungeon's Oracle ID into every AFR report and refused the batch.
    let venture_catalog = catalog(
        "Whenever this creature attacks, venture into the dungeon.",
        &[],
        &json!({}),
    );
    assert!(
        venture_catalog.cards.len() > 1,
        "dungeons accompany a venture card"
    );
    assert_ne!(
        venture_catalog.cards[0].oracle_id, "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa",
        "the first card is a dungeon"
    );
    let card =
        subject(&venture_catalog, "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa").expect("the source card");
    let found = coverage(&venture_catalog, card);
    assert_eq!(found.oracle_id, "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa");
    assert!(
        found.shape.is_none(),
        "venture is outside the class template contract"
    );
    assert_eq!(
        subject(&venture_catalog, "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb"),
        None
    );
}

#[test]
fn placed_subjects_keep_their_hybrid_costs_and_cast_subjects_do_not() {
    // The class sweep of 2026-10-11 refused every hybrid-cost keyword creature
    // (Vassal Soul, Slippery Bogle) although the template side accepts them:
    // the characteristics and keyword cases place the creature and never cast
    // it, so its cost symbols are a printed characteristic only.
    let placed = catalog(
        "Flying",
        &["Flying"],
        &json!({"mana_cost": "{1}{W/U}{W/U}"}),
    );
    let found = coverage(&placed, placed.cards[0].id);
    assert!(found.render_complete, "{:?}", found.reason);
    assert_eq!(
        found.shape.expect("a placed creature's shape").keywords,
        ["Flying"]
    );
    // The same holds for a variable cost: placed, {X} is a printed characteristic.
    let variable = catalog("Flying", &["Flying"], &json!({"mana_cost": "{X}{U}"}));
    assert!(coverage(&variable, variable.cards[0].id).shape.is_some());
    // A spell is cast from the case's five-color pool, which cannot pay hybrid.
    let cast = catalog(
        "Template Subject deals 3 damage to any target.",
        &[],
        &json!({"mana_cost": "{R/G}", "type_line": "Instant", "power": null, "toughness": null}),
    );
    let found = coverage(&cast, cast.cards[0].id);
    assert!(
        found.shape.is_none(),
        "a hybrid-cost spell stays outside the contract"
    );
    assert_eq!(found.reason.as_deref(), Some(OUTSIDE));
}

#[test]
fn enchantment_creatures_are_creatures_to_the_class_contract() {
    // Golden-Tail Disciple (Enchantment Creature, lifelink) passed the template
    // side and was refused here as no kind the contract covers.
    let found_catalog = catalog(
        "Lifelink",
        &["Lifelink"],
        &json!({"type_line": "Enchantment Creature — Fox Monk"}),
    );
    let found = coverage(&found_catalog, found_catalog.cards[0].id);
    assert!(found.render_complete, "{:?}", found.reason);
    assert_eq!(
        found
            .shape
            .expect("an enchantment creature's shape")
            .keywords,
        ["Lifelink"]
    );
}

#[test]
fn class_shape_uses_typed_characteristics_and_all_intrinsic_behavior() {
    for (power, toughness) in [(1, 1), (2, 0), (2, 2)] {
        let text = format!(
            "When this creature enters, target creature gets +{power}/+{toughness} until end of turn."
        );
        let pump_catalog = catalog(&text, &[], &json!({}));
        let found = coverage(&pump_catalog, pump_catalog.cards[0].id);
        assert!(found.render_complete, "{:?}", found.reason);
        assert_eq!(
            only_unit(found.shape),
            Some(UnitParameters::EntersPumpTarget(EntersPumpTargetShape {
                power,
                toughness,
            }))
        );
    }
    let pump_catalog = catalog(
        "When this creature enters, target creature gets +1/+1 until end of turn.\n{T}: Draw a card.",
        &[],
        &json!({}),
    );
    assert!(
        coverage(&pump_catalog, pump_catalog.cards[0].id)
            .shape
            .is_none()
    );
    for (text, keywords) in [
        ("", vec![]),
        ("Flying", vec!["Flying"]),
        ("Flying, vigilance", vec!["Flying", "Vigilance"]),
    ] {
        let catalog = catalog(
            text,
            &keywords,
            &json!({"type_line": "Legendary Artifact Creature — Drake"}),
        );
        let found = coverage(&catalog, catalog.cards[0].id);
        assert!(found.render_complete);
        assert_eq!(
            found.shape,
            Some(CardShape {
                keywords: keywords
                    .iter()
                    .map(|keyword| (*keyword).to_owned())
                    .collect(),
                legendary: true,
                power: Some(2),
                toughness: Some(4),
                rampage_amount: None,
                abilities: vec![],
            })
        );
        assert!(found.reason.is_none());
    }
}

#[test]
fn numeric_rampage_shape_requires_the_entire_intrinsic_graph() {
    for amount in [1, 2, 3, 16] {
        let mut catalog = catalog(&format!("Rampage {amount}"), &["Rampage"], &json!({}));
        let found = coverage(&catalog, catalog.cards[0].id);
        assert!(found.render_complete);
        assert_eq!(
            found.shape.as_ref().map(|shape| shape.rampage_amount),
            Some(Some(amount)),
            "{:?}",
            found.reason
        );
        assert_eq!(catalog.faces[0].abilities.len(), 1);
        assert_eq!(catalog.abilities.len(), 2);
        let repeated = catalog.faces[0].abilities[0];
        catalog.faces[0].abilities.push(repeated);
        assert!(coverage(&catalog, catalog.cards[0].id).shape.is_none());
    }
    for (text, keywords) in [
        ("Trample\nRampage 2", vec!["Trample", "Rampage"]),
        ("Rampage 1\n{T}: Draw a card.", vec!["Rampage"]),
    ] {
        let catalog = catalog(text, &keywords, &json!({}));
        assert!(coverage(&catalog, catalog.cards[0].id).shape.is_none());
    }
}

#[test]
fn compiled_extra_effect_is_not_covered_by_a_keyword_template() {
    let catalog = catalog("Flying\n{T}: Draw a card.", &["Flying"], &json!({}));
    let found = coverage(&catalog, catalog.cards[0].id);
    assert!(found.render_complete);
    assert!(found.shape.is_none());
    assert!(found.reason.is_some());
}

#[test]
fn class_shape_rejects_uncovered_characteristic_and_casting_rules() {
    for changes in [
        json!({"type_line": "Snow Creature — Drake"}),
        json!({"type_line": "World Creature — Drake"}),
        json!({"toughness": "0"}),
        json!({"toughness": "-1"}),
    ] {
        let catalog = catalog("Flying", &["Flying"], &changes);
        assert!(
            coverage(&catalog, catalog.cards[0].id).shape.is_none(),
            "{changes}"
        );
    }
    let mut catalog = catalog("Flying", &["Flying"], &json!({}));
    catalog.cards[0]
        .casting_restrictions
        .insert(vizier_content_magic_compiler::CardCastingRestriction::DeclareBlockersStep);
    assert!(coverage(&catalog, catalog.cards[0].id).shape.is_none());
}

#[test]
fn rendering_failures_remain_separate_from_template_shape() {
    let mut catalog = catalog("{T}: Draw a card, then discard a card.", &[], &json!({}));
    let id = catalog.cards[0].id;
    assert!(coverage(&catalog, id).render_complete);
    assert!(catalog.abilities[0].display.is_some());
    let text = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
        .render_card(id)
        .plain_text(&catalog)
        .unwrap();
    assert_eq!(text, "{T}: Draw a card, then discard a card.");
    catalog.programs.clear();
    assert!(coverage(&catalog, id).render_complete);
    assert_eq!(
        RulesTextRenderer::new(&catalog, ReminderPolicy::None)
            .render_card(id)
            .plain_text(&catalog)
            .unwrap(),
        text
    );
    catalog.abilities.clear();
    let found = coverage(&catalog, id);
    assert!(!found.render_complete);
    assert!(found.shape.is_none());
    assert!(found.reason.unwrap().starts_with("rendering:"));
}

#[test]
fn class_shape_does_not_depend_on_source_or_card_name() {
    let mut catalog = catalog("Flying", &["Flying"], &json!({"name": "Renamed Witness"}));
    let id = catalog.cards[0].id;
    let before = coverage(&catalog, id).shape.unwrap();
    catalog.cards[0].oracle_id = "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb".to_owned();
    assert_eq!(coverage(&catalog, id).shape, Some(before));
}

#[test]
fn class_shape_reports_the_compiled_stat_operands() {
    for (power, toughness) in [(-1, 1), (19, 3), (20, 3), (23, 5)] {
        let catalog = catalog(
            "Flying",
            &["Flying"],
            &json!({"power": power.to_string(), "toughness": toughness.to_string()}),
        );
        let shape = coverage(&catalog, catalog.cards[0].id).shape.unwrap();
        assert_eq!(
            (shape.power, shape.toughness),
            (Some(power), Some(toughness))
        );
    }
}

#[test]
fn entry_life_shape_requires_exact_source_trigger_and_ability_controller() {
    for (text, expected) in [
        (
            "When this land enters, you gain 2 life.\n{T}: Add {C}.",
            json!([
                {"index": 1, "shape": "land-enters-gain-life", "parameters": {"amount": 2}},
                {"index": 2, "shape": "activated-tap-mana", "parameters": {"adds": ["{C}"]}},
            ]),
        ),
        (
            "This land enters tapped.\nWhen this land enters, you gain 1 life.\n{T}: Add {U} or {B}.",
            json!([
                {"index": 1, "shape": "land-enters-tapped", "parameters": {}},
                {"index": 2, "shape": "land-enters-gain-life", "parameters": {"amount": 1}},
                {"index": 3, "shape": "activated-tap-mana-choice", "parameters": {"choices": ["{U}", "{B}"]}},
            ]),
        ),
    ] {
        let mut catalog = catalog(
            text,
            &[],
            &json!({
                "type_line": "Land", "mana_cost": "", "power": null, "toughness": null,
            }),
        );
        let found = coverage(&catalog, catalog.cards[0].id);
        assert!(found.render_complete, "{:?}", found.reason);
        assert_eq!(
            serde_json::to_value(found.shape.unwrap().abilities).unwrap(),
            expected
        );
        catalog
            .abilities
            .iter_mut()
            .find(|ability| ability.trigger.is_some())
            .unwrap()
            .trigger
            .as_mut()
            .unwrap()
            .exclude_source = true;
        assert!(coverage(&catalog, catalog.cards[0].id).shape.is_none());
    }

    let mut catalog = catalog(
        "When this creature enters, you gain 4 life.",
        &[],
        &json!({}),
    );
    let card = catalog.cards[0].id;
    let ability = catalog.faces[0].abilities[0];
    let resolution = catalog
        .ability(ability)
        .unwrap()
        .programs
        .resolution
        .unwrap();
    assert_eq!(
        coverage(&catalog, card).shape.unwrap().abilities,
        vec![printed(
            1,
            UnitParameters::EntersGainLife(EntersGainLifeShape { amount: 4 })
        )]
    );

    let original = catalog.clone();
    catalog.abilities[0]
        .trigger
        .as_mut()
        .unwrap()
        .exclude_source = true;
    assert!(coverage(&catalog, card).shape.is_none());

    catalog = original.clone();
    catalog.programs[resolution.index() as usize].parameters[0] =
        vizier_rules::Register::new(0, vizier_rules::ValueType::Object);
    assert!(coverage(&catalog, card).shape.is_none());

    catalog = original.clone();
    catalog.programs[resolution.index() as usize]
        .operations
        .insert(
            1,
            vizier_rules::Operation::ConstInt {
                out: vizier_rules::Register::new(2, vizier_rules::ValueType::Int),
                value: 1,
            },
        );
    assert!(coverage(&catalog, card).shape.is_none());

    catalog = original;
    catalog.faces[0].abilities.push(ability);
    assert!(coverage(&catalog, card).shape.is_none());
}

#[test]
fn entry_draw_program_is_refused_by_the_class_decoder() {
    let catalog = catalog("When this creature enters, draw a card.", &[], &json!({}));
    let card = catalog.cards[0].id;
    let ability = catalog.faces[0].abilities[0];
    let resolution = catalog
        .ability(ability)
        .unwrap()
        .programs
        .resolution
        .unwrap();
    let program = &catalog.programs[resolution.index() as usize];
    assert_eq!(program.kind, vizier_rules::ProgramKind::TriggerResolution);
    assert!(matches!(program.operations.as_slice(), [
        vizier_rules::Operation::ConstInt { out: count, value: 1 },
        vizier_rules::Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::Draw,
            inputs,
        },
        vizier_rules::Operation::Return,
    ] if matches!(program.parameters.as_slice(), [player] if inputs.as_slice() == [*player, *count])));
    let trigger = catalog.ability(ability).unwrap().trigger.as_ref().unwrap();
    assert_eq!(
        trigger.subject,
        vizier_content_magic_compiler::TriggerSubject::Source
    );
    assert_eq!(
        trigger.to_zone,
        Some(vizier_content_magic_compiler::AbilityZone::Battlefield)
    );
    // The class decoder only admits its exact supported program contract.
    assert!(coverage(&catalog, card).shape.is_none());
}

#[test]
fn activated_pump_shape_reports_cost_change_and_once_each_turn() {
    for (text, cost, power, toughness, once) in [
        (
            "{R}: This creature gets +1/+0 until end of turn.",
            vec!["{R}"],
            1,
            0,
            false,
        ),
        (
            "{1}{G}: This creature gets +1/+1 until end of turn. Activate only once each turn.",
            vec!["{1}", "{G}"],
            1,
            1,
            true,
        ),
        (
            "{B}: This creature gets +1/-1 until end of turn.",
            vec!["{B}"],
            1,
            -1,
            false,
        ),
        (
            "{2}: This creature gets +2/+2 until end of turn.",
            vec!["{2}"],
            2,
            2,
            false,
        ),
    ] {
        let catalog = catalog(text, &[], &json!({}));
        let found = coverage(&catalog, catalog.cards[0].id);
        assert!(found.render_complete, "{text}: {:?}", found.reason);
        assert_eq!(
            found.shape,
            Some(CardShape {
                keywords: vec![],
                legendary: false,
                power: Some(2),
                toughness: Some(4),
                rampage_amount: None,
                abilities: vec![printed(
                    1,
                    UnitParameters::ActivatedPump(ActivatedPumpShape {
                        cost: cost.into_iter().map(str::to_owned).collect(),
                        power,
                        toughness,
                        once_each_turn: once,
                    })
                )],
            }),
            "{text}: {:?}",
            found.reason
        );
    }
}

#[test]
fn activated_pump_shape_keeps_keywords_separate_and_refuses_other_activations() {
    let composed = catalog(
        "Flying\n{R}: This creature gets +1/+0 until end of turn.",
        &["Flying"],
        &json!({}),
    );
    let shape = coverage(&composed, composed.cards[0].id).shape.unwrap();
    assert_eq!(shape.keywords, vec!["Flying".to_owned()]);
    // The keyword paragraph takes the first display position, so the pump is
    // the case language's `ability printed 2`.
    assert_eq!(
        shape.abilities,
        vec![printed(
            2,
            UnitParameters::ActivatedPump(ActivatedPumpShape {
                cost: vec!["{R}".to_owned()],
                power: 1,
                toughness: 0,
                once_each_turn: false,
            })
        )],
        "the report separates keywords from the units; the generator decides composition"
    );
    // Each of these compiles and exercises a target, timing window, count
    // limit, or sacrifice cost outside the template.
    for text in [
        "{R}: Target creature gets +1/+0 until end of turn.",
        "{R}: This creature gets +1/+0 until end of turn. Activate only during combat.",
        "{R}: This creature gets +1/+0 until end of turn. Activate no more than twice each turn.",
        "Sacrifice a creature: This creature gets +2/+2 until end of turn.",
    ] {
        let catalog = catalog(text, &[], &json!({}));
        let found = coverage(&catalog, catalog.cards[0].id);
        assert!(found.shape.is_none(), "{text}: {:?}", found.shape);
    }
    let mut variable = catalog(
        "{R}: This creature gets +1/+0 until end of turn.",
        &[],
        &json!({}),
    );
    let ability = variable.ability(variable.faces[0].abilities[0]).unwrap();
    let cost = ability.activation.as_ref().unwrap().mana_cost.unwrap();
    variable.costs[cost.index() as usize].symbols = vec![ManaSymbol::Variable];
    assert!(coverage(&variable, variable.cards[0].id).shape.is_none());
}

#[test]
fn activated_regenerate_shape_reports_its_cost_and_refuses_targets() {
    for (text, cost) in [
        ("{B}: Regenerate this creature.", vec!["{B}"]),
        ("{1}{G}: Regenerate this creature.", vec!["{1}", "{G}"]),
        ("{2}: Regenerate this creature.", vec!["{2}"]),
    ] {
        let catalog = catalog(text, &[], &json!({}));
        let found = coverage(&catalog, catalog.cards[0].id);
        assert!(found.render_complete, "{text}: {:?}", found.reason);
        assert_eq!(
            found.shape,
            Some(CardShape {
                keywords: vec![],
                legendary: false,
                power: Some(2),
                toughness: Some(4),
                rampage_amount: None,
                abilities: vec![printed(
                    1,
                    UnitParameters::ActivatedRegenerate(ActivatedRegenerateShape {
                        cost: cost.into_iter().map(str::to_owned).collect(),
                        once_each_turn: false,
                    })
                )],
            }),
            "{text}: {:?}",
            found.reason
        );
    }
    let catalog = catalog("{B}: Regenerate target creature.", &[], &json!({}));
    let found = coverage(&catalog, catalog.cards[0].id);
    assert!(found.shape.is_none(), "{:?}", found.shape);
}

#[test]
fn activated_tap_target_shape_reports_its_cost_and_tap_and_refuses_other_targets() {
    for (text, cost, taps) in [
        ("{W}, {T}: Tap target creature.", vec!["{W}"], true),
        (
            "{1}{W}, {T}: Tap target creature.",
            vec!["{1}", "{W}"],
            true,
        ),
        ("{2}: Tap target creature.", vec!["{2}"], false),
    ] {
        let catalog = catalog(text, &[], &json!({}));
        let found = coverage(&catalog, catalog.cards[0].id);
        assert!(found.render_complete, "{text}: {:?}", found.reason);
        assert_eq!(
            only_unit(found.shape),
            Some(UnitParameters::ActivatedTapTarget(
                ActivatedTapTargetShape {
                    cost: cost.into_iter().map(str::to_owned).collect(),
                    taps_source: taps,
                    once_each_turn: false,
                }
            )),
            "{text}: {:?}",
            found.reason
        );
    }
    for text in [
        "{W}, {T}: Untap target creature.",
        "{W}, {T}: Tap target artifact.",
        "{W}, {T}: Tap target creature with power 2 or less.",
    ] {
        let catalog = catalog(text, &[], &json!({}));
        let found = coverage(&catalog, catalog.cards[0].id);
        assert!(found.shape.is_none(), "{text}: {:?}", found.shape);
    }
}

#[test]
fn tap_mana_shape_reports_the_added_symbol_and_refuses_paid_or_chosen_mana() {
    tap_mana_choice_creature_reports_both_colors_at_its_printed_position();
    painful_mana_land_reports_choices_damage_and_rejects_other_costs();
    tap_mana_any_color_reports_all_choices_and_refuses_other_costs_or_effects();
    for (text, adds) in [
        ("{T}: Add {G}.", "{G}"),
        ("{T}: Add {W}.", "{W}"),
        ("{T}: Add {C}.", "{C}"),
    ] {
        let catalog = catalog(text, &[], &json!({}));
        let found = coverage(&catalog, catalog.cards[0].id);
        assert!(found.render_complete, "{text}: {:?}", found.reason);
        assert_eq!(
            only_unit(found.shape),
            Some(UnitParameters::ActivatedTapMana(ActivatedTapManaShape {
                adds: vec![adds.to_owned()]
            })),
            "{text}: {:?}",
            found.reason
        );
    }
    for text in ["{T}: Add {G}{G}.", "{1}, {T}: Add {G}."] {
        let catalog = catalog(text, &[], &json!({}));
        let found = coverage(&catalog, catalog.cards[0].id);
        assert!(found.shape.is_none(), "{text}: {:?}", found.shape);
    }
    // The same printed ability on an artifact land, whose type line gives it
    // no intrinsic mana, is the land's shape.
    let land = catalog(
        "{T}: Add {W}.",
        &[],
        &json!({"type_line": "Artifact Land", "mana_cost": null, "power": null, "toughness": null}),
    );
    let found = coverage(&land, land.cards[0].id);
    assert_eq!(
        found.shape,
        Some(CardShape {
            keywords: vec![],
            legendary: false,
            power: None,
            toughness: None,
            rampage_amount: None,
            abilities: vec![printed(
                1,
                UnitParameters::ActivatedTapMana(ActivatedTapManaShape {
                    adds: vec!["{W}".to_owned()]
                })
            )],
        }),
        "{:?}",
        found.reason
    );
}

fn tap_mana_choice_creature_reports_both_colors_at_its_printed_position() {
    for first in ["W", "U", "B", "R", "G"] {
        for second in ["W", "U", "B", "R", "G"] {
            if first == second {
                continue;
            }
            for (prefix, keywords, index) in [("", vec![], 1), ("Flying\n", vec!["Flying"], 2)] {
                let text = format!("{prefix}{{T}}: Add {{{first}}} or {{{second}}}.");
                let catalog = catalog(&text, &keywords, &json!({}));
                let found = coverage(&catalog, catalog.cards[0].id);
                assert!(found.render_complete, "{text}: {:?}", found.reason);
                let shape = found.shape.expect("a two-color mana creature's shape");
                assert_eq!(shape.keywords, keywords);
                assert_eq!(
                    shape.abilities,
                    vec![printed(
                        index,
                        UnitParameters::ActivatedTapManaChoice(ActivatedTapManaChoiceShape {
                            choices: vec![format!("{{{first}}}"), format!("{{{second}}}")],
                        }),
                    )],
                );
            }
        }
    }
    for text in [
        "{T}: Add {G}{G} or {U}{U}.",
        "{T}: Add {G} or {U}.\n{T}: Draw a card.",
    ] {
        let catalog = catalog(text, &[], &json!({}));
        assert!(
            coverage(&catalog, catalog.cards[0].id).shape.is_none(),
            "{text}"
        );
    }
}

#[test]
fn equip_pump_shape_reports_the_bonus_and_the_equip_cost_as_one_unit() {
    let equipment = |text: &str, type_line: &str| {
        let keywords: &[&str] = if text.lines().any(|line| line.starts_with("Equip ")) {
            &["Equip"]
        } else {
            &[]
        };
        catalog(
            text,
            keywords,
            &json!({"type_line": type_line, "mana_cost": "{1}", "power": null, "toughness": null}),
        )
    };
    for (text, cost, power, toughness) in [
        ("Equipped creature gets +1/+1.\nEquip {1}", "{1}", 1, 1),
        ("Equipped creature gets +4/+0.\nEquip {5}", "{5}", 4, 0),
        ("Equipped creature gets -1/-1.\nEquip {0}", "{0}", -1, -1),
    ] {
        let catalog = equipment(text, "Artifact — Equipment");
        let found = coverage(&catalog, catalog.cards[0].id);
        assert!(found.render_complete, "{text}: {:?}", found.reason);
        // The compiler builds Equip as an activated ability and, for the bare
        // `Equip {N}` clause, lists no keyword; the generator compares the
        // keyword lists with `Equip` set aside on both sides.
        assert_eq!(
            found.shape,
            Some(CardShape {
                keywords: vec![],
                legendary: false,
                power: None,
                toughness: None,
                rampage_amount: None,
                abilities: vec![printed(
                    1,
                    UnitParameters::EquipPump(EquipPumpShape {
                        cost: vec![cost.to_owned()],
                        power,
                        toughness,
                    })
                )],
            }),
            "{text}: {:?}",
            found.reason
        );
    }
    let legendary = equipment(
        "Equipped creature gets +1/+1.\nEquip {1}",
        "Legendary Artifact — Equipment",
    );
    let found = coverage(&legendary, legendary.cards[0].id);
    assert!(
        found.shape.is_some_and(|shape| shape.legendary),
        "{:?}",
        found.reason
    );
    // A missing cost must never be reported as an explicit zero cost.
    let mut missing = equipment(
        "Equipped creature gets +1/+1.\nEquip {0}",
        "Artifact — Equipment",
    );
    let equip = missing
        .abilities
        .iter_mut()
        .find_map(|a| a.activation.as_mut())
        .unwrap();
    equip.mana_cost = None;
    assert!(coverage(&missing, missing.cards[0].id).shape.is_none());

    // A granted keyword or a bonus without Equip is outside the shape.
    for text in [
        "Equipped creature gets +1/+1 and has flying.\nEquip {1}",
        "Equipped creature has flying.\nEquip {2}",
        "Equipped creature gets +1/+1.",
    ] {
        let catalog = equipment(text, "Artifact — Equipment");
        let found = coverage(&catalog, catalog.cards[0].id);
        assert!(found.shape.is_none(), "{text}: {:?}", found.shape);
    }
    let mut artifact = equipment(
        "Equipped creature gets +1/+1.\nEquip {1}",
        "Artifact — Equipment",
    );
    artifact.faces[0].type_line.subtypes.clear();
    assert!(coverage(&artifact, artifact.cards[0].id).shape.is_none());
    assert_eq!(
        serde_json::to_value(printed(
            1,
            UnitParameters::EquipPump(EquipPumpShape {
                cost: vec!["{3}".to_owned()],
                power: 2,
                toughness: 2,
            })
        ))
        .unwrap(),
        json!({"index": 1, "shape": "equip-pump",
               "parameters": {"cost": ["{3}"], "power": 2, "toughness": 2}})
    );
}

#[test]
fn enters_tapped_land_shape_sets_its_intrinsic_mana_aside() {
    let land = |type_line: &str, text: &str| {
        catalog(
            text,
            &[],
            &json!({"type_line": type_line, "mana_cost": null, "power": null, "toughness": null}),
        )
    };
    for type_line in ["Land — Forest Plains", "Land — Island", "Legendary Land"] {
        let catalog = land(type_line, "This land enters tapped.");
        let found = coverage(&catalog, catalog.cards[0].id);
        assert!(found.render_complete, "{type_line}: {:?}", found.reason);
        let shape = found
            .shape
            .unwrap_or_else(|| panic!("{type_line}: {:?}", found.reason));
        assert_eq!(
            shape.abilities,
            vec![printed(
                1,
                UnitParameters::EntersTapped(EntersTappedShape {})
            )],
            "{type_line}"
        );
        assert_eq!((shape.power, shape.toughness), (None, None));
        assert_eq!(shape.legendary, type_line.starts_with("Legendary"));
    }
    // A typed land with no text is no shape; a creature that enters tapped is
    // outside the land kind; a snow land is outside every class.
    for (type_line, text) in [
        ("Land — Forest Plains", ""),
        ("Snow Land — Forest Plains", "This land enters tapped."),
        ("Creature — Drake", "This creature enters tapped."),
    ] {
        let catalog = catalog(
            text,
            &[],
            &json!({"type_line": type_line, "mana_cost": null, "power": null, "toughness": null}),
        );
        let found = coverage(&catalog, catalog.cards[0].id);
        assert!(
            found.shape.is_none(),
            "{type_line} {text}: {:?}",
            found.shape
        );
    }
}

#[test]
fn spell_shapes_report_their_target_pump_or_any_target_damage() {
    let spell = |type_line: &str, text: &str| {
        catalog(
            text,
            &[],
            &json!({"type_line": type_line, "power": null, "toughness": null, "mana_cost": "{1}{G}"}),
        )
    };
    for (type_line, text, power, toughness) in [
        (
            "Instant",
            "Target creature gets +3/+3 until end of turn.",
            3,
            3,
        ),
        (
            "Sorcery",
            "Target creature gets +4/+0 until end of turn.",
            4,
            0,
        ),
        (
            "Instant",
            "Target creature gets -2/-2 until end of turn.",
            -2,
            -2,
        ),
        (
            "Instant",
            "Target creature gets +1/-1 until end of turn.",
            1,
            -1,
        ),
    ] {
        let catalog = spell(type_line, text);
        let found = coverage(&catalog, catalog.cards[0].id);
        assert!(found.render_complete, "{text}: {:?}", found.reason);
        assert_eq!(
            found.shape,
            Some(CardShape {
                keywords: vec![],
                legendary: false,
                power: None,
                toughness: None,
                rampage_amount: None,
                abilities: vec![printed(
                    1,
                    UnitParameters::SpellPumpTarget(SpellPumpTargetShape { power, toughness })
                )],
            }),
            "{text}: {:?}",
            found.reason
        );
    }
    for (type_line, text, amount) in [
        (
            "Instant",
            "Template Subject deals 3 damage to any target.",
            3,
        ),
        (
            "Sorcery",
            "Template Subject deals 1 damage to any target.",
            1,
        ),
    ] {
        let catalog = spell(type_line, text);
        let found = coverage(&catalog, catalog.cards[0].id);
        assert!(found.render_complete, "{text}: {:?}", found.reason);
        assert_eq!(
            only_unit(found.shape),
            Some(UnitParameters::SpellDamageAnyTarget(
                SpellDamageAnyTargetShape { amount }
            )),
            "{text}: {:?}",
            found.reason
        );
    }
    // A creature target is another shape, outside this one.
    let creature = spell(
        "Instant",
        "Template Subject deals 3 damage to target creature.",
    );
    let found = coverage(&creature, creature.cards[0].id);
    assert!(found.shape.is_none(), "{:?}", found.shape);
}

#[test]
fn composed_units_are_reported_in_face_order_with_their_display_positions() {
    for (text, changes, index, cost) in [
        ("Cycling {R}", json!({}), 1, "{R}"),
        ("Flying\nCycling {2}", json!({}), 2, "{2}"),
        (
            "This land enters tapped.\n{T}: Add {B}.\nCycling {B}",
            json!({"type_line": "Land", "power": null, "toughness": null, "mana_cost": ""}),
            3,
            "{B}",
        ),
        (
            "Target creature gets -3/-0 until end of turn.\nCycling {2}",
            json!({"type_line": "Instant", "power": null, "toughness": null}),
            2,
            "{2}",
        ),
    ] {
        let keywords = if text.starts_with("Flying") {
            vec!["Flying", "Cycling"]
        } else {
            vec!["Cycling"]
        };
        let catalog = catalog(text, &keywords, &changes);
        let report = coverage(&catalog, catalog.cards[0].id);
        assert!(report.render_complete, "{:?}", report.reason);
        let found = report.shape.expect("all printed units decode");
        assert_eq!(
            found.abilities.last(),
            Some(&printed(
                index,
                UnitParameters::Cycling(CyclingShape {
                    cost: vec![cost.to_owned()],
                })
            ))
        );
    }
    for (text, keywords, expected) in [
        (
            "Flying\n{R}: This creature gets +1/+0 until end of turn.\nWhen this creature enters, you gain 2 life.",
            vec!["Flying"],
            vec![(2, "activated-pump"), (3, "enters-gain-life")],
        ),
        (
            "{B}: Regenerate this creature.\n{B}: This creature gets +1/+1 until end of turn.",
            vec![],
            vec![(1, "activated-regenerate"), (2, "activated-pump")],
        ),
        (
            "{W}, {T}: Tap target creature.\n{W}: This creature gets +0/+1 until end of turn.",
            vec![],
            vec![(1, "activated-tap-target"), (2, "activated-pump")],
        ),
        (
            "{R}: This creature gets +1/+0 until end of turn.\n{G}: This creature gets +0/+1 until end of turn.",
            vec![],
            vec![(1, "activated-pump"), (2, "activated-pump")],
        ),
        (
            "{T}: Add {G}.\n{T}: Add {W}.",
            vec![],
            vec![(1, "activated-tap-mana"), (2, "activated-tap-mana")],
        ),
    ] {
        let catalog = catalog(text, &keywords, &json!({}));
        let found = coverage(&catalog, catalog.cards[0].id);
        assert!(found.render_complete, "{text}: {:?}", found.reason);
        let units = found
            .shape
            .unwrap_or_else(|| panic!("{text}: {:?}", found.reason))
            .abilities
            .into_iter()
            .map(|unit| (unit.index, unit.shape))
            .collect::<Vec<_>>();
        assert_eq!(units, expected, "{text}");
    }
    // One ability outside every unit refuses the card and names that ability.
    let catalog = catalog(
        "Flying\n{R}: This creature gets +1/+0 until end of turn.\n{T}: Draw a card.",
        &["Flying"],
        &json!({}),
    );
    let found = coverage(&catalog, catalog.cards[0].id);
    assert!(found.shape.is_none());
    assert_eq!(
        found.reason.as_deref(),
        Some(
            "compiled behavior is outside the class template contract: printed ability 3 is no class unit"
        )
    );
}

#[test]
fn a_unit_serializes_as_the_generators_compiled_record() {
    let pump = printed(
        2,
        UnitParameters::ActivatedPump(ActivatedPumpShape {
            cost: vec!["{1}".to_owned(), "{R}".to_owned()],
            power: 1,
            toughness: -1,
            once_each_turn: true,
        }),
    );
    assert_eq!(
        serde_json::to_value(&pump).unwrap(),
        json!({"index": 2, "shape": "activated-pump",
               "parameters": {"cost": ["{1}", "{R}"], "power": 1, "toughness": -1, "once_each_turn": true}})
    );
    assert_eq!(
        serde_json::to_value(printed(
            1,
            UnitParameters::EntersTapped(EntersTappedShape {})
        ))
        .unwrap(),
        json!({"index": 1, "shape": "land-enters-tapped", "parameters": {}})
    );
    assert_eq!(
        serde_json::to_value(printed(
            3,
            UnitParameters::EntersGainLife(EntersGainLifeShape { amount: 4 })
        ))
        .unwrap(),
        json!({"index": 3, "shape": "enters-gain-life", "parameters": {"amount": 4}})
    );
    assert_eq!(
        serde_json::to_value(printed(
            2,
            UnitParameters::EntersDraw(EntersDrawShape { count: 1 })
        ))
        .unwrap(),
        json!({"index": 2, "shape": "enters-draw", "parameters": {"count": 1}})
    );
    assert_eq!(
        serde_json::to_value(printed(
            1,
            UnitParameters::EntersDamage(EntersDamageShape {
                amount: 2,
                recipient: "any_target"
            })
        ))
        .unwrap(),
        json!({"index": 1, "shape": "enters-damage",
               "parameters": {"amount": 2, "recipient": "any_target"}})
    );
}

#[test]
fn prowess_is_a_keyword_to_the_class_contract_not_a_unit() {
    // Monastery Swiftspear and seven other template-covered cards print prowess
    // as a typed trigger. The registry proves prowess as a keyword, so the
    // report must not ask the generator for a unit it has no shape for.
    let swiftspear = catalog(
        "Haste\nProwess (Whenever you cast a noncreature spell, this creature gets +1/+1 until end of turn.)",
        &["Haste", "Prowess"],
        &json!({}),
    );
    let found = coverage(&swiftspear, swiftspear.cards[0].id);
    assert!(found.render_complete, "{:?}", found.reason);
    let shape = found.shape.expect("a prowess creature's shape");
    assert_eq!(
        shape.keywords,
        vec!["Haste".to_owned(), "Prowess".to_owned()]
    );
    assert!(shape.abilities.is_empty(), "{:?}", shape.abilities);
    // Beside a printed unit the keyword still steps aside, and the unit keeps
    // its own display position.
    let composed = catalog(
        "Prowess\n{R}: This creature gets +1/+0 until end of turn.",
        &["Prowess"],
        &json!({}),
    );
    let shape = coverage(&composed, composed.cards[0].id).shape.unwrap();
    assert_eq!(shape.keywords, vec!["Prowess".to_owned()]);
    assert_eq!(
        shape.abilities,
        vec![printed(
            2,
            UnitParameters::ActivatedPump(ActivatedPumpShape {
                cost: vec!["{R}".to_owned()],
                power: 1,
                toughness: 0,
                once_each_turn: false,
            })
        )]
    );
}

#[test]
fn attack_requirement_shape_is_a_creature_unit_with_no_parameters() {
    // `This creature attacks each combat if able.` is the whole text of eight
    // pending creatures; its template rejects an attack that omits the subject.
    let alone = catalog(
        "This creature attacks each combat if able.",
        &[],
        &json!({}),
    );
    let found = coverage(&alone, alone.cards[0].id);
    assert!(found.render_complete, "{:?}", found.reason);
    let shape = found.shape.expect("a required attacker's shape");
    assert!(shape.keywords.is_empty());
    assert_eq!(
        shape.abilities,
        vec![printed(
            1,
            UnitParameters::AttacksEachCombat(AttacksEachCombatShape {})
        )]
    );
    assert_eq!(
        serde_json::to_value(&shape.abilities[0]).unwrap(),
        json!({"index": 1, "shape": "attacks-each-combat", "parameters": {}})
    );
    // Beside a keyword the requirement keeps its own display position.
    let composed = catalog(
        "Flying\nThis creature attacks each combat if able.",
        &["Flying"],
        &json!({}),
    );
    let shape = coverage(&composed, composed.cards[0].id).shape.unwrap();
    assert_eq!(shape.keywords, vec!["Flying".to_owned()]);
    assert_eq!(
        shape.abilities,
        vec![printed(
            2,
            UnitParameters::AttacksEachCombat(AttacksEachCombatShape {})
        )]
    );
    // Conditional restrictions stay outside this unconditional unit.
    let other = catalog(
        "This creature can't block creatures with power 2 or greater.",
        &[],
        &json!({}),
    );
    let found = coverage(&other, other.cards[0].id);
    assert!(found.shape.is_none(), "{:?}", found.shape);
}

#[test]
fn block_prohibition_shape_is_a_creature_unit_with_no_parameters() {
    cannot_block_shape_reports_intrinsic_restriction_and_compositions();
    // `This creature can't be blocked.` is the whole text of twelve pending
    // creatures; its template rejects a block of the subject.
    let alone = catalog("This creature can't be blocked.", &[], &json!({}));
    let found = coverage(&alone, alone.cards[0].id);
    assert!(found.render_complete, "{:?}", found.reason);
    let shape = found.shape.expect("an unblockable creature's shape");
    assert!(shape.keywords.is_empty());
    assert_eq!(
        shape.abilities,
        vec![printed(
            1,
            UnitParameters::CantBeBlocked(CantBeBlockedShape {})
        )]
    );
    assert_eq!(
        serde_json::to_value(&shape.abilities[0]).unwrap(),
        json!({"index": 1, "shape": "cant-be-blocked", "parameters": {}})
    );
    // A narrower prohibition is no unit.
    let walls = catalog("This creature can't be blocked by Walls.", &[], &json!({}));
    let found = coverage(&walls, walls.cards[0].id);
    assert!(found.shape.is_none(), "{:?}", found.shape);
}

fn cannot_block_shape_reports_intrinsic_restriction_and_compositions() {
    for (prefix, keywords, index) in [
        ("", vec![], 1),
        ("Flying\n", vec!["Flying"], 2),
        ("Haste\n", vec!["Haste"], 2),
    ] {
        let text = format!("{prefix}This creature can't block.");
        let catalog = catalog(&text, &keywords, &json!({}));
        let found = coverage(&catalog, catalog.cards[0].id);
        assert!(found.render_complete, "{text}: {:?}", found.reason);
        let shape = found.shape.expect("an intrinsically restricted blocker");
        assert_eq!(shape.keywords, keywords);
        assert_eq!(
            shape.abilities,
            vec![printed(index, UnitParameters::CantBlock(CantBlockShape {}))]
        );
        assert_eq!(
            serde_json::to_value(&shape.abilities[0]).unwrap(),
            json!({"index": index, "shape": "cant-block", "parameters": {}})
        );
        let ability = catalog
            .abilities
            .iter()
            .find(|ability| decode_cant_block(&catalog, ability))
            .unwrap();
        let mut altered = ability.clone();
        altered.active_zones.zones.clear();
        assert!(!decode_cant_block(&catalog, &altered));
        let mut altered = ability.clone();
        altered
            .programs
            .continuous
            .push(ability.programs.continuous[0]);
        assert!(!decode_cant_block(&catalog, &altered));
    }
    let narrower = catalog(
        "This creature can't block creatures with power 2 or greater.",
        &[],
        &json!({}),
    );
    assert!(coverage(&narrower, narrower.cards[0].id).shape.is_none());
}

fn tap_mana_any_color_reports_all_choices_and_refuses_other_costs_or_effects() {
    for (prefix, keywords, index) in [
        ("", vec![], 1),
        ("Flying\n", vec!["Flying"], 2),
        ("Deathtouch\n{T}: Add {C}.\n", vec!["Deathtouch"], 3),
    ] {
        let text = format!("{prefix}{{T}}: Add one mana of any color.");
        let catalog = catalog(&text, &keywords, &json!({}));
        let found = coverage(&catalog, catalog.cards[0].id);
        assert!(found.render_complete, "{text}: {:?}", found.reason);
        let shape = found.shape.expect("any-color shape");
        assert_eq!(
            shape.abilities.last().unwrap(),
            &printed(
                index,
                UnitParameters::ActivatedTapManaAnyColor(ActivatedTapManaAnyColorShape {})
            )
        );
        let ability = catalog
            .abilities
            .iter()
            .find(|ability| decode_activated_tap_mana_any_color(&catalog, ability).is_some())
            .unwrap();
        let mut paid = ability.clone();
        paid.activation.as_mut().unwrap().mana_cost = Some(catalog.faces[0].mana_cost);
        assert!(decode_activated_tap_mana_any_color(&catalog, &paid).is_none());
        let mut untapped = ability.clone();
        untapped.activation.as_mut().unwrap().taps_source = false;
        assert!(decode_activated_tap_mana_any_color(&catalog, &untapped).is_none());
        let mut tracked = ability.clone();
        tracked.activation.as_mut().unwrap().tracking =
            vizier_content_magic_compiler::ActivationTracking::OnceEachTurn;
        assert!(decode_activated_tap_mana_any_color(&catalog, &tracked).is_none());
        let mut extra = ability.clone();
        extra.programs.cost = ability.programs.resolution;
        assert!(decode_activated_tap_mana_any_color(&catalog, &extra).is_none());
    }
    let artifact = catalog(
        "{T}: Add one mana of any color.",
        &[],
        &json!({"type_line": "Artifact", "power": null, "toughness": null}),
    );
    assert!(matches!(
        only_unit(coverage(&artifact, artifact.cards[0].id).shape),
        Some(UnitParameters::ActivatedTapManaAnyColor(_))
    ));
    for text in [
        "{T}: Add {G} or {U}.",
        "{T}: Add {C}.",
        "{T}: Add two mana of any one color.",
        "{1}, {T}: Add one mana of any color.",
    ] {
        let catalog = catalog(text, &[], &json!({}));
        assert!(
            catalog
                .abilities
                .iter()
                .all(|ability| decode_activated_tap_mana_any_color(&catalog, ability).is_none()),
            "{text}"
        );
    }
}

fn painful_mana_land_reports_choices_damage_and_rejects_other_costs() {
    for (production, choices) in [
        ("{U} or {R}", vec!["{U}", "{R}"]),
        ("{G} or {W}", vec!["{G}", "{W}"]),
        (
            "one mana of any color",
            vec!["{W}", "{U}", "{B}", "{R}", "{G}"],
        ),
    ] {
        let text = format!(
            "This land enters tapped.\n{{T}}: Add {{C}}.\n{{T}}: Add {production}. This land deals 2 damage to you."
        );
        let catalog = catalog(
            &text,
            &[],
            &json!({"type_line": "Land", "power": null, "toughness": null, "mana_cost": ""}),
        );
        let found = coverage(&catalog, catalog.cards[0].id);
        let shape = found.shape.expect("all land units decoded");
        assert_eq!(
            shape.abilities[2],
            printed(
                3,
                UnitParameters::ActivatedTapManaDamage(ActivatedTapManaDamageShape {
                    choices: choices.into_iter().map(String::from).collect(),
                    amount: 2,
                })
            )
        );
        let ability = catalog.abilities.last().unwrap();
        for paid in [true, false] {
            let mut restricted = ability.clone();
            let activation = restricted.activation.as_mut().unwrap();
            if paid {
                activation.tracking =
                    vizier_content_magic_compiler::ActivationTracking::OnceEachTurn;
            } else {
                activation.taps_source = false;
            }
            assert!(tap_mana_damage_shape(&catalog, &restricted).is_none());
        }
    }
}
