//! "[If <condition>,] you may pay ... rather than pay this spell's mana cost"
//! and "... you may cast this spell without paying its mana cost" (rule
//! 118.9).
//!
//! The ability declares the alternative cost in the hand, as surge does: its
//! mana and the components that additional costs also use. A condition stays
//! the ability's read-only program, which the engine runs for the caster as the
//! spell is announced (rule 601.2b). Another part refuses.

use oracle_ir_grammar::model::ir;
use vizier_rules::ProgramKind;

use super::{
    Lowered, Lowering, NodeAbility, NodeCapability, TYPE, components, cost_condition, rule,
};
use crate::oracle_node::emit::Emitter;
use crate::oracle_node::frame::{NodeActivated, NodeBody};
use crate::oracle_node::{activation, cost_gaps, limits};
use crate::{AbilityZone, ManaCostExpr, ManaSymbol};

pub(super) fn lower(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    condition: Option<&ir::Condition>,
    cost: &ir::Cost,
) -> Lowered<NodeAbility> {
    let slot = if condition.is_some() {
        "conditional alternative cost"
    } else {
        "alternative cost"
    };
    // The engine reads a modal spell's mode decision in the same place as
    // this cost election, and offers only the printed cost.
    if lowering
        .printed_face
        .as_ref()
        .is_some_and(|face| face.modal_spell)
    {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Slot("alternative cost of a modal spell"),
        ));
    }
    // At most one fixed mana part. A free cost has no part at all.
    let mut mana = Vec::new();
    let mut paid = Vec::new();
    for part in &cost.parts {
        if let ir::CostPart::Mana(symbols) = part
            && mana.is_empty()
            && !symbols.is_empty()
            && !symbols
                .iter()
                .any(|symbol| matches!(symbol, ir::ManaSymbol::X))
        {
            mana.push(part.clone());
        } else if let Some(mut lowered) = components::lower(lowering, part)? {
            paid.append(&mut lowered);
        } else if matches!(part, ir::CostPart::Mana(_)) {
            return Err(lowering.refuse("Cost", cost, NodeCapability::Slot(slot)));
        } else {
            return Err(lowering.refuse("Cost", cost, cost_gaps::printed(part)));
        }
    }
    if !components::combinable(&paid) {
        return Err(lowering.refuse("Cost", cost, components::UNPAYABLE_LIST));
    }
    // An alternative cost makes a printed X zero, unless a part of the
    // alternative states it (rule 107.3b).
    let states_x = paid.iter().any(|cost| {
        matches!(
            cost,
            crate::AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::ExileCardFromHand {
                    mana_value_x: true,
                    ..
                }
            )
        )
    });
    if lowering.spell_x && !states_x {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("an alternative cost of a spell with X"),
        ));
    }
    let program = match condition {
        Some(condition) => Some(condition_program(lowering, ability, condition)?),
        None => None,
    };
    let mana = ir::Cost { parts: mana };
    let mut activation = lowering.field("cost", |lowering| {
        activation::cost_with_variable_mana(lowering, &mana, false, false, false)
    })?;
    // A cost that names no mana pays {0}.
    if mana.parts.is_empty() {
        activation.mana_cost = Some(ManaCostExpr {
            symbols: vec![ManaSymbol::Generic(0)],
        });
    }
    activation.additional_costs = paid;
    activation.zones = Some(vec![AbilityZone::Hand]);
    if program.is_some() {
        activation.conditions.push(limits::program_holds());
    }
    let mut lowered = rule(
        "activated.conditional_alternative_cost",
        "casting.conditional_alternative_cost",
        NodeAbility::Activated(NodeActivated {
            equip: false,
            activation,
            body: NodeBody::from_program(Emitter::default().finish(ProgramKind::Resolution)),
            mana_ability: false,
            keyword: None,
        }),
    );
    if let NodeAbility::Group(group) = &mut lowered {
        for part in &mut group.parts {
            part.condition.clone_from(&program);
        }
    }
    Ok(lowered)
}

/// The condition as the caster's program. The self reduction owner already
/// lowers it and refuses a count that could include the spell itself, so this
/// reads the program from that owner's result. A condition about the spell's
/// targets is not known at the announcement.
fn condition_program(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    condition: &ir::Condition,
) -> Lowered<vizier_rules::Program> {
    let targets = matches!(condition, ir::Condition::TargetsMatch { .. });
    if !targets
        && let NodeAbility::Group(mut group) =
            cost_condition::lower(lowering, ability, condition, 1, None)?
        && let Some(program) = group.parts.pop().and_then(|part| part.condition)
    {
        return Ok(program);
    }
    Err(lowering.refuse(
        TYPE,
        ability,
        NodeCapability::Slot("conditional alternative cost"),
    ))
}
