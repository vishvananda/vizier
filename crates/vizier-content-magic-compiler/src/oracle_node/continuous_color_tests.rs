//! Literal color contributions set none to five colors.
use super::*;
use oracle_ir_grammar::model::ir::ManaColor;

#[test]
fn mana_color_requires_the_production_result_and_set_mode() {
    let kind = Register::new(1, ValueType::Int);
    let mut scope = Scope {
        resolution: Resolution::Activated,
        produced_color: Some((7, kind)),
        mana_productions: 1,
        final_step: true,
        ..Scope::default()
    };
    let lower = |scope: &mut Scope, id, mode| {
        lower_change(
            &mut Lowering::default(),
            scope,
            &ir::Change::ColorOfMana {
                mana: ir::ResultId(id),
                mode,
            },
            Some(&ir::ObjectRef::Source),
        )
    };
    assert!(lower(&mut scope, 0, ir::ChangeMode::Set).is_err());
    assert!(lower(&mut scope, 7, ir::ChangeMode::Add).is_err());
    let change = lower(&mut scope, 7, ir::ChangeMode::Set).unwrap();
    assert_eq!(change.values, [kind]);
    assert_eq!(
        change.kind,
        Emission::Contribution(ContributionKind::SetColor)
    );
    scope.produced_color = None;
    assert!(lower(&mut scope, 7, ir::ChangeMode::Set).is_err());
}

#[test]
fn mana_color_links_the_resource_register_to_the_color_layer() {
    use crate::oracle_node::{CompilePath, tests::probe_source};
    let text = concat!(
        "{1}: Add one mana of any color. This creature becomes that color until end of turn. ",
        "Activate only once each turn."
    );
    let mut source = probe_source("Artifact Creature — Scarecrow", text);
    source.power = Some("1".to_owned());
    source.toughness = Some("3".to_owned());
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = &card.abilities[0];
    let activation = ability.spec.activation.as_ref().unwrap();
    assert!(activation.mana_ability);
    assert_eq!(activation.tracking, crate::ActivationTracking::OnceEachTurn);
    assert_eq!(activation.mana_kind_choices, crate::ManaColor::ALL);
    let [contribution] = ability.continuous_programs.as_slice() else {
        panic!("one continuous contribution")
    };
    let mut program = ability.program.clone();
    let tag = vizier_content_magic::mana_color_capture(&program, contribution).unwrap();
    let mut wrong = None;
    for operation in &mut program.operations {
        if let Operation::ConstInt { out, .. } = operation {
            wrong = Some(*out);
        }
        if let Operation::Capture { capture_tag, value } = operation
            && *capture_tag == tag
        {
            *value = wrong.unwrap();
        }
    }
    assert!(vizier_content_magic::mana_color_capture(&program, contribution).is_none());
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
}

#[test]
fn fixed_single_color_replacement_emits_the_typed_constant_contribution() {
    for (color, expected) in [
        (ManaColor::White, vizier_content_magic::ManaColor::White),
        (ManaColor::Blue, vizier_content_magic::ManaColor::Blue),
        (ManaColor::Black, vizier_content_magic::ManaColor::Black),
        (ManaColor::Red, vizier_content_magic::ManaColor::Red),
        (ManaColor::Green, vizier_content_magic::ManaColor::Green),
    ] {
        let change = ir::Change::Colors {
            mode: ir::ChangeMode::Set,
            colors: vec![color],
        };
        let lowered = lower_change(
            &mut Lowering::default(),
            &mut Scope {
                resolution: Resolution::Spell,
                ..Scope::default()
            },
            &change,
            None,
        )
        .unwrap();
        assert_eq!(
            lowered.kind,
            super::Emission::Contribution(ContributionKind::SetColorSet)
        );
        assert!(lowered.values.is_empty());
        assert_eq!(
            lowered.constants,
            Some(vec![i64::from(expected.runtime_bit())])
        );
    }
}

fn set_colors(
    resolution: Resolution,
    scope_bound: bool,
    colors: Vec<ManaColor>,
) -> Lowered<Change> {
    let mut scope = Scope {
        resolution,
        color_words_bound: scope_bound,
        ..Scope::default()
    };
    lower_change(
        &mut Lowering::default(),
        &mut scope,
        &ir::Change::Colors {
            mode: ir::ChangeMode::Set,
            colors,
        },
        None,
    )
}

#[test]
fn a_set_of_colors_emits_one_mask() {
    for (colors, mask) in [
        (vec![], 0),
        (vec![ManaColor::Blue, ManaColor::Red], 0b0_1010),
        (vec![ManaColor::Red, ManaColor::Blue], 0b0_1010),
        (
            vec![
                ManaColor::White,
                ManaColor::Blue,
                ManaColor::Black,
                ManaColor::Red,
                ManaColor::Green,
            ],
            0b1_1111,
        ),
    ] {
        let lowered = set_colors(Resolution::Spell, false, colors).unwrap();
        assert_eq!(lowered.constants, Some(vec![mask]));
    }
}

#[test]
fn activated_all_colors_replaces_the_set_without_color_word_snapshot() {
    let colors = vec![
        ManaColor::White,
        ManaColor::Blue,
        ManaColor::Black,
        ManaColor::Red,
        ManaColor::Green,
    ];
    let change = set_colors(Resolution::Activated, false, colors).unwrap();
    assert_eq!(
        change.kind,
        Emission::Contribution(ContributionKind::SetColorSet)
    );
    assert_eq!(change.constants, Some(vec![0b1_1111]));
    assert!(change.values.is_empty());
}

#[test]
fn an_added_color_is_its_own_contribution_and_colors_stay_literal() {
    // "In addition to its other colors" keeps them (rule 105.3).
    let add = |colors| {
        lower_change(
            &mut Lowering::default(),
            &mut Scope {
                resolution: Resolution::Spell,
                ..Scope::default()
            },
            &ir::Change::Colors {
                mode: ir::ChangeMode::Add,
                colors,
            },
            None,
        )
    };
    let added = add(vec![ManaColor::Blue]).unwrap();
    assert_eq!(
        added.kind,
        super::Emission::Contribution(ContributionKind::AddColorSet)
    );
    assert_eq!(added.constants, Some(vec![0b0_0010]));
    for colors in [vec![], vec![ManaColor::Colorless], vec![ManaColor::Chosen]] {
        assert!(add(colors).is_err());
    }
    for colors in [
        vec![ManaColor::Colorless],
        vec![ManaColor::Chosen],
        vec![ManaColor::Blue, ManaColor::Blue],
    ] {
        assert!(set_colors(Resolution::Spell, false, colors).is_err());
    }
}

#[test]
fn only_a_set_without_color_words_needs_no_text_snapshot() {
    let every = vec![
        ManaColor::White,
        ManaColor::Blue,
        ManaColor::Black,
        ManaColor::Red,
        ManaColor::Green,
    ];
    for resolution in [Resolution::Triggered, Resolution::Other] {
        assert!(set_colors(resolution, false, vec![]).is_ok());
        assert!(set_colors(resolution, false, every.clone()).is_ok());
        assert!(set_colors(resolution, false, vec![ManaColor::Blue, ManaColor::Red]).is_err());
    }
    // The engine holds one set of words for each ability.
    assert!(set_colors(Resolution::Activated, false, vec![ManaColor::Blue]).is_ok());
    assert!(set_colors(Resolution::Activated, true, vec![ManaColor::Blue]).is_err());
}

#[test]
fn only_the_triggered_ability_of_a_source_stores_color_words() {
    let change = ir::Change::Colors {
        mode: ir::ChangeMode::Set,
        colors: vec![ManaColor::Blue],
    };
    // A delayed or reflexive body has the resolution, and no own trigger.
    for (resolution, own_trigger) in [
        (Resolution::Triggered, true),
        (Resolution::Triggered, false),
        (Resolution::Other, false),
    ] {
        let mut scope = Scope {
            resolution,
            own_trigger,
            ..Scope::default()
        };
        let lowered = lower_change(&mut Lowering::default(), &mut scope, &change, None);
        assert_eq!(lowered.is_ok(), own_trigger, "{resolution:?}");
    }
}

#[test]
fn synthetic_color_spell_links_to_the_existing_set_color_operation() {
    use crate::oracle_node::CompilePath;
    let source = serde_json::from_str(r#"{"oracle_id":"00000000-0000-4000-8000-00000000cb31","name":"Color Witness","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Target creature becomes blue until end of turn."}"#).unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = grammar.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    let ability = &card.abilities[0];
    assert_eq!(ability.continuous_programs.len(), 1);
    assert_eq!(
        vizier_content_magic::decode_static_operation(&ability.continuous_programs[0]).unwrap(),
        vizier_content_magic::StaticOperation::SetColorSet(
            vizier_content_magic::ManaColor::Blue.runtime_bit()
        )
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn hedge_whisperer_binds_a_single_activation_color() {
    use crate::oracle_node::CompilePath;
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let source=serde_json::from_str(r#"{"oracle_id": "923b2a1b-d7b6-439d-9681-c7ba88165c31", "name": "Hedge Whisperer", "layout": "normal", "type_line": "Creature — Elf Druid Detective", "oracle_text": "You may choose not to untap this creature during your untap step.\n{3}{G}, {T}, Collect evidence 4: Target land you control becomes a 5/5 green Plant Boar creature with haste for as long as this creature remains tapped. It's still a land. Activate only as a sorcery. (To collect evidence 4, exile cards with total mana value 4 or greater from your graveyard.)", "mana_cost": "{G}", "keywords": ["Collect evidence"], "power": "0", "toughness": "3"}"#).unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    let colors = card
        .abilities
        .iter()
        .flat_map(|a| &a.continuous_programs)
        .filter_map(|program| {
            if let Ok(vizier_content_magic::StaticOperation::SetColorSet(mask)) =
                vizier_content_magic::decode_static_operation(program)
            {
                Some(mask)
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    assert_eq!(
        colors,
        [vizier_content_magic::ManaColor::Green.runtime_bit()]
    );
    crate::compile_catalog(
        &rules,
        vec![card],
        None,
        crate::CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap();
}
