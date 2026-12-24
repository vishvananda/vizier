//! Revealed, controller-chosen nonland discard; no card identity recognition.
use crate::{
    AbilityKind, AbilitySpec, EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr,
    PermanentType,
};
use std::collections::BTreeSet;
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind, Register, ValueType};

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    if let [EffectSpec::RevealHandSpellDiscard { filter }] = spec.effects.as_slice() {
        if spec.kind != AbilityKind::Spell
            || spec.targets.len() != 1
            || spec.targets[0].predicate != crate::TargetSpecPredicate::OpponentPlayer
        {
            return None;
        }
        return Some(positive_spell_filter_program(*filter));
    }
    if spec.kind == AbilityKind::Static {
        return None;
    }
    let (primary, tail) = spec.effects.split_first()?;
    let EffectSpec::Primitive(EffectPrimitive::RevealHandAndChooseDiscard {
        count: NumberExpr::Constant(count),
        player: EffectRecipient::Target,
        chooser: EffectRecipient::AbilityController,
        excluded_types,
    }) = primary
    else {
        return None;
    };
    if *count < 0 || excluded_types != &[PermanentType::Land] {
        return None;
    }
    let player = Register::new(0, ValueType::Player);
    let chooser = Register::new(1, ValueType::Player);
    let amount = Register::new(2, ValueType::Int);
    let excluded = Register::new(3, ValueType::Int);
    let action = ActionKind::RevealHandDiscardByChooser;
    let mut program = Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: if spec.kind == AbilityKind::Triggered {
            ProgramKind::TriggerResolution
        } else {
            ProgramKind::Resolution
        },
        parameters: vec![player, chooser],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CandidateSelection,
            Capability::DiscardProposal,
            Capability::PlayerDecision,
            Capability::RevealProposal,
            Capability::CoreAction(action),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target: player,
                target_spec: 1,
            },
            Operation::ConstInt {
                out: amount,
                value: *count,
            },
            Operation::ConstInt {
                out: excluded,
                value: i64::from(PermanentType::Land.runtime_bit()),
            },
            Operation::ApplyAction {
                kind: action,
                inputs: vec![player, chooser, amount, excluded],
                continuation_slot: Some(0),
                item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    };
    if !tail.is_empty() {
        if spec.kind != AbilityKind::Spell {
            return None;
        }
        let mut tail_spec = spec.clone();
        tail_spec.effects = tail.to_vec();
        let tail_program = crate::compiler_ordered_zones::surveil::lower_effects(&tail_spec)?;
        let [EffectSpec::ReorderRegionTop { count, .. }] = tail else {
            return None;
        };
        program.operations.pop();
        let mut operations = crate::compiler_ordered_zones::surveil::operations(
            chooser,
            Register::new(4, ValueType::Region),
            Register::new(5, ValueType::Region),
            Register::new(6, ValueType::Int),
            *count,
        );
        for operation in &mut operations {
            if let Operation::ApplyAction {
                continuation_slot: slot @ Some(_),
                ..
            } = operation
            {
                *slot = Some(1);
            }
        }
        program.operations.extend(operations);
        program
            .required_capabilities
            .extend(tail_program.required_capabilities);
    }
    if spec.kind == AbilityKind::Triggered {
        crate::compiler_trigger_controller_binding::bind(&mut program, chooser);
    }
    Some(program)
}

/// Full modal admission additionally requires selected-mode target binding
/// and recipient reconstruction of the suspended choice.
pub(crate) fn positive_spell_filter_program(
    filter: vizier_rules::RevealedHandSpellTypes,
) -> Program {
    let player = Register::new(0, ValueType::Player);
    let chooser = Register::new(1, ValueType::Player);
    let amount = Register::new(2, ValueType::Int);
    let filter_operand = Register::new(3, ValueType::Int);
    let action = ActionKind::RevealHandSpellDiscardByChooser;
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player, chooser],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CandidateSelection,
            Capability::DiscardProposal,
            Capability::PlayerDecision,
            Capability::RevealProposal,
            Capability::CoreAction(action),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target: player,
                target_spec: 1,
            },
            Operation::ConstInt {
                out: amount,
                value: 1,
            },
            Operation::ConstInt {
                out: filter_operand,
                value: filter.operand(),
            },
            Operation::ApplyAction {
                kind: action,
                inputs: vec![player, chooser, amount, filter_operand],
                continuation_slot: Some(0),
                item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    }
}

#[cfg(test)]
mod positive_spell_program_tests {
    #[test]
    fn separate_positive_spell_operand_and_chooser_are_preserved() {
        for filter in [
            vizier_rules::RevealedHandSpellTypes::Instant,
            vizier_rules::RevealedHandSpellTypes::Sorcery,
            vizier_rules::RevealedHandSpellTypes::InstantOrSorcery,
        ] {
            let program = super::positive_spell_filter_program(filter);
            vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
            assert!(matches!(program.operations.as_slice(), [
                vizier_rules::Operation::ValidateTarget { target_spec: 1, .. },
                vizier_rules::Operation::ConstInt { value: 1, .. },
                vizier_rules::Operation::ConstInt { value, .. },
                vizier_rules::Operation::ApplyAction { kind: vizier_rules::ActionKind::RevealHandSpellDiscardByChooser, inputs, continuation_slot: Some(0), .. },
                vizier_rules::Operation::Return,
            ] if *value == filter.operand() && inputs[0] == program.parameters[0] && inputs[1] == program.parameters[1]));
        }
    }
}

pub(super) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    if let EffectSpec::RevealHandSpellDiscard { filter } = effect {
        hash.bytes(b"reveal-hand-spell-discard-v1");
        hash.i64(filter.operand());
        return true;
    }
    let EffectSpec::Primitive(EffectPrimitive::RevealHandAndChooseDiscard {
        count,
        player,
        chooser,
        excluded_types,
    }) = effect
    else {
        return false;
    };
    hash.bytes(b"reveal-hand-choose-discard-v1");
    crate::hash::hash_number_expr(hash, count);
    crate::hash::hash_effect_recipient(hash, *player);
    crate::hash::hash_effect_recipient(hash, *chooser);
    hash.u32(excluded_types.len().try_into().expect("bounded card types"));
    for kind in excluded_types {
        hash.tag(kind.runtime_bit());
    }
    true
}

#[cfg(test)]
pub(crate) mod tests {
    /// The hand is revealed, the caster chooses one of those cards and that
    /// card is discarded.
    pub(crate) fn assert_reveals_chooses_and_discards(operations: &[vizier_rules::Operation]) {
        use vizier_rules::{ActionKind, Operation, ProposalKind};
        let reveal = operations.iter().position(|operation| {
            matches!(
                operation,
                Operation::ProposeEvent {
                    kind: ProposalKind::Reveal,
                    ..
                }
            )
        });
        let choice = operations.iter().position(|operation| {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::ObjectSelection,
                    continuation_slot: Some(0),
                    ..
                }
            )
        });
        let discard = operations.iter().position(|operation| {
            matches!(
                operation,
                Operation::ForEach { operations, .. } if matches!(
                    operations.as_slice(),
                    [Operation::ProposeEvent { kind: ProposalKind::Discard, .. }]
                )
            )
        });
        assert!(
            reveal.is_some() && reveal < choice && choice < discard,
            "{operations:?}"
        );
    }

    pub(crate) fn oracle_compositions_compile_and_render_without_losing_discard() {
        let base = "Target opponent reveals their hand. You choose a nonland card from it. That player discards that card.";
        for (name, suffix, keywords) in [
            ("Any Discard", "", Vec::<&str>::new()),
            ("Any Discard Survey", "\nSurveil 1.", vec!["Surveil"]),
            ("Any Discard Muster", "\nAmass Orcs 2.", vec!["Amass"]),
        ] {
            let text = format!("{base}{suffix}");
            let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000009941", "name": name, "layout":"normal", "mana_cost":"{0}", "type_line":"Sorcery", "oracle_text":text, "keywords": keywords}).to_string();
            let ruleset = crate::default_ruleset().unwrap();
            let compiled = crate::compile_oracle_fixture(&source, &ruleset).unwrap();
            assert_eq!(compiled.abilities.len(), 1);
            let ability = &compiled.abilities[0];
            assert_eq!(
                ability.spec.targets[0].predicate,
                crate::TargetSpecPredicate::OpponentPlayer
            );
            assert_reveals_chooses_and_discards(&ability.program.operations);
            let linked =
                crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
            let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
            let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{name}: {:?}", report.errors);
            assert_eq!(report.plain_text(&catalog).unwrap(), text);
        }
    }
}
