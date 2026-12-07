//! Lower a self-regeneration shield with an exact follow-up trigger.

use oracle_ir_grammar::model::ir::{self, Expr, ObjectRef, ObjectSet, Operation};

use crate::ability_spec::{activated_effects, ordinary_activation, step_trigger_spec, trigger_ast};
use crate::compiler_collect_evidence::ReflexiveSpec;
use crate::{
    ActivationSpec, CounterKind, EffectRecipient, EffectSpec, ManaCostExpr, ManaSymbol,
    ResolutionNumberExpression, SourceTapCondition, TriggerControllerScope, TriggerEventKind,
    TriggerStep, TriggerSubject,
};

use super::{
    Lowered, attachment_damage, permanents, single_operation, unannounced, unrestricted_activation,
};

pub(super) fn lower(ability: &ir::Ability) -> Option<Lowered> {
    let ir::Ability::Activated {
        origin: ir::ActivationOrigin::Ordinary,
        cost,
        limits,
        announcement,
        body,
    } = ability
    else {
        return None;
    };
    if !unrestricted_activation(limits) {
        return None;
    }
    let Operation::WithReflexive {
        action,
        when: ir::ReflexiveWhen::Regenerates,
        body,
    } = single_operation(body)?
    else {
        return None;
    };
    if !matches!(
        action.as_ref(),
        Operation::CreateRegenerationShields {
            objects: ObjectSet::One(ObjectRef::Source)
        }
    ) {
        return None;
    }
    let ir::Operand::Program(body) = body.as_ref() else {
        return None;
    };
    if !unannounced(announcement) {
        return None;
    }
    let effect = source_counter(body)?;
    let mut trigger = step_trigger_spec(
        TriggerStep::End,
        TriggerControllerScope::Any,
        SourceTapCondition::Any,
    );
    trigger.event = TriggerEventKind::Reflexive;
    trigger.step = None;
    trigger.subject = TriggerSubject::Source;
    let rider = ReflexiveSpec {
        ordinal: 0,
        ability: Box::new(trigger_ast(trigger, vec![effect])),
        syntax: "internal.regeneration_shield_rider",
        mechanic: "replacement.regeneration_shield_rider",
    };
    Some((
        activated_effects(
            activation_cost(cost)?,
            Vec::new(),
            vec![EffectSpec::Regenerate {
                recipient: EffectRecipient::Source,
                rider: Some(Box::new(rider)),
            }],
            None,
        ),
        "activated.regenerate_with_rider",
        "replacement.regeneration",
    ))
}

fn activation_cost(cost: &ir::Cost) -> Option<ActivationSpec> {
    if let [ir::CostPart::Repeated { part, times }] = cost.parts.as_slice() {
        let ir::CostPart::Mana(mana) = part.as_ref() else {
            return None;
        };
        if !matches!(mana.as_slice(), [ir::ManaSymbol::Generic(1)]) {
            return None;
        }
        let counter = attachment_damage::source_counter_count(times)?;
        if counter != CounterKind::PlusOnePlusOne {
            return None;
        }
        let mut activation = ordinary_activation(
            ManaCostExpr {
                symbols: vec![ManaSymbol::Variable],
            },
            false,
        );
        activation.variable_mana_cost_counter = Some(counter);
        return Some(activation);
    }
    if let [ir::CostPart::Mana(symbols)] = cost.parts.as_slice() {
        let mana = super::super::casting::parsed_mana_symbols(symbols)?;
        if !mana.symbols.contains(&ManaSymbol::Variable) {
            return Some(ordinary_activation(mana, false));
        }
    }
    None
}

fn source_counter(body: &ir::Program) -> Option<EffectSpec> {
    let Operation::PutCounters { placements } = single_operation(body)? else {
        return None;
    };
    let [placement] = placements.as_slice() else {
        return None;
    };
    if placement.selection.is_some()
        || !matches!(placement.amount, Expr::Constant(1))
        || !matches!(
            &placement.recipients,
            ir::Recipients::Objects(ObjectSet::One(ObjectRef::Source))
        )
    {
        return None;
    }
    let counter = permanents::counter(&placement.kind)?;
    matches!(
        counter,
        CounterKind::PlusOnePlusOne | CounterKind::MinusOneMinusOne
    )
    .then_some(EffectSpec::ChangeSourceCounters {
        counter,
        amount: ResolutionNumberExpression::Constant(1),
        maximum: None,
    })
}
