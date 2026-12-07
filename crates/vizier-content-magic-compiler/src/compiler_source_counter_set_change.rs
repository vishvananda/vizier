fn set_change_by_source_counters_program(
    counter: CounterKind,
    proposal: ProposalKind,
    permanent_types: &[crate::PermanentType],
    players: bool,
    kind: ProgramKind,
) -> Option<Program> {
    if permanent_types.is_empty()
        && !players
        && !matches!(proposal, ProposalKind::LifeChange | ProposalKind::Damage)
    {
        return None;
    }
    if !permanent_types.is_empty() && proposal != ProposalKind::Damage {
        return None;
    }
    let source = Register::new(0, ValueType::Target);
    let counter_kind = Register::new(1, ValueType::Int);
    let amount = Register::new(2, ValueType::Int);
    let battlefield = Register::new(3, ValueType::Region);
    let type_mask = Register::new(4, ValueType::Int);
    let objects = Register::new(5, ValueType::ObjectSet);
    let object = Register::new(6, ValueType::Object);
    let player_set = Register::new(7, ValueType::PlayerSet);
    let player = Register::new(8, ValueType::Player);
    let controller = Register::new(9, ValueType::Player);
    let proposal_capability = match proposal {
        ProposalKind::Damage => Capability::DamageProposal,
        ProposalKind::LifeChange => Capability::LifeChangeProposal,
        _ => return None,
    };
    let mut required_capabilities = BTreeSet::from([Capability::StateQuery, proposal_capability]);
    if !permanent_types.is_empty() || players {
        required_capabilities.insert(Capability::CandidateSelection);
    }
    let mut operations = vec![
        Operation::ConstInt {
            out: counter_kind,
            value: counter.runtime_tag(),
        },
        Operation::Query {
            out: amount,
            kind: QueryKind::ObjectCounterCount,
            inputs: vec![source, counter_kind],
        },
    ];
    if !permanent_types.is_empty() {
        required_capabilities.insert(Capability::RegionQuery);
        operations.extend([
            Operation::ResolveRegion {
                out: battlefield,
                kind: vizier_rules::RegionKind::Battlefield,
                owner: None,
            },
            Operation::ConstInt {
                out: type_mask,
                value: i64::from(permanent_types.iter().fold(0_u8, |mask, permanent_type| {
                    mask | permanent_type.runtime_bit()
                })),
            },
            Operation::Select {
                out: objects,
                selector: SelectorKind::ObjectsInRegionByCardType,
                inputs: vec![battlefield, type_mask],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ForEach {
                collection: objects,
                item: object,
                maximum: MAXIMUM_BOUNDED_ITEMS,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![Operation::ProposeEvent {
                    kind: proposal,
                    inputs: vec![object, amount],
                }],
            },
        ]);
    }
    if players {
        operations.extend([
            Operation::Select {
                out: player_set,
                selector: SelectorKind::PlayersInTurnOrder,
                inputs: Vec::new(),
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ForEach {
                collection: player_set,
                item: player,
                maximum: MAXIMUM_BOUNDED_ITEMS,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![Operation::ProposeEvent {
                    kind: proposal,
                    inputs: vec![player, amount],
                }],
            },
        ]);
    }
    if permanent_types.is_empty() && !players {
        operations.push(Operation::ProposeEvent {
            kind: proposal,
            inputs: vec![controller, amount],
        });
    }
    operations.push(Operation::Return);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters: if permanent_types.is_empty() && !players {
            vec![source, controller]
        } else {
            vec![source]
        },
        captures: Vec::new(),
        required_capabilities,
        operations,
    })
}

include!("compiler_source_counter_death_history_program.rs");

#[cfg(test)]
#[path = "compiler_source_counters_tests.rs"]
mod tests;
