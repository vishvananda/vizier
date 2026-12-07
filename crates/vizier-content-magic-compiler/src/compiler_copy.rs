use crate::semantic_tag::objects::{
    EFFECT_BECOME_COPY_TARGET_CREATURE, EFFECT_COPY_TARGET_SPELL, EFFECT_ENTERS_AS_COPY,
};
use crate::{AbilityAst, EffectSpec, ManaColor, ManaCostExpr, PermanentType};
use vizier_core::CanonicalHasher;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};

pub(super) fn enters_as_copy_with_upkeep_recopy() -> [(AbilityAst, &'static str, &'static str); 2] {
    [
        (
            crate::ability_spec::static_effect_ast(EffectSpec::EntersAsCopy {
                permanent_type: PermanentType::Creature,
                add_card_type: None,
                copy_colors: false,
                retain_companion_ability: true,
            }),
            "replacement.enters_as_copy_except_color_with_retained_recopy",
            "copy.enter_as_copy_with_exceptions",
        ),
        (
            upkeep_recopy_ast(),
            "trigger.upkeep_become_copy_except_color_with_retained_recopy",
            "copy.upkeep_recopy_with_exceptions",
        ),
    ]
}

/// The quoted trigger is granted by the copy exception and is not intrinsic.
pub(super) fn entry_link(syntax: &str, group: usize) -> Option<crate::AbilityLink> {
    let role = match syntax {
        "replacement.enters_as_copy_except_color_with_retained_recopy" => {
            crate::AbilityLinkRole::LinkedReference
        }
        "trigger.upkeep_become_copy_except_color_with_retained_recopy" => {
            crate::AbilityLinkRole::Pair
        }
        _ => return None,
    };
    Some(crate::AbilityLink {
        group: u32::try_from(group).ok()?,
        role,
    })
}

fn upkeep_recopy_ast() -> AbilityAst {
    AbilityAst::TriggeredEffects {
        trigger: Box::new(crate::TriggerSpec {
            event: crate::TriggerEventKind::StepOrPhase,
            step: Some(crate::TriggerStep::Upkeep),
            source_tap_condition: crate::SourceTapCondition::Any,
            additional_events: Vec::new(),
            activation_cost_filter: crate::TriggerActivationCostFilter::Any,
            activation_kind_filter: crate::TriggerActivationKindFilter::Any,
            observation_condition: None,
            intervening_condition: None,
            from_zone: None,
            to_zone: None,
            zone_change_reason: crate::ZoneChangeReasonFilter::Any,
            object_filter: None,
            controller_scope: crate::TriggerControllerScope::SourceController,
            exclude_source: false,
            subject: crate::TriggerSubject::Any,
            resolution_payment: None,
            resolution_sacrifice: None,
        }),
        active_zones: vec![crate::AbilityZone::Battlefield],
        targets: vec![crate::ability_spec::one(
            crate::TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature]),
        )],
        mode_choice: None,
        effects: vec![EffectSpec::BecomeCopyTargetCreature],
        duration: None,
    }
}

pub(super) fn redirect_single_target_spell() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::spell_effects(
            vec![crate::ability_spec::one(
                crate::TargetSpecPredicate::SpellWithSingleTarget,
            )],
            vec![crate::EffectSpec::RedirectTarget],
            None,
        ),
        "spell.change_target_single_target_spell",
        "target.change_single_target_spell",
    )
}

pub(super) fn copy_instant_or_sorcery_in_red() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::spell_effects(
            vec![crate::ability_spec::one(
                crate::TargetSpecPredicate::SpellCardTypes(vec![
                    "Instant".to_owned(),
                    "Sorcery".to_owned(),
                ]),
            )],
            vec![EffectSpec::CopyTargetSpell(crate::SpellCopySpec::Target {
                replacement_colors: Some(vec![ManaColor::Red]),
            })],
            None,
        ),
        "spell.copy_target_instant_or_sorcery",
        "copy.spell_with_target_replacement",
    )
}

pub(super) fn enters_as_copy(
    permanent_type: PermanentType,
    add_card_type: Option<PermanentType>,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::EntersAsCopy {
            permanent_type,
            add_card_type,
            copy_colors: true,
            retain_companion_ability: false,
        }),
        "replacement.enters_as_copy",
        "copy.enter_as_copy",
    )
}

pub(crate) fn conditional_player_retarget() -> (AbilityAst, &'static str, &'static str) {
    let mana_cost = ManaCostExpr {
        symbols: vec![crate::ManaSymbol::Variable],
    };
    (
        crate::ability_spec::activated_effects(
            crate::ability_spec::ordinary_activation(mana_cost, true),
            vec![crate::ability_spec::one(
                crate::TargetSpecPredicate::SpellWithSingleTargetAtChosenXHalfManaValue,
            )],
            vec![EffectSpec::RedirectTarget],
            None,
        ),
        "activated.change_target_single_target_spell_to_player",
        "target.change_single_target_spell_to_player",
    )
}

pub(super) fn lower_entry_copy(
    permanent_type: PermanentType,
    add_card_type: Option<PermanentType>,
    copy_colors: bool,
    retain_companion_ability: bool,
) -> Program {
    let permanent_type_register = Register::new(0, ValueType::Int);
    let add_card_type_register = Register::new(1, ValueType::Int);
    let copy_colors_register = Register::new(2, ValueType::Bool);
    let retain_ability_register = Register::new(3, ValueType::Bool);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Replacement,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: copy_capabilities(ActionKind::ChooseEntryCopy),
        operations: vec![
            Operation::ConstInt {
                out: permanent_type_register,
                value: i64::from(permanent_type.runtime_bit()),
            },
            Operation::ConstInt {
                out: add_card_type_register,
                value: add_card_type.map_or(0, |value| i64::from(value.runtime_bit())),
            },
            Operation::ConstBool {
                out: copy_colors_register,
                value: copy_colors,
            },
            Operation::ConstBool {
                out: retain_ability_register,
                value: retain_companion_ability,
            },
            Operation::ApplyAction {
                kind: ActionKind::ChooseEntryCopy,
                inputs: vec![
                    permanent_type_register,
                    add_card_type_register,
                    copy_colors_register,
                    retain_ability_register,
                ],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

pub(super) fn lower_target_spell(replacement_colors: Option<&[ManaColor]>) -> Program {
    let target = Register::new(0, ValueType::Target);
    let replace_colors = Register::new(1, ValueType::Bool);
    let colors = Register::new(2, ValueType::Int);
    let may_choose_new_targets = Register::new(3, ValueType::Bool);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities: copy_capabilities(ActionKind::CopyTargetSpell),
        operations: vec![
            Operation::ConstBool {
                out: replace_colors,
                value: replacement_colors.is_some(),
            },
            Operation::ConstInt {
                out: colors,
                value: i64::from(
                    replacement_colors
                        .unwrap_or_default()
                        .iter()
                        .fold(0_u8, |bits, color| bits | color.runtime_bit()),
                ),
            },
            Operation::ConstBool {
                out: may_choose_new_targets,
                value: true,
            },
            Operation::ApplyAction {
                kind: ActionKind::CopyTargetSpell,
                inputs: vec![target, replace_colors, colors, may_choose_new_targets],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

pub(super) fn lower_target_reassignment() -> Program {
    let target = Register::new(0, ValueType::Target);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities: target_reassignment_capabilities(),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::ReassignSpellTarget,
                inputs: vec![target],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

pub(super) fn lower_upkeep_recopy() -> Program {
    let target = Register::new(0, ValueType::Target);
    let copy_colors = Register::new(1, ValueType::Bool);
    let retain_source_ability = Register::new(2, ValueType::Bool);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities: copy_capabilities(ActionKind::MayBecomeCopyOfTarget),
        operations: vec![
            Operation::ConstBool {
                out: copy_colors,
                value: false,
            },
            Operation::ConstBool {
                out: retain_source_ability,
                value: true,
            },
            Operation::ApplyAction {
                kind: ActionKind::MayBecomeCopyOfTarget,
                inputs: vec![target, copy_colors, retain_source_ability],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

fn copy_capabilities(kind: ActionKind) -> std::collections::BTreeSet<Capability> {
    std::collections::BTreeSet::from([
        Capability::CandidateSelection,
        Capability::PlayerDecision,
        Capability::CoreAction(kind),
    ])
}

fn target_reassignment_capabilities() -> std::collections::BTreeSet<Capability> {
    let mut capabilities = copy_capabilities(ActionKind::ReassignSpellTarget);
    capabilities.insert(Capability::TargetValidation);
    capabilities
}

pub(super) fn hash_effect(hash: &mut CanonicalHasher, effect: &EffectSpec) -> bool {
    match effect {
        EffectSpec::EntersAsCopy {
            permanent_type,
            add_card_type,
            copy_colors,
            retain_companion_ability,
        } => {
            hash.tag(EFFECT_ENTERS_AS_COPY);
            hash.u32(u32::from(permanent_type.runtime_bit()));
            hash.bool(add_card_type.is_some());
            if let Some(add_card_type) = add_card_type {
                hash.u32(u32::from(add_card_type.runtime_bit()));
            }
            hash.bool(*copy_colors);
            hash.bool(*retain_companion_ability);
        }
        EffectSpec::CopyTargetSpell(crate::SpellCopySpec::Target { replacement_colors }) => {
            if replacement_colors.as_deref() == Some(&[ManaColor::Red]) {
                // Preserve the established Fork encoding.
                hash.tag(EFFECT_COPY_TARGET_SPELL);
            } else {
                crate::semantic_tag::hash_extended_tag(
                    hash,
                    crate::semantic_tag::objects::EFFECT_COPY_TARGET_SPELL_WITH_COLORS,
                );
                hash.bool(replacement_colors.is_some());
                let colors = replacement_colors.as_deref().unwrap_or_default();
                hash.bytes(
                    &colors
                        .iter()
                        .map(|color| color.runtime_bit())
                        .collect::<Vec<_>>(),
                );
            }
        }
        EffectSpec::RedirectTarget => hash.tag(crate::semantic_tag::objects::EFFECT_CHANGE_TARGET),
        EffectSpec::BecomeCopyTargetCreature => hash.tag(EFFECT_BECOME_COPY_TARGET_CREATURE),
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        CoverageStatus, ReminderPolicy, RulesTextRenderer, StaticOperation, TargetSpecPredicate,
        audit_oracle_fixtures, build_catalog, compile_oracle_fixture, decode_static_operation,
        default_ruleset, ruleset_for_cards,
    };
    use vizier_rules::Operation;

    #[test]
    fn copy_clauses_compile_without_card_identity_dispatch() {
        crate::compiler_activated::assert_target_copy_contract();
        let ruleset = default_ruleset().expect("ruleset");
        let entry_source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000184",
            "name": "Generic Copy Entry",
            "layout": "normal",
            "mana_cost": "{2}{U}",
            "type_line": "Enchantment",
            "oracle_text": "You may have this enchantment enter as a copy of any artifact on the battlefield, except it's an enchantment in addition to its other types."
        })
        .to_string();
        let entry = compile_oracle_fixture(&entry_source, &ruleset).expect("generic copy entry");
        assert!(matches!(
            entry.abilities[0].ast,
            AbilityAst::StaticEffects { ref effects, .. }
                if matches!(effects.as_slice(), [EffectSpec::EntersAsCopy {
                    permanent_type: PermanentType::Artifact,
                    add_card_type: Some(PermanentType::Enchantment),
                    copy_colors: true,
                    retain_companion_ability: false,
                }])
        ));

        let spell_source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000185",
            "name": "Generic Spell Copy",
            "layout": "normal",
            "mana_cost": "{U}{U}",
            "type_line": "Instant",
            "oracle_text": "Copy target instant or sorcery spell, except that the copy is red. You may choose new targets for the copy."
        })
        .to_string();
        let spell = compile_oracle_fixture(&spell_source, &ruleset).expect("generic spell copy");
        assert!(matches!(
            &spell.abilities[0].ast,
            AbilityAst::SpellEffects(spec)
                if spec.effects == [crate::EffectSpec::CopyTargetSpell(crate::SpellCopySpec::Target { replacement_colors: Some(vec![ManaColor::Red]) })]
        ));

        let composite_source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000186",
            "name": "Generic Recopy Creature",
            "layout": "normal",
            "mana_cost": "{3}{U}{U}",
            "type_line": "Creature — Shapeshifter",
            "oracle_text": "You may have this creature enter as a copy of any creature on the battlefield, except it doesn't copy that creature's color and it has \"At the beginning of your upkeep, you may have this creature become a copy of target creature, except it doesn't copy that creature's color and it has this ability.\"",
            "power": "0",
            "toughness": "0"
        })
        .to_string();
        let composite =
            compile_oracle_fixture(&composite_source, &ruleset).expect("generic recopy creature");
        assert!(matches!(
            composite.abilities.as_slice(),
            [
                crate::CompiledAbility {
                    ast: AbilityAst::StaticEffects { effects: entry_effects, .. },
                    ..
                },
                crate::CompiledAbility {
                    ast: AbilityAst::TriggeredEffects { targets, effects, .. },
                    ..
                }
            ] if matches!(entry_effects.as_slice(), [EffectSpec::EntersAsCopy {
                permanent_type: PermanentType::Creature,
                add_card_type: None,
                copy_colors: false,
                retain_companion_ability: true,
            }]) && matches!(targets.as_slice(), [crate::TargetSpec {
                predicate: crate::TargetSpecPredicate::PermanentTypes(permanent_types),
                ..
            }] if permanent_types == &[PermanentType::Creature])
                && matches!(effects.as_slice(), [EffectSpec::BecomeCopyTargetCreature])
        ));
        target_reassignment_compiles_renders_and_rejects_near_miss_text();
    }

    #[test]
    fn clone_and_copy_artifact_compile_as_entry_replacements() {
        let ruleset = default_ruleset().expect("ruleset");
        for (source, expected) in [
            (
                r#"{"oracle_id":"42226b87-0746-4ebf-9fd0-108d508462af","name":"Clone","layout":"normal","mana_cost":"{3}{U}","type_line":"Creature — Shapeshifter","oracle_text":"You may have this creature enter as a copy of any creature on the battlefield.","power":"0","toughness":"0"}"#,
                StaticOperation::EntersAsCopy {
                    permanent_type: PermanentType::Creature,
                    add_card_type: None,
                    copy_colors: true,
                    retain_companion_ability: false,
                },
            ),
            (
                r#"{"oracle_id":"80bc56a9-40e0-48da-ae86-190e39c8a4a3","name":"Copy Artifact","layout":"normal","mana_cost":"{1}{U}","type_line":"Enchantment","oracle_text":"You may have this enchantment enter as a copy of any artifact on the battlefield, except it's an enchantment in addition to its other types."}"#,
                StaticOperation::EntersAsCopy {
                    permanent_type: PermanentType::Artifact,
                    add_card_type: Some(PermanentType::Enchantment),
                    copy_colors: true,
                    retain_companion_ability: false,
                },
            ),
        ] {
            let compiled = compile_oracle_fixture(source, &ruleset).expect("copy card compiles");
            let program = &compiled.abilities[0].program;
            assert_eq!(decode_static_operation(program), Ok(expected));
        }
    }

    #[test]
    fn fork_compiles_to_a_typed_spell_copy_operation() {
        let compiled = compile_oracle_fixture(
            r#"{"oracle_id":"50c53ae0-51ba-4046-ac74-87c65e688032","name":"Fork","layout":"normal","mana_cost":"{R}{R}","type_line":"Instant","oracle_text":"Copy target instant or sorcery spell, except that the copy is red. You may choose new targets for the copy."}"#,
            &default_ruleset().expect("ruleset"),
        )
        .expect("Fork compiles");
        let ability = &compiled.abilities[0];
        assert!(matches!(
            &ability.spec.targets[0].predicate,
            TargetSpecPredicate::SpellCardTypes(card_types)
                if card_types == &["Instant", "Sorcery"]
        ));
        assert!(ability.program.operations.iter().any(|operation| matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::CopyTargetSpell,
                ..
            }
        )));
    }

    fn target_reassignment_compiles_renders_and_rejects_near_miss_text() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000187","name":"Generic Target Redirect","layout":"normal","mana_cost":"{3}{U}","type_line":"Instant","oracle_text":"Change the target of target spell with a single target."}"#;
        let ruleset = default_ruleset().expect("ruleset");
        let compiled = compile_oracle_fixture(source, &ruleset).expect("target reassignment");
        let ability = &compiled.abilities[0];
        assert!(matches!(
            &ability.spec.targets[0].predicate,
            TargetSpecPredicate::SpellWithSingleTarget
        ));
        assert_eq!(ability.spec.effects, [EffectSpec::RedirectTarget]);
        assert!(ability.program.operations.iter().any(|operation| matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::ReassignSpellTarget,
                ..
            }
        )));

        let linked =
            ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked ruleset");
        let catalog = build_catalog(vec![compiled.clone()], &linked).expect("catalog");
        let rendered =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        let text = rendered.plain_text(&catalog).expect("rules text");
        assert_eq!(
            text,
            "Change the target of target spell with a single target."
        );

        let near_miss = source.replace("with a single target", "with two targets");
        assert_eq!(
            audit_oracle_fixtures(&near_miss, &ruleset).cards[0].status,
            CoverageStatus::Unsupported
        );
    }

    #[test]
    fn vesuvan_doppelganger_compiles_entry_exceptions_and_upkeep_recopy() {
        let compiled = compile_oracle_fixture(
            r#"{"oracle_id":"aeaccab9-3e2c-4a40-a483-52c4972b2014","name":"Vesuvan Doppelganger","layout":"normal","mana_cost":"{3}{U}{U}","type_line":"Creature — Shapeshifter","oracle_text":"You may have this creature enter as a copy of any creature on the battlefield, except it doesn't copy that creature's color and it has \"At the beginning of your upkeep, you may have this creature become a copy of target creature, except it doesn't copy that creature's color and it has this ability.\"","power":"0","toughness":"0","colors":["U"]}"#,
            &default_ruleset().expect("ruleset"),
        )
        .expect("Vesuvan Doppelganger compiles");
        assert_eq!(compiled.abilities.len(), 2);
        assert_eq!(
            decode_static_operation(&compiled.abilities[0].program),
            Ok(StaticOperation::EntersAsCopy {
                permanent_type: PermanentType::Creature,
                add_card_type: None,
                copy_colors: false,
                retain_companion_ability: true,
            })
        );
        assert!(
            compiled.abilities[1]
                .program
                .operations
                .iter()
                .any(|operation| matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::MayBecomeCopyOfTarget,
                        ..
                    }
                ))
        );
    }
}
