//! Abilities of a card that works from the command zone (rule 113.6b): the
//! events that the engine observes for such a card, and the condition "if
//! this is in the command zone or on the battlefield".

use std::collections::BTreeSet;

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind, QueryKind,
    RegionKind, Register, ValueType,
};

use super::frame::NodeAbility;
use crate::{AbilityZone, TriggerEventKind};

/// Whether an ability that names the command zone works there. A card in that
/// zone is offered its activated abilities, and it waits for a step, a cast
/// or a zone change.
pub(super) fn works(zones: &[AbilityZone], ability: &NodeAbility) -> bool {
    if zones
        .iter()
        .any(|zone| matches!(zone, AbilityZone::Library | AbilityZone::Ante))
    {
        return false;
    }
    match ability {
        NodeAbility::Activated(_) => true,
        NodeAbility::Triggered(triggered) => std::iter::once(&triggered.trigger.spec)
            .chain(&triggered.trigger.alternatives)
            .flat_map(|spec| std::iter::once(&spec.event).chain(&spec.additional_events))
            .all(|event| {
                matches!(
                    event,
                    TriggerEventKind::StepOrPhase
                        | TriggerEventKind::SpellCast
                        | TriggerEventKind::ZoneChange
                )
            }),
        NodeAbility::Spell(_)
        | NodeAbility::Keyword(_)
        | NodeAbility::Prototype
        | NodeAbility::DeckRule(_)
        | NodeAbility::Enchant(_)
        | NodeAbility::Static(_)
        | NodeAbility::Replacement(_)
        | NodeAbility::Group(_) => false,
    }
}

/// The zones that "if this is in the command zone or on the battlefield"
/// names, when the command zone is one of them.
fn named_zones(filter: &ir::ObjectFilter) -> Option<Vec<RegionKind>> {
    let alternatives = if let ir::ObjectFilter::AnyOf(filters) = filter {
        filters.iter().collect::<Vec<_>>()
    } else {
        vec![filter]
    };
    let mut zones = Vec::new();
    for alternative in alternatives {
        let ir::ObjectFilter::InZone(ir::ZoneScope::Shared(zone)) = alternative else {
            return None;
        };
        zones.push(match zone {
            ir::EventZone::Battlefield => RegionKind::Battlefield,
            ir::EventZone::Command => RegionKind::Command,
            ir::EventZone::Graveyard
            | ir::EventZone::Hand
            | ir::EventZone::Stack
            | ir::EventZone::Exile
            | ir::EventZone::Library
            | ir::EventZone::Ante
            | ir::EventZone::Outside
            | ir::EventZone::PlanarDeck => return None,
        });
    }
    zones.contains(&RegionKind::Command).then_some(zones)
}

/// The test of the source's zone at both checks of an intervening condition
/// (rule 603.4). A card that left its zone is a new object (rule 400.7), so
/// no named zone holds the source then. Each zone test reads the location of
/// one object.
pub(super) fn intervening(condition: &ir::Condition) -> Option<Program> {
    let ir::Condition::ObjectMatches {
        object: ir::ObjectRef::Source,
        filter,
    } = condition
    else {
        return None;
    };
    let source = Register::new(0, ValueType::Object);
    let controller = Register::new(1, ValueType::Player);
    let mut operations = Vec::new();
    let mut next = 2;
    for kind in named_zones(filter)? {
        let region = Register::new(next, ValueType::Region);
        let present = Register::new(next + 1, ValueType::Bool);
        next += 2;
        operations.extend([
            Operation::ResolveRegion {
                out: region,
                kind,
                owner: None,
            },
            Operation::Query {
                out: present,
                kind: QueryKind::ObjectInRegion,
                inputs: vec![source, region],
            },
            Operation::If {
                condition: present,
                then_operations: vec![Operation::Return],
                else_operations: Vec::new(),
            },
        ]);
    }
    operations.push(Operation::Fail { code: 1 });
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerCondition,
        parameters: vec![source, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::RegionQuery, Capability::StateQuery]),
        operations,
    })
}
