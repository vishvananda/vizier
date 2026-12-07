//! Canonical source assignments for controlled battlefield subtype selections.

use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, IterationAuthority,
    MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind, RegionKind, Register, SelectorKind,
    ValueType,
};

use crate::PermanentType;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum SourceFilter {
    ControlledCreatureSubtypes { first: String, second: String },
    OtherControlledSubtype { subtype: String },
}

impl SourceFilter {
    #[must_use]
    pub fn program(&self) -> Program {
        let is_trigger = matches!(self, Self::OtherControlledSubtype { .. });
        let ability = Register::new(0, ValueType::Ability);
        let controller = Register::new(1, ValueType::Player);
        let source = Register::new(2, ValueType::Object);
        let group = Register::new(3, ValueType::Int);
        let recipients = Register::new(4, ValueType::TargetSet);
        let recipient = Register::new(5, ValueType::Target);
        let mut parameters = vec![ability, controller];
        if is_trigger {
            parameters.push(source);
        }
        let mut body = controlled_objects(controller, !is_trigger);
        match self {
            Self::ControlledCreatureSubtypes { first, second } => {
                append_disjoint_sources(&mut body, first, second, recipient);
            }
            Self::OtherControlledSubtype { subtype } => {
                append_other_sources(&mut body, subtype, source, recipient);
            }
        }
        Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: if is_trigger {
                ProgramKind::TriggerResolution
            } else {
                ProgramKind::Resolution
            },
            parameters,
            captures: Vec::new(),
            required_capabilities: BTreeSet::from([
                Capability::CandidateSelection,
                Capability::RegionQuery,
                Capability::DamageProposal,
                Capability::CoreAction(ActionKind::ApplySourcePowerDamageToTarget),
            ]),
            operations: vec![
                Operation::ConstInt {
                    out: group,
                    value: 1,
                },
                Operation::Select {
                    out: recipients,
                    selector: SelectorKind::LegalTargetsInGroup,
                    inputs: vec![ability, group],
                    maximum: 1,
                },
                Operation::ForEach {
                    collection: recipients,
                    item: recipient,
                    maximum: 1,
                    authority: IterationAuthority::FiniteCollection,
                    operations: body,
                },
                Operation::Return,
            ],
        }
    }
}

const CONTROLLED: Register = Register::new(9, ValueType::ObjectSet);
const FIRST_SUBTYPE: Register = Register::new(10, ValueType::Subtype);
const FIRST_MATCHES: Register = Register::new(11, ValueType::ObjectSet);
const FIRST_SOURCES: Register = Register::new(12, ValueType::TargetSet);

fn controlled_objects(controller: Register, creatures_only: bool) -> Vec<Operation> {
    let battlefield = Register::new(6, ValueType::Region);
    let creature = Register::new(7, ValueType::Int);
    let objects = Register::new(8, ValueType::ObjectSet);
    let mut body = vec![Operation::ResolveRegion {
        out: battlefield,
        kind: RegionKind::Battlefield,
        owner: None,
    }];
    if creatures_only {
        body.extend([
            Operation::ConstInt {
                out: creature,
                value: i64::from(PermanentType::Creature.runtime_bit()),
            },
            select(
                objects,
                SelectorKind::ObjectsInRegionByCardType,
                vec![battlefield, creature],
            ),
        ]);
    } else {
        body.push(select(
            objects,
            SelectorKind::ObjectsInRegion,
            vec![battlefield],
        ));
    }
    body.push(select(
        CONTROLLED,
        SelectorKind::ObjectsInSetControlledByPlayer,
        vec![objects, controller],
    ));
    body
}

fn append_disjoint_sources(
    body: &mut Vec<Operation>,
    first: &str,
    second: &str,
    recipient: Register,
) {
    let remainder = Register::new(13, ValueType::ObjectSet);
    let second_subtype = Register::new(14, ValueType::Subtype);
    let second_matches = Register::new(15, ValueType::ObjectSet);
    let second_sources = Register::new(16, ValueType::TargetSet);
    body.extend([
        Operation::ConstSubtype {
            out: FIRST_SUBTYPE,
            value: first.to_owned(),
        },
        select(
            FIRST_MATCHES,
            SelectorKind::ObjectsInSetWithSubtype,
            vec![CONTROLLED, FIRST_SUBTYPE],
        ),
        select(
            FIRST_SOURCES,
            SelectorKind::TargetsFromObjects,
            vec![FIRST_MATCHES],
        ),
        damage(FIRST_SOURCES, recipient),
        // The second subset is disjoint, including when Changeling matches both types.
        select(
            remainder,
            SelectorKind::ObjectsInSetWithoutSubtype,
            vec![CONTROLLED, FIRST_SUBTYPE],
        ),
        Operation::ConstSubtype {
            out: second_subtype,
            value: second.to_owned(),
        },
        select(
            second_matches,
            SelectorKind::ObjectsInSetWithSubtype,
            vec![remainder, second_subtype],
        ),
        select(
            second_sources,
            SelectorKind::TargetsFromObjects,
            vec![second_matches],
        ),
        damage(second_sources, recipient),
    ]);
}

fn append_other_sources(
    body: &mut Vec<Operation>,
    subtype: &str,
    source: Register,
    recipient: Register,
) {
    let others = Register::new(13, ValueType::ObjectSet);
    body.extend([
        Operation::ConstSubtype {
            out: FIRST_SUBTYPE,
            value: subtype.to_owned(),
        },
        select(
            FIRST_MATCHES,
            SelectorKind::ObjectsInSetWithSubtype,
            vec![CONTROLLED, FIRST_SUBTYPE],
        ),
        select(
            others,
            SelectorKind::ObjectsInSetOtherThanObject,
            vec![FIRST_MATCHES, source],
        ),
        select(
            FIRST_SOURCES,
            SelectorKind::TargetsFromObjects,
            vec![others],
        ),
        damage(FIRST_SOURCES, recipient),
    ]);
}

fn select(out: Register, selector: SelectorKind, inputs: Vec<Register>) -> Operation {
    Operation::Select {
        out,
        selector,
        inputs,
        maximum: MAXIMUM_BOUNDED_ITEMS,
    }
}

fn damage(sources: Register, recipient: Register) -> Operation {
    Operation::ApplyAction {
        kind: ActionKind::ApplySourcePowerDamageToTarget,
        inputs: vec![sources, recipient],
        continuation_slot: None,
        item_bound: MAXIMUM_BOUNDED_ITEMS,
    }
}

/// Decode the typed sources only after checking the complete canonical program.
pub(crate) fn decode(program: &Program) -> Option<SourceFilter> {
    let [
        _,
        _,
        Operation::ForEach { operations, .. },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    let mut subtypes = operations.iter().filter_map(|operation| match operation {
        Operation::ConstSubtype { value, .. } => Some(value.clone()),
        _ => None,
    });
    let first = subtypes.next()?;
    let sources = match (program.kind, subtypes.next(), subtypes.next()) {
        (ProgramKind::Resolution, Some(second), None) if first != second => {
            SourceFilter::ControlledCreatureSubtypes { first, second }
        }
        (ProgramKind::TriggerResolution, None, None) => {
            SourceFilter::OtherControlledSubtype { subtype: first }
        }
        _ => return None,
    };
    (sources.program() == *program).then_some(sources)
}
