//! Scavenge exiles its source and puts counters equal to its power (rule 702.96a).
use std::collections::BTreeSet;

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    Capability, IntegerComparison, Operation, Program, ProgramKind, ProposalKind, QueryKind,
    Register, ValueType,
};

use super::activation;
use super::context::{Lowered, Lowering, NodeCapability};
use super::frame::{NodeAbility, NodeActivated, NodeBody};
use super::group::{GroupKind, NodeGroup, NodePart};
use super::mechanic::Parameters;

pub(super) fn lower(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let mut activation = activation::empty();
    if let Parameters {
        cost: Some(cost),
        amount: None,
        filter: None,
    } = parameters
        && super::cost::source_mana_cost(cost)
    {
        activation.dynamic_mana_cost = Some(crate::ActivationManaCost::SourceObjectManaCost);
    } else {
        let cost = super::mechanic_cast::declared_cost(lowering, ability, parameters)?;
        if cost
            .symbols
            .iter()
            .any(|symbol| matches!(symbol, crate::ManaSymbol::Variable))
        {
            return Err(lowering.refuse(
                "Ability",
                ability,
                NodeCapability::Slot("scavenge variable cost"),
            ));
        }
        activation.mana_cost = Some(cost);
    }
    activation.source_disposition = crate::ActivationSourceDisposition::Exile;
    activation.timing = crate::ActivationTiming::Sorcery;
    activation.zones = Some(vec![crate::AbilityZone::Graveyard]);

    // The source is bound to the activation's last-known incarnation after
    // its exile cost. A negative power puts no counters on the target.
    let target = Register::new(0, ValueType::Target);
    let source = Register::new(1, ValueType::Object);
    let counter = Register::new(2, ValueType::Int);
    let amount = Register::new(3, ValueType::Int);
    let zero = Register::new(4, ValueType::Int);
    let positive = Register::new(5, ValueType::Bool);
    let program = Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, source],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::StateQuery,
            Capability::CounterChangeProposal,
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::Query {
                out: amount,
                kind: QueryKind::ObjectPower,
                inputs: vec![source],
            },
            Operation::ConstInt {
                out: zero,
                value: 0,
            },
            Operation::CompareInt {
                out: positive,
                left: amount,
                right: zero,
                comparison: IntegerComparison::GreaterThan,
            },
            Operation::ConstInt {
                out: counter,
                value: vizier_rules::CounterKind::PlusOnePlusOne.runtime_tag(),
            },
            Operation::If {
                condition: positive,
                then_operations: vec![Operation::ProposeEvent {
                    kind: ProposalKind::CounterChange,
                    inputs: vec![target, counter, amount],
                }],
                else_operations: Vec::new(),
            },
            Operation::Return,
        ],
    };
    let mut body = NodeBody::from_program(program);
    body.targets = vec![crate::ability_spec::one(
        crate::TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Creature]),
    )];
    let activated = NodeAbility::Activated(NodeActivated {
        activation,
        body,
        mana_ability: false,
        keyword: None,
        equip: false,
    });
    Ok(NodeAbility::Group(Box::new(NodeGroup {
        kind: GroupKind::Mechanic,
        keyword: "Scavenge",
        listed: true,
        declaration: None,
        parts: vec![NodePart::new(
            activated,
            "keyword.scavenge_mana",
            "keyword.scavenge",
        )],
        catalog: None,
    })))
}

/// The presentation belongs to the printed grant, while the cost and
/// the keyword used to render it are on the linked activation.
pub(super) fn mark_grant_reminder(node: &mut NodeAbility) {
    if let NodeAbility::Static(parent) = node
        && let Some(grant) = &mut parent.grant
        && grant.selector.object_relation
            == crate::StaticObjectRelation::CardsInSourceControllerGraveyard
        && let NodeAbility::Group(group) = &mut grant.granted.ability
        && group.keyword == "Scavenge"
        && let [part] = group.parts.as_mut_slice()
    {
        part.mechanic_id = Some("keyword.scavenge.reminder");
    }
}
