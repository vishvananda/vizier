//! Permissions that set one evasion ability aside: "... can be blocked as
//! though they didn't have swampwalk" and "... can block creatures with
//! shadow as though they didn't have shadow" (rules 509.1b and 609.4). Each
//! is one fact of the permanent that receives it.

use oracle_ir_grammar::model::{ir, mtg_types::SubType};
use vizier_rules::{BlockEvasion, ProhibitedAct};

use super::super::context::{Lowered, Lowering, NodeCapability};

const LACKING: &str = "block permission as though without this ability";

/// An attacker that can be blocked as though it lacked one ability.
pub(super) fn of_attacker(
    lowering: &mut Lowering,
    ability: &ir::Operand,
) -> Lowered<ProhibitedAct> {
    match evasion(ability) {
        Some(evasion) => Ok(ProhibitedAct::EvasionOfRecipient(evasion)),
        None => Err(lowering.refuse("Operand", ability, NodeCapability::Engine(LACKING))),
    }
}

/// A blocker that can block as though each attacker lacked one ability.
pub(super) fn of_blocker(
    lowering: &mut Lowering,
    attackers: &ir::ObjectFilter,
    ability: &ir::BlockEvasion,
) -> Lowered<ProhibitedAct> {
    // The permission is a fact of the blocker alone.
    if !matches!(attackers, ir::ObjectFilter::Any) {
        return Err(lowering.refuse(
            "ObjectFilter",
            attackers,
            NodeCapability::Engine("block permission against described attackers"),
        ));
    }
    Ok(ProhibitedAct::EvasionAgainstRecipient(match ability {
        ir::BlockEvasion::Flying => BlockEvasion::Flying,
        ir::BlockEvasion::Shadow => BlockEvasion::Shadow,
        ir::BlockEvasion::Landwalk => BlockEvasion::Landwalk,
    }))
}

/// The ability that an operand names, where the engine can set it aside.
fn evasion(ability: &ir::Operand) -> Option<BlockEvasion> {
    let ir::Operand::Term {
        family,
        form,
        operands,
    } = ability
    else {
        return None;
    };
    if family != "CheckHasable" {
        return None;
    }
    if operands.is_empty() {
        return [
            ("Flying", BlockEvasion::Flying),
            ("Shadow", BlockEvasion::Shadow),
        ]
        .into_iter()
        .find_map(|(named, evasion)| (form == named).then_some(evasion));
    }
    let [
        ir::Operand::Objects(ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            filter: ir::ObjectFilter::Subtype(land),
        }),
    ] = operands.as_slice()
    else {
        return None;
    };
    if form != "Landwalk" {
        return None;
    }
    [
        (matches!(land, SubType::Plains), BlockEvasion::Plainswalk),
        (matches!(land, SubType::Island), BlockEvasion::Islandwalk),
        (matches!(land, SubType::Swamp), BlockEvasion::Swampwalk),
        (
            matches!(land, SubType::Mountain),
            BlockEvasion::Mountainwalk,
        ),
        (matches!(land, SubType::Forest), BlockEvasion::Forestwalk),
    ]
    .into_iter()
    .find_map(|(printed, evasion)| printed.then_some(evasion))
}
