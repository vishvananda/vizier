fn lower_exile_target_and_gain_life(spec: &crate::AbilitySpec) -> Option<Program> {
    if !matches!(spec.kind, AbilityKind::Spell | AbilityKind::Activated) {
        return None;
    }
    let [
        EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(movement)),
        EffectSpec::Primitive(crate::EffectPrimitive::LifeGain {
            amount: crate::NumberExpr::Constant(amount),
            recipient: crate::EffectRecipient::AbilityController,
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if movement.destination
        != (ZoneMoveDestination::SharedRegion {
            region: RegionKind::Exile,
            placement: ZoneMovePlacement::Top,
        })
        || movement.granted.is_some()
        || movement.exile_on_departure
    {
        return None;
    }
    let target = Register::new(0, ValueType::Target);
    let controller = Register::new(1, ValueType::Player);
    let ability = Register::new(2, ValueType::Ability);
    let region = Register::new(3, ValueType::Region);
    let ordinal = Register::new(4, ValueType::Int);
    let grant = Register::new(5, ValueType::Bool);
    let exile = Register::new(6, ValueType::Bool);
    let life = Register::new(7, ValueType::Int);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, controller, ability],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::RegionQuery,
            Capability::ZoneMoveProposal,
            Capability::LifeChangeProposal,
            Capability::CoreAction(ActionKind::RelocateObject),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ResolveRegion {
                out: region,
                kind: RegionKind::Exile,
                owner: None,
            },
            Operation::ConstInt {
                out: ordinal,
                value: 0,
            },
            Operation::ConstBool {
                out: grant,
                value: false,
            },
            Operation::ConstBool {
                out: exile,
                value: false,
            },
            Operation::ApplyAction {
                kind: ActionKind::RelocateObject,
                inputs: vec![target, region, controller, ability, ordinal, grant, exile],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::ConstInt {
                out: life,
                value: *amount,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![controller, life],
            },
            Operation::Return,
        ],
    })
}

pub(super) fn captured_player_amount_effect_trigger(proposal: ProposalKind) -> Program {
    let player = Register::new(0, ValueType::Player);
    let amount = Register::new(1, ValueType::Int);
    let capability = match proposal {
        ProposalKind::Damage => Capability::DamageProposal,
        ProposalKind::LifeChange => Capability::LifeChangeProposal,
        _ => unreachable!("captured player amount must change life or deal damage"),
    };
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player, amount],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([capability]),
        operations: vec![
            Operation::ProposeEvent {
                kind: proposal,
                inputs: vec![player, amount],
            },
            Operation::Return,
        ],
    }
}

