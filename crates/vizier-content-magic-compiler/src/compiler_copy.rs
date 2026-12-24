use crate::semantic_tag::objects::{
    EFFECT_BECOME_COPY_TARGET_CREATURE, EFFECT_COPY_TARGET_SPELL, EFFECT_ENTERS_AS_COPY,
};
use crate::{EffectSpec, ManaColor, PermanentType};
use vizier_content_magic::{RetargetChange, RetargetRule};
use vizier_core::CanonicalHasher;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    QueryKind, Register, ValueType,
};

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

/// The entry copy of one card type on the battlefield.
pub(super) fn lower_entry_copy(
    permanent_type: PermanentType,
    copy_colors: bool,
    retain_companion_ability: bool,
) -> Program {
    vizier_content_magic::EntryCopyPool {
        zone: vizier_content_magic::EntryCopyZone::Battlefield,
        predicate: Some(vizier_rules::ObjectPredicate::CardTypes(
            permanent_type.runtime_bit(),
        )),
        inputs: Vec::new(),
    }
    .program(
        copy_colors,
        retain_companion_ability,
        &vizier_content_magic::EntryCopyChanges::default(),
    )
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
    let chooser = Register::new(1, ValueType::Player);
    let object = Register::new(2, ValueType::Object);
    let rule = Register::new(3, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, chooser],
        captures: Vec::new(),
        required_capabilities: target_reassignment_capabilities(),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::Query {
                out: object,
                kind: QueryKind::TargetObject,
                inputs: vec![target],
            },
            Operation::ConstInt {
                out: rule,
                value: RetargetRule::new(RetargetChange::All).operand(),
            },
            Operation::ApplyAction {
                kind: ActionKind::RetargetStackObject,
                inputs: vec![object, chooser, rule],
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
    let mut capabilities = copy_capabilities(ActionKind::RetargetStackObject);
    capabilities.insert(Capability::TargetValidation);
    capabilities.insert(Capability::StateQuery);
    capabilities
}

pub(super) fn hash_effect(hash: &mut CanonicalHasher, effect: &EffectSpec) -> bool {
    match effect {
        EffectSpec::EntersAsCopy {
            permanent_type,
            copy_colors,
            retain_companion_ability,
        } => {
            hash.tag(EFFECT_ENTERS_AS_COPY);
            hash.u32(u32::from(permanent_type.runtime_bit()));
            // This declaration never adds a card type.
            hash.bool(false);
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
    use crate::{
        ReminderPolicy, RulesTextRenderer, TargetSpecPredicate, build_catalog,
        compile_oracle_fixture, default_ruleset, ruleset_for_cards,
    };
    use vizier_rules::{ActionKind, Operation};

    #[test]
    fn copy_clauses_compile_without_card_identity_dispatch() {
        crate::compiler_activated::assert_target_copy_contract();
        target_reassignment_compiles_and_renders();
    }

    #[test]
    fn fork_compiles_to_a_typed_spell_copy_operation() {
        let compiled = compile_oracle_fixture(
            r#"{"oracle_id":"50c53ae0-51ba-4046-ac74-87c65e688032","name":"Fork","layout":"normal","mana_cost":"{R}{R}","type_line":"Instant","oracle_text":"Copy target instant or sorcery spell, except that the copy is red. You may choose new targets for the copy."}"#,
            &default_ruleset().expect("ruleset"),
        )
        .expect("Fork compiles");
        let ability = &compiled.abilities[0];
        let program = &ability.program;
        let inputs = program
            .operations
            .iter()
            .find_map(|operation| match operation {
                Operation::ApplyAction {
                    kind: ActionKind::CopyTargetSpell,
                    inputs,
                    continuation_slot: Some(0),
                    item_bound: 1,
                } => Some(inputs),
                _ => None,
            })
            .expect("copy action");
        assert_eq!(inputs.len(), 4);
        assert_eq!(inputs[0], program.parameters[0]);
        assert!(program.operations.iter().any(|op| matches!(op,
            Operation::ConstBool { out, value: true } if *out == inputs[1])));
        assert!(program.operations.iter().any(|op| matches!(op,
            Operation::ConstInt { out, value } if *out == inputs[2]
                && *value == i64::from(crate::ManaColor::Red.runtime_bit()))));
        assert!(program.operations.iter().any(|op| matches!(op,
            Operation::ConstBool { out, value: true } if *out == inputs[3])));
    }

    fn target_reassignment_compiles_and_renders() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000187","name":"Generic Target Redirect","layout":"normal","mana_cost":"{3}{U}","type_line":"Instant","oracle_text":"Change the target of target spell with a single target."}"#;
        let ruleset = default_ruleset().expect("ruleset");
        let compiled = compile_oracle_fixture(source, &ruleset).expect("target reassignment");
        let ability = &compiled.abilities[0];
        assert!(matches!(
            &ability.spec.targets[0].predicate,
            TargetSpecPredicate::SpellWithSingleTarget
        ));
        assert!(ability.program.operations.iter().any(|operation| matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::RetargetStackObject,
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
            compiled.abilities[0].link.as_ref().unwrap().group,
            compiled.abilities[1].link.as_ref().unwrap().group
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
