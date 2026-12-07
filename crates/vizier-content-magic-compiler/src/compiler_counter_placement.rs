//! Counter-placement quantities and optional choices share the existing counter-change effect.
use crate::{AbilitySpec, CounterChangeAmount, EffectRecipient, EffectSpec};
use std::collections::BTreeSet;
use vizier_rules::{
    Capability, Operation, Program, ProgramKind, ProposalKind, QueryKind, Register, ValueType,
};

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    if spec.kind == crate::AbilityKind::Activated
        && spec.targets
            == vec![crate::ability_spec::one(
                crate::TargetSpecPredicate::Permanent,
            )]
        && matches!(
            spec.effects.as_slice(),
            [EffectSpec::Primitive(
                crate::EffectPrimitive::ChangeObjectCounters {
                    optional: false,
                    counter: None,
                    amount: CounterChangeAmount::RemoveAll,
                    recipient: EffectRecipient::Target,
                }
            )]
        )
    {
        return Some(vizier_content_magic::target_remove_all_counters_program());
    }
    if let Some(program) = lower_ordered_doubling(spec) {
        return Some(program);
    }
    if let Some(program) = lower_attached(spec) {
        return Some(program);
    }
    if let Some(program) = crate::compiler_counter_source_power::lower(spec) {
        return Some(program);
    }
    if let [
        EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters {
            optional: true,
            counter: Some(counter),
            amount,
            recipient: EffectRecipient::Source,
        }),
    ] = spec.effects.as_slice()
    {
        (spec.kind == crate::AbilityKind::Triggered).then_some(())?;
        return crate::compiler_source_counters::lower_effect(
            &EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters {
                optional: false,
                counter: Some(*counter),
                amount: amount.clone(),
                recipient: EffectRecipient::Source,
            }),
            spec.kind,
        );
    }
    let [
        EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters {
            counter: Some(counter),
            amount,
            recipient: EffectRecipient::Target,
            optional,
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if !*optional && *amount != CounterChangeAmount::SourceCount {
        return None;
    }
    if *optional && spec.kind != crate::AbilityKind::Triggered {
        return None;
    }
    let target = Register::new(0, ValueType::Target);
    let source = Register::new(1, ValueType::Target);
    let kind = Register::new(2, ValueType::Int);
    let count = Register::new(3, ValueType::Int);
    let mut parameters = vec![target];
    let mut capabilities = BTreeSet::from([
        Capability::TargetValidation,
        Capability::CounterChangeProposal,
    ]);
    let quantity = match amount {
        CounterChangeAmount::Fixed(value) if *value >= 0 => Operation::ConstInt {
            out: count,
            value: *value,
        },
        CounterChangeAmount::SourceCount => {
            parameters.push(source);
            capabilities.insert(Capability::StateQuery);
            Operation::Query {
                out: count,
                kind: QueryKind::ObjectCounterCount,
                inputs: vec![source, kind],
            }
        }
        CounterChangeAmount::Fixed(_)
        | CounterChangeAmount::RecipientCount
        | CounterChangeAmount::TargetManaValue
        | CounterChangeAmount::SourcePower
        | CounterChangeAmount::AdditionalCostObjectPower
        | CounterChangeAmount::PreventedDamage { .. }
        | CounterChangeAmount::RemoveAll => return None,
    };
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: if spec.kind == crate::AbilityKind::Triggered {
            ProgramKind::TriggerResolution
        } else {
            ProgramKind::Resolution
        },
        parameters,
        captures: Vec::new(),
        required_capabilities: capabilities,
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ConstInt {
                out: kind,
                value: counter.runtime_tag(),
            },
            quantity,
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs: vec![target, kind, count],
            },
            Operation::Return,
        ],
    })
}

fn lower_ordered_doubling(spec: &AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters {
            counter: Some(counter),
            recipient: EffectRecipient::Target,
            amount: CounterChangeAmount::Fixed(seed),
            optional: false,
        }),
        EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters {
            counter: Some(doubled),
            recipient: EffectRecipient::Target,
            amount: CounterChangeAmount::RecipientCount,
            optional: false,
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if counter != doubled || spec.kind != crate::AbilityKind::Spell || spec.targets.len() != 1 {
        return None;
    }
    let seed = u32::try_from(*seed).ok().filter(|seed| *seed > 0)?;
    Some(vizier_content_magic::ordered_counter_doubling::program(
        *counter, seed,
    ))
}

fn lower_attached(spec: &crate::AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters {
            optional: false,
            counter: Some(counter),
            amount: CounterChangeAmount::Fixed(amount),
            recipient: EffectRecipient::AttachedObject,
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    (*amount > 0).then_some(())?;
    let kind = match spec.kind {
        crate::AbilityKind::Activated => ProgramKind::Resolution,
        crate::AbilityKind::Triggered
            if spec.trigger.as_ref()?.subject
                == crate::TriggerSubject::DamagedByAttachedSourceThisTurn =>
        {
            return Some(crate::compiler_triggers::lowering::subject_counter_program(
                *counter,
                u32::try_from(*amount).ok()?,
            ));
        }
        // "When this Aura enters, put a counter on enchanted creature."
        crate::AbilityKind::Triggered
            if spec.trigger.as_ref().is_some_and(|trigger| {
                trigger.event == crate::TriggerEventKind::ZoneChange
                    && trigger.subject == crate::TriggerSubject::Source
                    && trigger.from_zone.is_none()
                    && trigger.to_zone == Some(crate::AbilityZone::Battlefield)
            }) =>
        {
            ProgramKind::TriggerResolution
        }
        _ => return None,
    };

    let attached = Register::new(0, ValueType::Target);

    let counter_kind = Register::new(2, ValueType::Int);
    let quantity = Register::new(3, ValueType::Int);
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind,
        parameters: vec![attached],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CounterChangeProposal]),
        operations: vec![
            Operation::ConstInt {
                out: counter_kind,
                value: counter.runtime_tag(),
            },
            Operation::ConstInt {
                out: quantity,
                value: *amount,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs: vec![attached, counter_kind, quantity],
            },
            Operation::Return,
        ],
    })
}

#[cfg(test)]
mod remove_all_target_tests {
    use super::*;

    #[test]
    fn printed_vampire_hexmage_compiles_renders_and_guards_target_binding() {
        let source = r#"{"oracle_id":"fcb2a95b-cef0-4b29-8b2b-538f380aff2b","name":"Vampire Hexmage","layout":"normal","mana_cost":"{B}{B}","type_line":"Creature — Vampire Shaman","oracle_text":"First strike\nSacrifice this creature: Remove all counters from target permanent.","power":"2","toughness":"1","colors":["B"],"color_identity":["B"],"keywords":["First strike"]}"#;
        let compiled = crate::compile_oracle_fixture(source, &crate::default_ruleset().unwrap())
            .expect("printed Vampire Hexmage");
        let ability = compiled
            .abilities
            .iter()
            .find(|ability| ability.mechanic_id == "counter.remove_all_target")
            .expect("remove all counters ability");
        assert_eq!(
            ability.program,
            vizier_content_magic::target_remove_all_counters_program()
        );
        assert!(lower(&ability.spec).is_some());
        let mut wrong_target = ability.spec.clone();
        wrong_target.targets.clear();
        assert!(lower(&wrong_target).is_none());
        let mut wrong_kind = ability.spec.clone();
        wrong_kind.kind = crate::AbilityKind::Triggered;
        assert!(lower(&wrong_kind).is_none());
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
        let artifact = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
        let pack = crate::load_cardpack(&artifact).expect("pack");
        let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        let actual = report
            .blocks
            .iter()
            .map(|block| block.plain_text(&pack.catalog).unwrap())
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(
            actual,
            "First strike\nSacrifice this creature: Remove all counters from target permanent."
        );
    }
}
