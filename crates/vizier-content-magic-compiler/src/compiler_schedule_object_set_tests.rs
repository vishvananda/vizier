use super::*;
use crate::{DefinitionCatalog, PermanentType, ReminderPolicy, RulesTextRenderer};

fn seed() -> AbilityAst {
    static AST: std::sync::OnceLock<AbilityAst> = std::sync::OnceLock::new();
    AST.get_or_init(|| {
        let line = include_str!("../../../fixtures/cards/supported-playtest.jsonl")
            .lines()
            .find(|line| {
                serde_json::from_str::<serde_json::Value>(line).unwrap()["name"] == "Siren's Call"
            })
            .unwrap();
        crate::compile_oracle_fixture(line, &crate::default_ruleset().unwrap())
            .unwrap()
            .abilities[0]
            .ast
            .clone()
    })
    .clone()
}

fn compile(ast: AbilityAst) -> Result<crate::CompiledCard, Box<crate::CardCoverage>> {
    let source = serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000330",
        "name": "Generic Scheduled Selection", "layout": "normal", "type_line": "Instant",
    }))
    .unwrap();
    crate::compile_structured_card(
        source,
        &[crate::StructuredAbility {
            face_index: 0,
            ordinal: 0,
            ast,
        }],
        &crate::default_ruleset().unwrap(),
    )
}

fn catalog(ast: AbilityAst) -> DefinitionCatalog {
    let card = compile(ast).unwrap();
    let rules = crate::ruleset_for_cards(
        &crate::default_ruleset().unwrap(),
        std::slice::from_ref(&card),
    )
    .unwrap();
    crate::build_catalog(vec![card], &rules).unwrap()
}

fn render(catalog: &DefinitionCatalog) -> crate::RulesTextRenderReport {
    RulesTextRenderer::new(catalog, ReminderPolicy::None).render_card(catalog.cards[0].id)
}

fn spell(ast: &mut AbilityAst) -> &mut crate::SpellEffectSpec {
    let AbilityAst::SpellEffects(spell) = ast else {
        panic!("spell")
    };
    spell
}

#[test]
fn scheduled_object_sets_render_independent_selection_condition_timing_and_regeneration() {
    for (step, step_text) in [
        (vizier_rules::ScheduleStep::End, "end"),
        (vizier_rules::ScheduleStep::Draw, "draw"),
        (vizier_rules::ScheduleStep::EndOfCombat, "end of combat"),
    ] {
        for controller in [false, true] {
            for immediate in [false, true] {
                for variant in 0..4 {
                    for regeneration in [false, true] {
                        check_composition(
                            step,
                            step_text,
                            controller,
                            immediate,
                            variant,
                            regeneration,
                        );
                    }
                }
            }
        }
    }
}

fn check_composition(
    step: vizier_rules::ScheduleStep,
    step_text: &str,
    controller: bool,
    immediate: bool,
    variant: u8,
    regeneration: bool,
) {
    let mut ast = seed();
    let spell = spell(&mut ast);
    spell.casting_restriction = None;
    let EffectSpec::DestroyObjectSet {
        method: crate::ObjectSetDestruction::Scheduled(boundary),
        selector,
        conditions,
        regeneration_allowed,
    } = &mut spell.effects[1]
    else {
        panic!("scheduled set")
    };
    *boundary = if controller {
        ScheduleBoundaryKind::controller(step)
    } else {
        ScheduleBoundaryKind::any(step)
    };
    *regeneration_allowed = regeneration;
    let (selection, condition) = match variant {
        0 => (
            "non-Wall creatures that player controls",
            " that didn't attack this turn",
        ),
        1 => {
            selector.excluded_subtypes.clear();
            selector.required_subtypes.push("Wall".into());
            selector.nontoken = true;
            selector.controller = None;
            *conditions = vec![EffectCondition::ObjectAttackedThisTurn];
            ("nontoken Wall creatures", " that attacked this turn")
        }
        2 => {
            selector.excluded_subtypes.clear();
            selector.permanent_types.clear();
            selector.original_expansion = Some("ARN".parse().unwrap());
            conditions.clear();
            (
                "permanents that player controls with a name originally printed in the Arabian Nights expansion",
                "",
            )
        }
        3 => {
            selector.excluded_subtypes.clear();
            selector.permanent_types = vec![PermanentType::Artifact, PermanentType::Creature];
            selector.controller = None;
            conditions.clear();
            ("permanents that are artifacts or creatures", "")
        }
        _ => unreachable!(),
    };
    if !immediate {
        spell.effects.remove(0);
        spell.duration = None;
    }
    let catalog = catalog(ast);
    let report = render(&catalog);
    assert!(report.is_complete(), "{:?}", report.errors);
    let text = report.plain_text(&catalog).unwrap();
    let scope = if controller { "your" } else { "the" };
    assert!(
        text.contains(&format!(
            "At the beginning of {scope} next {step_text} step, destroy all {selection}{condition}."
        )),
        "{text}"
    );
    assert_eq!(
        text.contains("attack this turn if able"),
        immediate,
        "{text}"
    );
    assert_eq!(text.contains("Ignore this effect"), variant == 0, "{text}");
    assert_eq!(
        text.contains("They can't be regenerated"),
        !regeneration,
        "{text}"
    );
    assert_eq!(
        text.contains("Note the active player"),
        !immediate && matches!(variant, 0 | 2),
        "{text}"
    );
}

#[test]
fn scheduled_object_set_attack_duration_is_independent_of_cleanup_boundary() {
    for duration in [
        EffectDuration::UntilEndOfCombat,
        EffectDuration::UntilNextStep {
            player: vizier_rules::DurationPlayer::EffectController,
            step: vizier_rules::DurationStep::Upkeep,
        },
    ] {
        let mut ast = seed();
        let spell = spell(&mut ast);
        let EffectSpec::CreateRuleEffect {
            duration: rule_duration,
            ..
        } = &mut spell.effects[0]
        else {
            panic!("rule")
        };
        *rule_duration = duration.clone();
        spell.duration = Some(duration);
        let catalog = catalog(ast);
        let report = render(&catalog);
        assert!(report.is_complete(), "{:?}", report.errors);
        let text = report.plain_text(&catalog).unwrap();
        assert!(text.contains("attack if able until"), "{text}");
        assert!(text.contains("the next end step"), "{text}");
    }
}

#[test]
fn scheduled_object_set_compilation_rejects_erased_or_reordered_contracts() {
    for mutation in 0..5 {
        let mut ast = seed();
        let spell = spell(&mut ast);
        match mutation {
            0 => spell.effects.reverse(),
            1 => spell.effects.insert(0, spell.effects[0].clone()),
            2 => spell
                .targets
                .push(crate::ability_spec::one(crate::TargetSpecPredicate::Any)),
            3 => {
                let EffectSpec::DestroyObjectSet { selector, .. } = &mut spell.effects[1] else {
                    panic!("selector")
                };
                selector.region = vizier_rules::RegionKind::Graveyard;
            }
            4 => spell.duration = None,
            _ => unreachable!(),
        }
        assert!(compile(ast).is_err(), "erased contract {mutation}");
    }
}

#[test]
fn scheduled_object_set_rendering_rejects_unconsumed_ir_and_mismatched_metadata() {
    let original = catalog(seed());
    let primary = original
        .programs
        .iter()
        .position(|p| p.kind == ProgramKind::Resolution)
        .unwrap();
    let linked = original
        .programs
        .iter()
        .position(|p| p.kind == ProgramKind::TriggerResolution)
        .unwrap();
    for mutation in 0..9 {
        let mut changed = original.clone();
        match mutation {
            0 => changed.programs[primary].captures[0].kind = CaptureKind::SourceAtCreation,
            1 => changed.programs[linked].operations.insert(
                0,
                Operation::ConstInt {
                    out: Register::new(200, ValueType::Int),
                    value: 2,
                },
            ),
            2 => {
                let ability = changed
                    .abilities
                    .iter_mut()
                    .find(|a| a.kind == AbilityKind::Triggered)
                    .unwrap();
                ability.trigger.as_mut().unwrap().step = Some(TriggerStep::Draw);
            }
            3 => changed.programs[linked].parameters[0].value_type = ValueType::Object,
            4 => {
                for op in &mut changed.programs[linked].operations {
                    if let Operation::Select { maximum, .. } = op {
                        *maximum = 1;
                    }
                }
            }
            5 => {
                for op in &mut changed.programs[primary].operations {
                    if let Operation::ApplyAction { item_bound, .. } = op {
                        *item_bound = 2;
                    }
                }
            }
            6 => {
                for op in &mut changed.programs[linked].operations {
                    if let Operation::ForEach { operations, .. } = op {
                        operations.push(Operation::Return);
                    }
                }
            }
            7 => {
                for op in &mut changed.programs[linked].operations {
                    if let Operation::Select { inputs, .. } = op {
                        inputs.reverse();
                    }
                }
            }
            8 => changed.programs[primary]
                .operations
                .insert(0, Operation::Return),
            _ => unreachable!(),
        }
        assert!(
            !render(&changed).is_complete(),
            "unrepresented contract {mutation}"
        );
    }
}
