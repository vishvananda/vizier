use vizier_rules::{
    IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation, ProgramKind, ProposalKind, QueryKind,
    Register, SelectorKind, ValueType,
};

use super::decode::ProgramDecoder;
use super::token::RulesTextErrorKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DecodedHandSizeDifference {
    HandSizeMinus(i64),
    ConstantMinusHandSize(i64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct DecodedHandSizeChange {
    pub proposal: ProposalKind,
    pub difference: DecodedHandSizeDifference,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct DecodedSetCounterChange {
    pub counter: crate::CounterKind,
    pub proposal: ProposalKind,
    pub permanent_types: Vec<crate::PermanentType>,
    pub players: bool,
    pub source_controller: bool,
}

type SourceCounterHeader<'a> = (
    Register,
    Option<Register>,
    crate::CounterKind,
    Register,
    &'a [Operation],
);
type SourceCounterObjectSet<'a> = (
    Option<ProposalKind>,
    Vec<crate::PermanentType>,
    &'a [Operation],
);

impl ProgramDecoder<'_> {
    pub(super) fn remove_all_source_counters(
        &self,
    ) -> Result<crate::CounterKind, RulesTextErrorKind> {
        let [source] = self.program.parameters.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "one source-counter clear source",
            ));
        };
        let [
            Operation::ConstInt {
                out: counter_kind,
                value,
            },
            Operation::Query {
                out: current,
                kind: QueryKind::ObjectCounterCount,
                inputs: query_inputs,
            },
            Operation::CheckedNegate { out: amount, input },
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs: proposal_inputs,
            },
            Operation::Return,
        ] = self.program.operations.as_slice()
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "source-counter clear operations",
            ));
        };
        let counter = crate::CounterKind::from_runtime_tag(*value).ok_or(
            RulesTextErrorKind::InvalidProgramShape("source-counter clear kind"),
        )?;
        if self.program.kind != ProgramKind::TriggerResolution
            || !self.program.captures.is_empty()
            || source.value_type != ValueType::Target
            || counter_kind.value_type != ValueType::Int
            || current.value_type != ValueType::Int
            || amount.value_type != ValueType::Int
            || query_inputs.as_slice() != [*source, *counter_kind]
            || *input != *current
            || proposal_inputs.as_slice() != [*source, *counter_kind, *amount]
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "source-counter clear operands",
            ));
        }
        Ok(counter)
    }

    pub(super) fn source_did_not_attack(&self) -> Result<(), RulesTextErrorKind> {
        (*self.program == crate::source_did_not_attack_condition())
            .then_some(())
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "source attack condition",
            ))
    }

    pub(super) fn hand_size_change(&self) -> Result<DecodedHandSizeChange, RulesTextErrorKind> {
        let [player] = self.program.parameters.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "one hand-size change player",
            ));
        };
        let [
            Operation::Query {
                out: hand_size,
                kind: QueryKind::PlayerHandSize,
                inputs: query_inputs,
            },
            Operation::ConstInt {
                out: constant,
                value,
            },
            Operation::CheckedSubtractFloorZero {
                out: amount,
                left,
                right,
            },
            Operation::ProposeEvent {
                kind: proposal,
                inputs: proposal_inputs,
            },
            Operation::Return,
        ] = self.program.operations.as_slice()
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "typed hand-size subtraction and player change",
            ));
        };
        if self.program.kind != ProgramKind::TriggerResolution
            || !self.program.captures.is_empty()
            || player.value_type != ValueType::Player
            || hand_size.value_type != ValueType::Int
            || constant.value_type != ValueType::Int
            || amount.value_type != ValueType::Int
            || query_inputs.as_slice() != [*player]
            || proposal_inputs.as_slice() != [*player, *amount]
            || *value < 0
            || !matches!(proposal, ProposalKind::Damage | ProposalKind::LifeChange)
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "typed hand-size change operands",
            ));
        }
        let difference = if left == hand_size && right == constant {
            DecodedHandSizeDifference::HandSizeMinus(*value)
        } else if left == constant && right == hand_size {
            DecodedHandSizeDifference::ConstantMinusHandSize(*value)
        } else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "hand-size subtraction direction",
            ));
        };
        Ok(DecodedHandSizeChange {
            proposal: *proposal,
            difference,
        })
    }

    pub(super) fn set_change_by_source_counters(
        &self,
    ) -> Result<DecodedSetCounterChange, RulesTextErrorKind> {
        let (source, controller_parameter, counter, amount, mut cursor) =
            source_counter_header(self)?;
        let (mut proposal, permanent_types, object_cursor) =
            source_counter_object_set(cursor, amount)?;
        cursor = object_cursor;
        let mut source_controller = false;
        let players = false;
        if let [
            Operation::Query {
                out: controller,
                kind: QueryKind::TargetController,
                inputs: controller_inputs,
            },
            Operation::ProposeEvent {
                kind,
                inputs: proposal_inputs,
            },
            tail @ ..,
        ] = cursor
        {
            if controller.value_type != ValueType::Player
                || controller_inputs.as_slice() != [source]
                || *kind != ProposalKind::LifeChange
                || proposal_inputs.as_slice() != [*controller, amount]
                || proposal.is_some()
                || !permanent_types.is_empty()
                || players
            {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "typed source-counter controller change operands",
                ));
            }
            proposal = Some(*kind);
            source_controller = true;
            cursor = tail;
        }
        if let Some(controller) = controller_parameter
            && let [
                Operation::ProposeEvent {
                    kind,
                    inputs: proposal_inputs,
                },
                tail @ ..,
            ] = cursor
        {
            if *kind != ProposalKind::LifeChange
                || proposal_inputs.as_slice() != [controller, amount]
                || proposal.is_some()
                || !permanent_types.is_empty()
                || players
            {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "typed source-counter controller change operands",
                ));
            }
            proposal = Some(*kind);
            source_controller = true;
            cursor = tail;
        }
        let (new_proposal, players, tail) = source_counter_player_set(cursor, amount, proposal)?;
        proposal = new_proposal;
        cursor = tail;
        if !matches!(cursor, [Operation::Return]) {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "source-counter set change terminator",
            ));
        }
        Ok(DecodedSetCounterChange {
            counter,
            proposal: proposal.ok_or(RulesTextErrorKind::InvalidProgramShape(
                "source-counter change recipient",
            ))?,
            permanent_types,
            players,
            source_controller,
        })
    }
}

fn source_counter_header<'a>(
    decoder: &ProgramDecoder<'a>,
) -> Result<SourceCounterHeader<'a>, RulesTextErrorKind> {
    let (source, controller_parameter) = match decoder.program.parameters.as_slice() {
        [source] => (*source, None),
        [source, controller] if controller.value_type == ValueType::Player => {
            (*source, Some(*controller))
        }
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "source-counter player-change parameters",
            ));
        }
    };
    let [
        Operation::ConstInt {
            out: counter_kind,
            value: counter_tag,
        },
        Operation::Query {
            out: amount,
            kind: QueryKind::ObjectCounterCount,
            inputs: counter_inputs,
        },
        rest @ ..,
    ] = decoder.program.operations.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source-counter player-set change sequence",
        ));
    };
    if !matches!(
        decoder.program.kind,
        ProgramKind::TriggerResolution | ProgramKind::Resolution
    ) || !decoder.program.captures.is_empty()
        || source.value_type != ValueType::Target
        || counter_kind.value_type != ValueType::Int
        || amount.value_type != ValueType::Int
        || counter_inputs.as_slice() != [source, *counter_kind]
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "typed source-counter player-set change operands",
        ));
    }
    let counter = crate::CounterKind::from_runtime_tag(*counter_tag).ok_or(
        RulesTextErrorKind::InvalidProgramShape("registered source counter kind"),
    )?;
    Ok((source, controller_parameter, counter, *amount, rest))
}

fn source_counter_object_set(
    mut cursor: &[Operation],
    amount: Register,
) -> Result<SourceCounterObjectSet<'_>, RulesTextErrorKind> {
    let mut proposal = None;
    let mut permanent_types = Vec::new();
    if let [
        Operation::ResolveRegion {
            out: battlefield,
            kind: vizier_rules::RegionKind::Battlefield,
            owner: None,
        },
        Operation::ConstInt {
            out: type_mask,
            value: mask,
        },
        Operation::Select {
            out: objects,
            selector: SelectorKind::ObjectsInRegionByCardType,
            inputs: object_inputs,
            maximum: object_maximum,
        },
        Operation::ForEach {
            collection,
            item: object,
            maximum: iteration_maximum,
            authority: IterationAuthority::FiniteCollection,
            operations,
        },
        tail @ ..,
    ] = cursor
    {
        let [
            Operation::ProposeEvent {
                kind,
                inputs: proposal_inputs,
            },
        ] = operations.as_slice()
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "one object-set counter change proposal",
            ));
        };
        if battlefield.value_type != ValueType::Region
            || type_mask.value_type != ValueType::Int
            || objects.value_type != ValueType::ObjectSet
            || object.value_type != ValueType::Object
            || object_inputs.as_slice() != [*battlefield, *type_mask]
            || *object_maximum != MAXIMUM_BOUNDED_ITEMS
            || collection != objects
            || *iteration_maximum != MAXIMUM_BOUNDED_ITEMS
            || proposal_inputs.as_slice() != [*object, amount]
            || *kind != ProposalKind::Damage
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "typed source-counter object-set change operands",
            ));
        }
        let mask = u8::try_from(*mask).map_err(|_| {
            RulesTextErrorKind::InvalidProgramShape("registered permanent-type mask")
        })?;
        permanent_types = crate::PermanentType::ALL
            .into_iter()
            .filter(|permanent_type| mask & permanent_type.runtime_bit() != 0)
            .collect();
        if permanent_types.is_empty()
            || permanent_types.iter().fold(0_u8, |value, permanent_type| {
                value | permanent_type.runtime_bit()
            }) != mask
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "registered permanent-type mask",
            ));
        }
        proposal = Some(*kind);
        cursor = tail;
    }
    Ok((proposal, permanent_types, cursor))
}

fn source_counter_player_set(
    cursor: &[Operation],
    amount: Register,
    proposal: Option<ProposalKind>,
) -> Result<(Option<ProposalKind>, bool, &[Operation]), RulesTextErrorKind> {
    if let [
        Operation::Select {
            out: player_set,
            selector: SelectorKind::PlayersInTurnOrder,
            inputs: player_inputs,
            maximum: player_maximum,
        },
        Operation::ForEach {
            collection,
            item: player,
            maximum: iteration_maximum,
            authority: IterationAuthority::FiniteCollection,
            operations,
        },
        tail @ ..,
    ] = cursor
    {
        let [
            Operation::ProposeEvent {
                kind,
                inputs: proposal_inputs,
            },
        ] = operations.as_slice()
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "one player-set counter change proposal",
            ));
        };
        if player_set.value_type != ValueType::PlayerSet
            || player.value_type != ValueType::Player
            || !player_inputs.is_empty()
            || *player_maximum != MAXIMUM_BOUNDED_ITEMS
            || collection != player_set
            || *iteration_maximum != MAXIMUM_BOUNDED_ITEMS
            || proposal_inputs.as_slice() != [*player, amount]
            || !matches!(kind, ProposalKind::Damage | ProposalKind::LifeChange)
            || proposal.is_some_and(|existing| existing != *kind)
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "typed source-counter player-set change operands",
            ));
        }
        return Ok((Some(*kind), true, tail));
    }
    Ok((proposal, false, cursor))
}
