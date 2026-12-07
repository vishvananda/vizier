use vizier_rules::{Program, ProgramKind, Ruleset, RulesetError};

use crate::{
    AbilityAst, EffectDuration, EffectRecipient, EffectSpec, GrantedKeyword, ManaColor,
    PermanentSelector, PermanentType,
};

#[path = "compiler_modal_entwine.rs"]
pub(crate) mod entwine;

#[path = "compiler_modal_escalate.rs"]
pub(crate) mod escalate;

#[path = "compiler_modal_one_or_both.rs"]
pub(crate) mod one_or_both;

#[path = "compiler_modal_spree.rs"]
mod spree;
pub(super) use spree::remove_lowered_keyword as remove_lowered_spree_keyword;

pub type CompiledMode = vizier_content_text::CompiledMode<crate::TargetSpec, Program>;

pub(super) fn lower_modes(
    spec: &crate::AbilitySpec,
    ruleset: &Ruleset,
) -> Result<Vec<CompiledMode>, RulesetError> {
    let Some(choice) = &spec.mode_choice else {
        return Ok(Vec::new());
    };
    let mut modes = vizier_content_text::mode::lower_modes(&choice.modes, |mode| {
        let mut mode_spec = spec.clone();
        mode_spec.targets.clone_from(&mode.targets);
        mode_spec.effects.clone_from(&mode.effects);
        mode_spec.duration.clone_from(&mode.duration);
        mode_spec.mode_choice = None;
        // A malformed keyword pair is not a single effect and must be rejected
        // before the single-effect fallback in lower_spec.
        if matches!(
            mode_spec.effects.as_slice(),
            [
                EffectSpec::GrantKeyword { .. },
                EffectSpec::GrantKeyword { .. }
            ]
        ) && crate::compiler_continuous_effect::paired_keyword_resolution(&mode_spec).is_none()
        {
            return Err(RulesetError::InvalidSemantic);
        }
        let mut program = crate::compiler_selected_library::lower_mode(&mode_spec)
            .unwrap_or_else(|| crate::compiler::lower_spec(&mode_spec));
        if mode_spec.kind == crate::AbilityKind::Triggered {
            program.kind = ProgramKind::TriggerResolution;
        }
        let mode_ruleset = crate::compiler::cardpack_ruleset(ruleset, &program)?;
        let verification = mode_ruleset.verify(&program)?;
        Ok(vizier_content_text::mode::LoweredMode {
            targets: mode.targets.clone(),
            program,
            verification,
        })
    })
    .map_err(|error| match error {
        vizier_content_text::mode::ModeLoweringError::ModeCount => RulesetError::InvalidSemantic,
        vizier_content_text::mode::ModeLoweringError::Body(error) => error,
    })?;
    for (compiled, mode) in modes.iter_mut().zip(&choice.modes) {
        let mut local = spec.clone();
        local.targets.clone_from(&mode.targets);
        local.effects.clone_from(&mode.effects);
        local.duration.clone_from(&mode.duration);
        local.mode_choice = None;
        compiled.continuous_programs = crate::compiler_continuous_effect::contributions(&local);
        for program in &compiled.continuous_programs {
            ruleset.verify(program)?;
        }
    }
    // Runtime finds a mode's continuous programs by its resolution program.
    // A shared target-only resolution cannot identify two different payloads.
    for (index, mode) in modes.iter().enumerate() {
        let paired = matches!(
            choice.modes[index].effects.as_slice(),
            [
                EffectSpec::GrantKeyword {
                    recipient: EffectRecipient::Target,
                    ..
                },
                EffectSpec::GrantKeyword {
                    recipient: EffectRecipient::Target,
                    ..
                },
            ]
        );
        if paired
            && modes.iter().enumerate().any(|(other_index, other)| {
                other_index != index
                    && mode.program == other.program
                    && mode.continuous_programs != other.continuous_programs
            })
        {
            return Err(RulesetError::InvalidSemantic);
        }
    }
    Ok(modes)
}

pub(super) fn source_clauses(text: &str) -> Vec<(usize, &str)> {
    use vizier_content_text::{Continuation, JoinRule, LinePattern};
    const JOINS: &[JoinRule<'_>] = &[
        JoinRule {
            heads: &[
                LinePattern::Exact("Spree"),
                LinePattern::Exact("Spree (Choose one or more additional costs.)"),
            ],
            continuation: Continuation::While(LinePattern::Prefix("+ ")),
        },
        JoinRule {
            heads: &[
                LinePattern::Prefix("Escalate "),
                LinePattern::Prefix("Escalate—"),
            ],
            continuation: Continuation::NextThenWhile(
                LinePattern::Prefix("Choose "),
                LinePattern::Prefix("• "),
            ),
        },
        JoinRule {
            heads: &[LinePattern::Prefix("Strive — ")],
            continuation: Continuation::Next(LinePattern::Any),
        },
        JoinRule {
            heads: &[LinePattern::Any],
            continuation: Continuation::Next(LinePattern::PrefixContaining(
                "Addendum — ",
                "If you cast this spell during your main phase, ",
            )),
        },
        JoinRule {
            heads: &[LinePattern::Any],
            continuation: Continuation::Next(LinePattern::PrefixContaining(
                "Ferocious — ",
                " instead if ",
            )),
        },
        JoinRule {
            heads: &[LinePattern::Exact("Counter target spell.")],
            continuation: Continuation::Next(LinePattern::Prefix("Amass ")),
        },
        JoinRule {
            heads: &[
                LinePattern::Prefix("Choose one. If "),
                LinePattern::Suffix("Choose two —"),
                LinePattern::Suffix("Choose three —"),
                LinePattern::Prefix("Choose three."),
                LinePattern::Suffix("choose three —"),
                LinePattern::Suffix("choose two —"),
                LinePattern::Suffix("Choose one —"),
                LinePattern::Suffix("choose one —"),
                LinePattern::Suffix("Choose one or both —"),
                LinePattern::Suffix("choose one or both —"),
                LinePattern::Suffix("Choose one or more —"),
                LinePattern::Suffix("choose one or more —"),
            ],
            continuation: Continuation::WhileThenOptional(
                LinePattern::Prefix("• "),
                LinePattern::Prefix("Entwine"),
            ),
        },
        JoinRule {
            heads: &[
                LinePattern::Prefix("As an additional cost to cast this spell,"),
                LinePattern::Prefix("You may cast this spell as though it had flash if you pay "),
                LinePattern::Prefix(
                    "You may cast this spell as though it had flash if you behold ",
                ),
            ],
            continuation: Continuation::Next(LinePattern::Any),
        },
    ];
    vizier_content_text::source_clauses(text, JOINS)
        .into_iter()
        .flat_map(|(start, clause)| {
            if let Some((lead, rest)) = crate::compiler_chosen_player::split_tapped_entry(clause) {
                vec![(start, lead), (start + lead.len() + 1, rest)]
            } else if let Some((lead, rest)) = clause.split_once('\n')
                && crate::compiler_paid_flash::printed_additional_mana(lead).is_some()
                && crate::compiler_keywords::supported_source_keyword(rest)
            {
                vec![(start, lead), (start + lead.len() + 1, rest)]
            } else {
                vec![(start, clause)]
            }
        })
        .collect()
}

pub(crate) fn activated_modal(
    activation: crate::ActivationSpec,
    additional_costs: Vec<crate::AdditionalCostSpec>,
    spell: AbilityAst,
    syntax: &'static str,
    mechanic: &'static str,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    let AbilityAst::SpellEffects(spell) = spell else {
        return None;
    };
    Some((
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs,
            targets: spell.targets,
            mode_choice: spell.mode_choice,
            effects: spell.effects,
            duration: spell.duration,
        },
        if syntax == "modal.life_gain_or_prevent_damage" {
            "activated.modal.life_gain_or_prevent_damage"
        } else {
            syntax
        },
        mechanic,
    ))
}

pub(crate) fn destroy_all_or_without_color(
    permanent_type: PermanentType,
    excluded_color: ManaColor,
) -> (AbilityAst, &'static str, &'static str) {
    let destroy_all = EffectSpec::DestroyAll {
        selector: PermanentSelector::CardTypes(vec![permanent_type]),
        regeneration_allowed: true,
    };
    let destroy_without_color = EffectSpec::DestroyAll {
        selector: PermanentSelector::CardTypesWithoutColor(vec![permanent_type], excluded_color),
        regeneration_allowed: true,
    };
    let mut spell = crate::ability_spec::spell_effects_spec(Vec::new(), vec![destroy_all.clone()]);
    spell.mode_choice = Some(crate::ModeChoiceSpec {
        allow_repetition: false,
        extension: crate::ModeChoiceExtension {
            choose_on_resolution: true,
            ..Default::default()
        },
        minimum: 1,
        maximum: 1,
        modes: vec![
            crate::ModeSpec {
                targets: Vec::new(),
                effects: vec![destroy_all],
                duration: None,
            },
            crate::ModeSpec {
                targets: Vec::new(),
                effects: vec![destroy_without_color],
                duration: None,
            },
        ],
    });
    (
        AbilityAst::SpellEffects(spell),
        "modal.destroy_all_or_without_color",
        "zone.destroy_all_or_noncolor",
    )
}

pub(crate) fn haste_untap_and_upkeep_draw(
    draw: EffectSpec,
) -> (AbilityAst, &'static str, &'static str) {
    let mut granted_activation = crate::ability_spec::ordinary_activation(
        crate::ManaCostExpr {
            symbols: Vec::new(),
        },
        false,
    );
    granted_activation.tracking = crate::ActivationTracking::OnceEachTurn;
    let granted = crate::ability_spec::activated_effects(
        granted_activation,
        Vec::new(),
        vec![EffectSpec::SetTapped {
            tapped: false,
            recipient: EffectRecipient::Source,
        }],
        None,
    );
    let AbilityAst::SpellEffects(spell) = crate::ability_spec::spell_effects(
        vec![crate::ability_spec::one(
            crate::TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature]),
        )],
        vec![
            EffectSpec::GrantKeyword {
                keyword: GrantedKeyword::Haste,
                recipient: EffectRecipient::Target,
            },
            EffectSpec::GiveAbility {
                granted_ability_ordinal: 0,
                recipient: EffectRecipient::Target,
                granted: Box::new(granted),
                granted_syntax: "activated.granted_untap_once_each_turn",
                granted_mechanic: "permanent.granted_untap_activation_limit",
            },
            draw,
        ],
        Some(EffectDuration::UntilEndOfTurn),
    ) else {
        unreachable!("spell_effects constructs spell AST")
    };
    (
        AbilityAst::SpellEffects(spell),
        "spell.grant_haste_and_untap_and_delayed_draw",
        "continuous.grant_haste_and_untap_and_schedule_draw",
    )
}

#[cfg(test)]
pub(crate) fn compile_test_modal(
    oracle: &str,
    keywords: &[&str],
) -> Result<crate::CompiledCard, Box<crate::CardCoverage>> {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-0000000070da",
        "name": "Generic Modal Spell", "layout": "normal",
        "type_line": "Instant", "mana_cost": "{U}", "oracle_text": oracle, "keywords": keywords,
    })
    .to_string();
    crate::compile_oracle_fixture(&source, &crate::default_ruleset().unwrap())
}

#[cfg(test)]
mod tests {
    use crate::{TargetSpecPredicate, default_ruleset};

    #[test]
    fn healing_salve_lowers_each_mode_to_its_own_targets_and_program() {
        super::escalate::tests::printed_costs_and_cardinality_reject_near_misses();
        super::escalate::tests::catalog_roundtrip_and_source_blind_rendering_commit_the_cost();
        super::escalate::tests::exemplar_modes_compile_and_render_without_source_text();
        super::spree::tests::recognizes_costed_modes_and_refuses_near_misses();
        super::spree::tests::catalog_roundtrip_renders_costs_and_modes_from_typed_ir();
        super::entwine::tests::entwine_costs_and_modal_cardinality_reject_near_misses();
        super::entwine::tests::entwine_catalog_roundtrip_renders_typed_cost_and_all_exemplar_effects();
        let ruleset = default_ruleset().expect("ruleset");
        let compiled = crate::compile_oracle_fixture(
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000141","name":"Healing Salve","layout":"normal","mana_cost":"{W}","type_line":"Instant","oracle_text":"Choose one —\n• Target player gains 3 life.\n• Prevent the next 3 damage that would be dealt to any target this turn."}"#,
            &ruleset,
        )
        .expect("Healing Salve");
        let ability = &compiled.abilities[0];

        assert_eq!(ability.modes.len(), 2);
        assert!(matches!(
            ability.modes[0].targets[0].predicate,
            TargetSpecPredicate::Player
        ));
        assert!(matches!(
            ability.modes[1].targets[0].predicate,
            TargetSpecPredicate::Any
        ));
        assert_ne!(ability.modes[0].program, ability.modes[1].program);
    }
    #[cfg(feature = "oracle-grammar")]
    #[test]
    fn printed_ferocification_combat_modes_group_keywords_without_panicking() {
        use vizier_rules::{ActionKind, CaptureKind, ContributionKind, Operation, ProgramKind};
        let text = "At the beginning of combat on your turn, choose one —\n• Target creature you control gets +2/+0 until end of turn.\n• Target creature you control gains menace and haste until end of turn.";
        let source = serde_json::json!({
            "oracle_id": "814e06c0-9b61-4a64-8c67-73a8eb00a768",
            "name": "Ferocification", "layout": "normal", "mana_cost": "{2}{R}",
            "type_line": "Enchantment", "oracle_text": text,
        })
        .to_string();
        let rules = default_ruleset().unwrap();
        let compiled =
            crate::compile_oracle_fixture(&source, &rules).expect("printed combat modes");
        let ability = &compiled.abilities[0];
        let modes = &ability.modes;
        assert_eq!(modes.len(), 2);
        assert_eq!(modes[0].program.kind, ProgramKind::TriggerResolution);
        assert_eq!(modes[1].program.kind, ProgramKind::TriggerResolution);
        assert_ne!(
            modes[0].program, modes[1].program,
            "mode programs retain distinct effects"
        );
        assert_eq!(modes[1].continuous_programs.len(), 2);
        let [capture] = modes[1].program.captures.as_slice() else {
            panic!("one locked target capture");
        };
        assert_eq!(capture.kind, CaptureKind::LockedTarget);
        for contribution in &modes[1].continuous_programs {
            assert_eq!(
                contribution.captures.as_slice(),
                std::slice::from_ref(capture)
            );
            assert!(contribution.operations.iter().any(|op| matches!(
                op,
                Operation::EmitContribution {
                    kind: ContributionKind::GrantKeyword,
                    ..
                }
            )));
        }
        assert_eq!(
            modes[1]
                .program
                .operations
                .iter()
                .filter(|op| matches!(
                    op,
                    Operation::ApplyAction {
                        kind: ActionKind::CreateContinuousEffect,
                        ..
                    }
                ))
                .count(),
            1,
            "one locked target and one shared-duration effect"
        );
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
        let artifact = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let pack = crate::load_cardpack(&artifact).unwrap();
        let rendered = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&pack.catalog).unwrap(), text);

        let mut malformed = ability.spec.clone();
        let pair = &mut malformed.mode_choice.as_mut().unwrap().modes[1].effects;
        if let crate::EffectSpec::GrantKeyword { recipient, .. } = &mut pair[1] {
            *recipient = crate::EffectRecipient::Source;
        } else {
            panic!("second mode keyword");
        }
        assert!(
            super::lower_modes(&malformed, &rules).is_err(),
            "malformed pair is a structured refusal"
        );
    }
}
