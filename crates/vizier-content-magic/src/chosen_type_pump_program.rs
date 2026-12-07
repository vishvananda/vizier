use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, Capability, CaptureKind, CaptureSpec, DecisionKind, DurationKind,
    IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind, RegionKind,
    Register, SelectorKind, ValueType,
};

/// The canonical typed resolution program for a chosen creature-type bonus.
#[must_use]
pub fn chosen_type_pump_program(
    power: i64,
    toughness: i64,
    keyword: Option<crate::GrantedKeyword>,
) -> Program {
    let player = Register::new(0, ValueType::Player);
    let ability = Register::new(1, ValueType::Ability);
    let options = Register::new(2, ValueType::DecisionOptionSet);
    let subtype = Register::new(3, ValueType::Subtype);
    let region = Register::new(4, ValueType::Region);
    let types = Register::new(5, ValueType::Int);
    let creatures = Register::new(6, ValueType::ObjectSet);
    let controlled = Register::new(7, ValueType::ObjectSet);
    let selected = Register::new(8, ValueType::ObjectSet);
    let object = Register::new(9, ValueType::Object);
    let target = Register::new(10, ValueType::Target);
    let power_reg = Register::new(11, ValueType::Int);
    let toughness_reg = Register::new(12, ValueType::Int);
    let keyword_reg = Register::new(13, ValueType::Int);
    let duration = Register::new(14, ValueType::Duration);
    let mut body = vec![
        Operation::AsTarget {
            out: target,
            input: object,
        },
        Operation::ConstInt {
            out: power_reg,
            value: power,
        },
        Operation::ConstInt {
            out: toughness_reg,
            value: toughness,
        },
        Operation::Capture {
            capture_tag: 0,
            value: target,
        },
        Operation::Capture {
            capture_tag: 1,
            value: power_reg,
        },
        Operation::Capture {
            capture_tag: 2,
            value: toughness_reg,
        },
    ];
    if let Some(keyword) = keyword {
        body.extend([
            Operation::ConstInt {
                out: keyword_reg,
                value: keyword.runtime_tag(),
            },
            Operation::Capture {
                capture_tag: 3,
                value: keyword_reg,
            },
        ]);
    }
    body.extend([
        Operation::ConstDuration {
            out: duration,
            value: DurationKind::UntilEndOfTurn,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs: vec![ability, duration],
            continuation_slot: None,
            item_bound: 1,
        },
    ]);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player, ability],
        captures: if keyword.is_some() {
            captures(true)
        } else {
            captures(false)
        },
        required_capabilities: BTreeSet::from([
            Capability::RegionQuery,
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
        ]),
        operations: vec![
            Operation::Select {
                out: options,
                selector: SelectorKind::CreatureTypeOptions,
                inputs: vec![],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Choose {
                out: subtype,
                player,
                options,
                kind: DecisionKind::CreatureType,
                continuation_slot: 0,
                maximum: 1,
            },
            Operation::ResolveRegion {
                out: region,
                kind: RegionKind::Battlefield,
                owner: None,
            },
            Operation::ConstInt {
                out: types,
                value: i64::from(crate::PermanentType::Creature.runtime_bit()),
            },
            Operation::Select {
                out: creatures,
                selector: SelectorKind::ObjectsInRegionByCardType,
                inputs: vec![region, types],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Select {
                out: controlled,
                selector: SelectorKind::ObjectsInSetControlledByPlayer,
                inputs: vec![creatures, player],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Select {
                out: selected,
                selector: SelectorKind::ObjectsInSetWithSubtype,
                inputs: vec![controlled, subtype],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ForEach {
                collection: selected,
                item: object,
                maximum: MAXIMUM_BOUNDED_ITEMS,
                authority: IterationAuthority::FiniteCollection,
                operations: body,
            },
            Operation::Return,
        ],
    }
}

fn captures(keyword: bool) -> Vec<CaptureSpec> {
    let mut captures = vec![CaptureSpec {
        tag: 0,
        kind: CaptureKind::LockedTarget,
        value_type: ValueType::Target,
    }];
    captures.extend((1..=if keyword { 3 } else { 2 }).map(|tag| CaptureSpec {
        tag,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::Int,
    }));
    captures
}
