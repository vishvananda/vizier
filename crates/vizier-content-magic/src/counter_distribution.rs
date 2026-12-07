//! The common allocation of counters among untargeted controlled creatures.
use vizier_rules::{
    ActionKind, Capability, MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind, ProposalKind,
    QueryKind, RegionKind, Register, SelectorKind, ValueType,
};

use crate::{CounterKind, PermanentType};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DistributionAmount {
    CreatureDeathsWithLifeGain,
    DepartedSourceCounters,
}

impl DistributionAmount {
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::CreatureDeathsWithLifeGain => 1,
            Self::DepartedSourceCounters => 2,
        }
    }
}

const PLAYER: Register = Register::new(0, ValueType::Player);
const SOURCE: Register = Register::new(1, ValueType::Object);
const KIND: Register = Register::new(2, ValueType::Int);
const TOTAL: Register = Register::new(3, ValueType::Int);
const REGION: Register = Register::new(4, ValueType::Region);
const TYPE: Register = Register::new(5, ValueType::Int);
const CREATURES: Register = Register::new(6, ValueType::ObjectSet);
const ELIGIBLE: Register = Register::new(7, ValueType::ObjectSet);
const ACTION: ActionKind = ActionKind::DistributeCountersAtResolution;

#[must_use]
pub fn program(counter: CounterKind, amount: DistributionAmount) -> Program {
    let mut operations = vec![Operation::ConstInt {
        out: KIND,
        value: counter.runtime_tag(),
    }];
    let (parameters, source_capability) = match amount {
        DistributionAmount::CreatureDeathsWithLifeGain => {
            operations.extend([
                Operation::Query {
                    out: TOTAL,
                    kind: QueryKind::CreaturesDiedThisTurn,
                    inputs: Vec::new(),
                },
                Operation::ProposeEvent {
                    kind: ProposalKind::LifeChange,
                    inputs: vec![PLAYER, TOTAL],
                },
            ]);
            (vec![PLAYER], Some(Capability::LifeChangeProposal))
        }
        DistributionAmount::DepartedSourceCounters => {
            operations.push(Operation::Query {
                out: TOTAL,
                kind: QueryKind::ObjectReferenceCounterCount,
                inputs: vec![SOURCE, KIND],
            });
            (vec![PLAYER, SOURCE], None)
        }
    };
    operations.extend([
        Operation::ResolveRegion {
            out: REGION,
            kind: RegionKind::Battlefield,
            owner: None,
        },
        Operation::ConstInt {
            out: TYPE,
            value: i64::from(PermanentType::Creature.runtime_bit()),
        },
        Operation::Select {
            out: CREATURES,
            selector: SelectorKind::ObjectsInRegionByCardType,
            inputs: vec![REGION, TYPE],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Select {
            out: ELIGIBLE,
            selector: SelectorKind::ObjectsInSetControlledByPlayer,
            inputs: vec![CREATURES, PLAYER],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::ApplyAction {
            kind: ACTION,
            inputs: vec![PLAYER, ELIGIBLE, KIND, TOTAL],
            continuation_slot: Some(0),
            item_bound: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Return,
    ]);
    let required_capabilities = ACTION
        .contract()
        .required_capabilities
        .iter()
        .copied()
        .chain([
            Capability::CoreAction(ACTION),
            Capability::CandidateSelection,
            Capability::RegionQuery,
            Capability::StateQuery,
        ])
        .chain(source_capability)
        .collect();
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters,
        captures: Vec::new(),
        required_capabilities,
        operations,
    }
}

#[must_use]
pub fn decode(value: &Program) -> Option<(CounterKind, DistributionAmount)> {
    let [
        Operation::ConstInt {
            out: KIND,
            value: counter,
        },
        ..,
    ] = value.operations.as_slice()
    else {
        return None;
    };
    let counter = CounterKind::from_runtime_tag(*counter)?;
    let amount = match value.parameters.as_slice() {
        [PLAYER] => DistributionAmount::CreatureDeathsWithLifeGain,
        [PLAYER, SOURCE] => DistributionAmount::DepartedSourceCounters,
        _ => return None,
    };
    (*value == program(counter, amount)).then_some((counter, amount))
}
