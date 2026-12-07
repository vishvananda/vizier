pub(super) fn reveal_hand_white_damage() -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::SpellEffects(SpellEffectSpec {
            additional_costs: Vec::new(),
            targets: vec![TargetSpec {
                count_binding: crate::TargetCountBinding::Fixed,
                minimum: 1,
                maximum: 1,
                predicate: TargetSpecPredicate::Player,
                distinct: true,
                chooser: crate::TargetChooser::AbilityController,
            }],
            target_count_cost_increase: None,
            mode_choice: None,
            effects: vec![EffectSpec::RevealTargetHandAndDealDamageForWhiteCards],
            duration: None,
            casting_restriction: None,
            variable_mana_requirement: None,
            variable_maximum: None,
            variable_definition: None,
            resolution_payment: None,
            resolution_sacrifice: None,
            resolution_object_choice: None,
        }),
        "spell.target_hand_white_damage",
        "damage.target_hand_white_count",
    )
}

fn lower_controlled_basic_land_damage(spec: &crate::AbilitySpec) -> Option<Program> {
    let [target_spec] = spec.targets.as_slice() else {
        return None;
    };
    if target_spec.minimum != 1
        || target_spec.maximum != 1
        || !target_spec.distinct
        || !matches!(
            spec.effects.as_slice(),
            [
                EffectSpec::ControlledBasicLandDamage {
                    recipient: EffectRecipient::Target,
                    rounding: None,
                    land_type,
                },
                EffectSpec::ControlledBasicLandDamage {
                    recipient: EffectRecipient::AbilityController,
                    rounding: Some(IntegerDivisionRounding::Ceiling),
                    land_type: second_land_type,
                },
            ] if land_type == second_land_type
        )
    {
        return None;
    }
    let [EffectSpec::ControlledBasicLandDamage { land_type, .. }, _] = spec.effects.as_slice()
    else {
        return None;
    };
    let target = Register::new(0, ValueType::Target);
    let controller = Register::new(1, ValueType::Player);
    let land_type_register = Register::new(2, ValueType::Int);
    let amount = Register::new(3, ValueType::Int);
    let divisor = Register::new(4, ValueType::Int);
    let half = Register::new(5, ValueType::Int);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::StateQuery,
            Capability::DamageProposal,
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ConstInt {
                out: land_type_register,
                value: i64::from(land_type.runtime_bit()),
            },
            Operation::Query {
                out: amount,
                kind: QueryKind::ControlledBasicLandCount,
                inputs: vec![controller, land_type_register],
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: vec![target, amount],
            },
            Operation::ConstInt {
                out: divisor,
                value: 2,
            },
            Operation::CheckedDivide {
                out: half,
                dividend: amount,
                divisor,
                rounding: IntegerDivisionRounding::Ceiling,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: vec![controller, half],
            },
            Operation::Return,
        ],
    })
}

fn target_hand_white_damage_program() -> Program {
    let target = Register::new(0, ValueType::Target);
    let player = Register::new(1, ValueType::Player);
    let hand = Register::new(2, ValueType::Region);
    let cards = Register::new(3, ValueType::ObjectSet);
    let white = Register::new(4, ValueType::Int);
    let white_cards = Register::new(5, ValueType::ObjectSet);
    let viewers = Register::new(6, ValueType::PlayerSet);
    let amount = Register::new(7, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::DamageProposal,
            Capability::RevealProposal,
            Capability::RegionQuery,
            Capability::StateQuery,
            Capability::TargetValidation,
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::Query {
                out: player,
                kind: QueryKind::TargetController,
                inputs: vec![target],
            },
            Operation::ResolveRegion {
                out: hand,
                kind: RegionKind::Hand,
                owner: Some(player),
            },
            Operation::Select {
                out: cards,
                selector: SelectorKind::ObjectsInRegion,
                inputs: vec![hand],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ConstInt {
                out: white,
                value: i64::from(crate::ManaColor::White.runtime_bit()),
            },
            Operation::Select {
                out: white_cards,
                selector: SelectorKind::ObjectsInSetWithColor,
                inputs: vec![cards, white],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Select {
                out: viewers,
                selector: SelectorKind::PlayersInTurnOrder,
                inputs: Vec::new(),
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Reveal,
                inputs: vec![cards, viewers],
            },
            Operation::Query {
                out: amount,
                kind: QueryKind::ObjectSetSize,
                inputs: vec![white_cards],
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: vec![target, amount],
            },
            Operation::Return,
        ],
    }
}
