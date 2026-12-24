pub(super) fn lower_tapped_graveyard_exile(
    spec: &crate::AbilitySpec,
) -> Option<vizier_rules::Program> {
    let [
        crate::EffectSpec::Conditional {
            condition: crate::EffectCondition::ObjectIsTapped,
            effect: move_effect,
            otherwise: None,
        },
        crate::EffectSpec::Conditional {
            condition: crate::EffectCondition::ObjectIsTapped,
            effect: untap_effect,
            otherwise: None,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let crate::EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(movement)) =
        move_effect.as_ref()
    else {
        return None;
    };
    if movement.destination
        != (crate::ZoneMoveDestination::SharedRegion {
            region: vizier_rules::RegionKind::Exile,
            placement: crate::ZoneMovePlacement::Top,
        })
        || movement.granted.is_some()
        || movement.exile_on_departure
        || !matches!(
            untap_effect.as_ref(),
            crate::EffectSpec::SetTapped {
                tapped: false,
                recipient: crate::EffectRecipient::Source,
            }
        )
    {
        return None;
    }
    Some(tapped_exile_untap())
}

pub(crate) fn tapped_exile_untap() -> vizier_rules::Program {
    let source = vizier_rules::Register::new(0, vizier_rules::ValueType::Object);
    let target = vizier_rules::Register::new(1, vizier_rules::ValueType::Target);
    let controller = vizier_rules::Register::new(2, vizier_rules::ValueType::Player);
    let ability = vizier_rules::Register::new(3, vizier_rules::ValueType::Ability);
    let tapped = vizier_rules::Register::new(4, vizier_rules::ValueType::Bool);
    let region = vizier_rules::Register::new(5, vizier_rules::ValueType::Region);
    let source_target = vizier_rules::Register::new(6, vizier_rules::ValueType::Target);
    let ordinal = vizier_rules::Register::new(7, vizier_rules::ValueType::Int);
    let grant = vizier_rules::Register::new(8, vizier_rules::ValueType::Bool);
    let exile = vizier_rules::Register::new(9, vizier_rules::ValueType::Bool);
    let untapped = vizier_rules::Register::new(10, vizier_rules::ValueType::Bool);
    vizier_rules::Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: vizier_rules::ProgramKind::Resolution,
        parameters: vec![source, target, controller, ability],
        captures: Vec::new(),
        required_capabilities: std::collections::BTreeSet::from([
            vizier_rules::Capability::TargetValidation,
            vizier_rules::Capability::StateQuery,
            vizier_rules::Capability::RegionQuery,
            vizier_rules::Capability::ZoneMoveProposal,
            vizier_rules::Capability::CoreAction(vizier_rules::ActionKind::RelocateObject),
            vizier_rules::Capability::CoreAction(vizier_rules::ActionKind::SetObjectTapped),
        ]),
        operations: vec![
            vizier_rules::Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            vizier_rules::Operation::Query {
                out: tapped,
                kind: vizier_rules::QueryKind::ObjectIsTapped,
                inputs: vec![source],
            },
            vizier_rules::Operation::If {
                condition: tapped,
                then_operations: vec![
                    vizier_rules::Operation::ResolveRegion {
                        out: region,
                        kind: vizier_rules::RegionKind::Exile,
                        owner: None,
                    },
                    vizier_rules::Operation::ConstInt {
                        out: ordinal,
                        value: 0,
                    },
                    vizier_rules::Operation::ConstBool {
                        out: grant,
                        value: false,
                    },
                    vizier_rules::Operation::ConstBool {
                        out: exile,
                        value: false,
                    },
                    vizier_rules::Operation::ApplyAction {
                        kind: vizier_rules::ActionKind::RelocateObject,
                        inputs: vec![target, region, controller, ability, ordinal, grant, exile],
                        continuation_slot: None,
                        item_bound: 1,
                    },
                    vizier_rules::Operation::AsTarget {
                        out: source_target,
                        input: source,
                    },
                    vizier_rules::Operation::ConstBool {
                        out: untapped,
                        value: false,
                    },
                    vizier_rules::Operation::ApplyAction {
                        kind: vizier_rules::ActionKind::SetObjectTapped,
                        inputs: vec![source_target, untapped],
                        continuation_slot: None,
                        item_bound: 1,
                    },
                ],
                else_operations: Vec::new(),
            },
            vizier_rules::Operation::Return,
        ],
    }
}
