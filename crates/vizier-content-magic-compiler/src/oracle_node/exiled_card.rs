//! What a resolution gives a card in exile: suspend (rule 702.62) or the
//! plotted designation (rule 702.170c).
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, MAXIMUM_BOUNDED_ITEMS, ValueType};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::group::{PartRole, part};
use super::operation::apply;
use super::zone_groups;
use crate::AbilityZone;

/// The mechanic of the upkeep ability of a card that gains suspend. No card
/// prints it: the card that gives suspend carries the definition.
pub(super) const GAINED_SUSPEND: &str = "internal.gained_suspend";

#[derive(Clone, Copy)]
enum Given {
    Suspend { only_if_lacking: bool },
    Plotted,
}

/// "If it doesn't have suspend, it gains suspend": the test and the gain are
/// one instruction of the engine, which gives the ability only to a card
/// that lacks it (rule 702.62). `None` is any other instruction.
pub(super) fn gained_if_lacking(instruction: &ir::Instruction) -> Option<ir::Instruction> {
    let ir::Instruction::If {
        condition: ir::Condition::ObjectMatches { object, filter },
        then,
        otherwise,
    } = instruction
    else {
        return None;
    };
    let lacks = matches!(filter, ir::ObjectFilter::Not(inner) if matches!(
        inner.as_ref(),
        ir::ObjectFilter::HasKeywordFamily(ir::KeywordFamily::Suspend)
    ));
    let [
        ir::Instruction::Effect {
            result,
            operation:
                ir::Operation::EffectOn {
                    subject: ir::EffectSubject::Objects(subject),
                    effects,
                    until: None,
                },
        },
    ] = then.instructions.as_slice()
    else {
        return None;
    };
    if !lacks
        || !otherwise.instructions.is_empty()
        || !names_the_same(object, subject)
        || !matches!(
            given(effects),
            Some(Given::Suspend {
                only_if_lacking: false
            })
        )
    {
        return None;
    }
    let mut effects = effects.clone();
    let [ir::Operand::Term { form, .. }] = effects.as_mut_slice() else {
        return None;
    };
    "AddAbilityIfItDoesntHaveIt".clone_into(form);
    Some(ir::Instruction::Effect {
        result: result.clone(),
        operation: ir::Operation::EffectOn {
            subject: ir::EffectSubject::Objects(subject.clone()),
            effects,
            until: None,
        },
    })
}

/// Whether the tested card is the one card that gains the ability.
fn names_the_same(object: &ir::ObjectRef, subject: &ir::ObjectSet) -> bool {
    if let ir::ObjectRef::Query {
        objects: tested,
        index: 0,
    } = object
    {
        matches!(subject, ir::ObjectSet::One(ir::ObjectRef::Query { objects, index: 0 })
            if serde_json::to_value(objects).ok() == serde_json::to_value(tested).ok())
    } else if let ir::ObjectRef::Result {
        result: tested,
        phase: ir::ObjectPhase::After,
        index: 0,
    } = object
    {
        matches!(subject, ir::ObjectSet::Transition { result, phase: ir::ObjectPhase::After }
            if result.0 == tested.0)
    } else {
        false
    }
}

pub(super) fn suspend(ability: &ir::Ability) -> bool {
    if let ir::Ability::WithPresentation { ability, .. } = ability {
        return suspend(ability);
    }
    matches!(
        ability,
        ir::Ability::Mechanic {
            mechanic: ir::Mechanic::BasicSuspend,
            cost: None,
            amount: None,
            filter: None,
        }
    )
}

fn given(effects: &[ir::Operand]) -> Option<Given> {
    let [
        ir::Operand::Term {
            family,
            form,
            operands,
        },
    ] = effects
    else {
        return None;
    };
    if family != "ExiledCardEffect" {
        return None;
    }
    if form == "IsPlotted" && operands.is_empty() {
        return Some(Given::Plotted);
    }
    let [ir::Operand::Ability(ability)] = operands.as_slice() else {
        return None;
    };
    if !suspend(ability) {
        return None;
    }
    let only_if_lacking = if form == "AddAbilityIfItDoesntHaveIt" {
        true
    } else if form == "AddAbility" {
        false
    } else {
        return None;
    };
    Some(Given::Suspend { only_if_lacking })
}

/// Give each card of the set suspend or the plotted designation. The work is
/// linear in the cards of the set. `None` leaves another effect to its owner.
pub(super) fn effect_on(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    subject: &ir::EffectSubject,
    effects: &[ir::Operand],
    until: Option<&ir::Duration>,
) -> Option<Lowered<()>> {
    if until.is_none()
        && let Some(lowered) =
            super::exiled_permission::effect_on(lowering, scope, operation, subject, effects)
    {
        return Some(lowered);
    }
    let given = given(effects)?;
    let ir::EffectSubject::Objects(objects) = subject else {
        return Some(Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("an exiled card effect on a subject that is no card"),
        )));
    };
    if until.is_some() {
        return Some(Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("an exiled card effect with a duration"),
        )));
    }
    Some(give(lowering, scope, operation, objects, given))
}

fn give(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    objects: &ir::ObjectSet,
    given: Given,
) -> Lowered<()> {
    let (set, _) = lowering
        .field("subject", |lowering| {
            zone_groups::lower_objects(lowering, scope, objects)
        })?
        .into_set(scope);
    match given {
        Given::Plotted => apply(
            scope,
            ActionKind::PlotExiledCards,
            vec![set],
            MAXIMUM_BOUNDED_ITEMS,
        ),
        Given::Suspend { only_if_lacking } => {
            companion(lowering, scope, operation)?;
            let lacking = scope.emitter.register(ValueType::Bool);
            scope.emitter.push(vizier_rules::Operation::ConstBool {
                out: lacking,
                value: only_if_lacking,
            });
            apply(
                scope,
                ActionKind::GainSuspend,
                vec![set, lacking],
                MAXIMUM_BOUNDED_ITEMS,
            );
        }
    }
    Ok(())
}

/// The upkeep ability that the card gains, defined once by the ability that
/// gives it. One printed ability has one hidden ordinal.
pub(super) fn companion(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let role = PartRole::Named(GAINED_SUSPEND);
    if scope.continuous_grants.iter().any(|held| held.role == role) {
        return Ok(());
    }
    if !scope.continuous_grants.is_empty() {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("gained suspend beside another granted ability"),
        ));
    }
    // The zone is one that no step reads: the card that gives suspend does
    // not have this ability.
    scope.continuous_grants.push(part(
        super::mechanic_cast::suspend_upkeep(AbilityZone::Stack),
        role,
    ));
    Ok(())
}
