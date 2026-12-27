//! "Can't attack unless its controller pays {1} for each card in your
//! hand" (rules 508.1h and 509.1g). The rule states the price of one, and a
//! count program of the source states how many the engine charges for.

#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{Program, ProgramKind};

use super::{
    Affected, Atoms, NodeStatic, PermanentType, StaticObjectRelation, affected_with_host,
    counted_value, selected_contribution, selector,
};
use crate::oracle_node::context::{AbilityOrigin, Lowered, Lowering, NodeCapability};
use crate::oracle_node::emit::Emitter;
use crate::oracle_node::group::{PartRole, part, printed_parts};
use crate::oracle_node::{NodeAbility, rule_change};

/// The price of one and the count, of a cost that states both.
fn split(rule: &ir::RuleChange) -> Option<(ir::RuleChange, &ir::Expr)> {
    let ir::RuleChange::CombatCost {
        action,
        payer,
        cost,
    } = rule
    else {
        return None;
    };
    let [price] = cost.parts.as_slice() else {
        return None;
    };
    let (unit, times) = if let ir::CostPart::Repeated { part, times } = price
        && let ir::CostPart::Mana(mana) = part.as_ref()
    {
        (mana.clone(), times)
    } else if let ir::CostPart::ManaWithX {
        mana,
        x: Some(times),
    } = price
        && matches!(mana.as_slice(), [ir::ManaSymbol::X])
    {
        (vec![ir::ManaSymbol::Generic(1)], times)
    } else {
        return None;
    };
    let unit = ir::RuleChange::CombatCost {
        action: action.clone(),
        payer: payer.clone(),
        cost: ir::Cost {
            parts: vec![ir::CostPart::Mana(unit)],
        },
    };
    Some((unit, times))
}

/// Whether every change of the ability is a counted cost.
pub(super) fn counted(changes: &[ir::Change]) -> bool {
    !changes.is_empty()
        && changes
            .iter()
            .all(|change| matches!(change, ir::Change::Rule(rule) if split(rule).is_some()))
}

/// Whether a counted cost stands with another change, as "can't block" does.
pub(super) fn beside_others(changes: &[ir::Change]) -> bool {
    changes.len() > 1
        && changes
            .iter()
            .any(|change| matches!(change, ir::Change::Rule(rule) if split(rule).is_some()))
        && !counted(changes)
}

/// One static ability for each cost, with its own count.
pub(super) fn lower(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    affected: &ir::EffectSubjects,
    changes: &[ir::Change],
    host: Option<PermanentType>,
) -> Lowered<NodeAbility> {
    let affected = lowering.field("affected", |lowering| {
        affected_with_host(lowering, affected, changes, host)
    });
    let costs = lowering.each("changes", changes, |lowering, change| {
        let ir::Change::Rule(rule) = change else {
            return Err(lowering.refuse("Change", change, NodeCapability::Lowering));
        };
        let Some((unit, times)) = split(rule) else {
            return Err(lowering.refuse("Change", change, NodeCapability::Lowering));
        };
        let rule = rule_change::lower(lowering, &unit)?;
        let value = counted_value::cost(lowering, times)?;
        let mut emitter = Emitter::default();
        rule.emit(&mut emitter);
        let program: Program = emitter.finish(ProgramKind::ContinuousContribution);
        Ok((program, value))
    });
    let (affected, costs) = (affected?, costs?);
    let selected = match affected {
        // A permanent that gains the ability is read while it attacks or
        // blocks, so it is a creature then.
        Affected::Source
            if lowering.source_creature || lowering.origin == AbilityOrigin::Recipient =>
        {
            selector(
                vec![PermanentType::Creature],
                Atoms {
                    relation: Some(StaticObjectRelation::Source),
                    ..Atoms::default()
                },
            )
        }
        Affected::Selector(selected)
            if !matches!(
                selected.object_relation,
                StaticObjectRelation::SpellsCastBySourceController(_)
                    | StaticObjectRelation::CardsInSourceControllerGraveyard
            ) =>
        {
            *selected
        }
        Affected::Source
        | Affected::SourceSpell
        | Affected::PreviousAttack
        | Affected::FirstLandType
        | Affected::CreaturePowerBelowSource
        | Affected::LandwalkCreatures
        | Affected::Selector(_)
        | Affected::CastSpell(_) => {
            return Err(lowering.refuse(
                "Ability",
                ability,
                NodeCapability::Engine("counted combat cost of this recipient"),
            ));
        }
    };
    let mut parts = costs.into_iter().map(|(program, value)| {
        let mut node: NodeStatic =
            selected_contribution(selected.clone(), program, Vec::new(), false);
        if let Some(contribution) = &mut node.contribution {
            contribution.value = Some(value);
        }
        NodeAbility::Static(node)
    });
    let first = parts
        .next()
        .ok_or_else(|| lowering.refuse("Ability", ability, NodeCapability::Lowering))?;
    let rest = parts.collect::<Vec<_>>();
    if rest.is_empty() {
        return Ok(first);
    }
    Ok(printed_parts(
        std::iter::once(first)
            .chain(rest)
            .map(|node| part(node, PartRole::Printed))
            .collect(),
    ))
}
