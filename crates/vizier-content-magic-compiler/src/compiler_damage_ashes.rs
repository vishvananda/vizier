use super::{
    AbilityAst, BTreeSet, CONTINUATION_VERSION, Capability, EffectRecipient, EffectSpec,
    IR_VERSION, IterationAuthority, NumberExpr, Operation, Program, ProgramKind, ProposalKind,
    RegionKind, Register, SelectorKind, TargetMoveSpec, TargetSpec, TargetSpecPredicate, ValueType,
    ZoneMoveDestination, ZoneMovePlacement,
};
pub(super) fn lower_effects(spec: &crate::AbilitySpec) -> Option<Program> {
    let [target] = spec.targets.as_slice() else {
        return None;
    };
    if target.minimum != 2
        || target.maximum != 2
        || !target.distinct
        || target.predicate != nonartifact_creature_predicate()
    {
        return None;
    }
    let [
        EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(move_targets)),
        EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
            kind: (),
            amount: NumberExpr::Constant(5),
            recipient: EffectRecipient::AbilityController,
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let is_exile = |movement: &TargetMoveSpec| {
        movement.granted.is_none()
            && !movement.exile_on_departure
            && movement.destination
                == ZoneMoveDestination::SharedRegion {
                    region: RegionKind::Exile,
                    placement: ZoneMovePlacement::Top,
                }
    };
    is_exile(move_targets).then_some(program())
}

pub(crate) fn exile_two_then_damage_controller() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::spell_effects(
            vec![TargetSpec {
                count_binding: crate::TargetCountBinding::Fixed,
                minimum: 2,
                maximum: 2,
                predicate: nonartifact_creature_predicate(),
                distinct: true,
                chooser: crate::TargetChooser::AbilityController,
            }],
            vec![
                EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(TargetMoveSpec {
                    destination: ZoneMoveDestination::SharedRegion {
                        region: RegionKind::Exile,
                        placement: ZoneMovePlacement::Top,
                    },
                    granted: None,
                    optional: false,
                    exile_on_departure: false,
                })),
                EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
                    kind: (),
                    amount: NumberExpr::Constant(5),
                    recipient: EffectRecipient::AbilityController,
                }),
            ],
            None,
        ),
        "spell.exile_two_nonartifact_creatures_damage_controller",
        "zone.exile_two_nonartifact_creatures_damage_controller",
    )
}

fn nonartifact_creature_predicate() -> TargetSpecPredicate {
    TargetSpecPredicate::PermanentCharacteristics {
        required_types: vec![crate::PermanentType::Creature],
        required_supertypes: Vec::new(),
        required_subtypes: Vec::new(),
        required_keywords: Vec::new(),
        required_colors: Vec::new(),
        excluded_types: vec![crate::PermanentType::Artifact],
        excluded_colors: Vec::new(),
        excluded_supertypes: Vec::new(),
        excluded_subtypes: Vec::new(),
        excluded_keywords: Vec::new(),
        controller: crate::TargetSpecControllerRelation::Any,
        owner: crate::TargetSpecOwnerRelation::Any,
        nontoken: false,
        attacking: None,
        exclude_source: false,
        comparisons: Vec::new(),
    }
}

fn program() -> Program {
    // Spell inputs bind target parameters before the spell controller. These
    // two parameters consume the required choices; the selected target set
    // below remains the source of truth at resolution, so an illegal target
    // is omitted without fizzling the spell while another remains legal.
    let first_chosen_target = Register::new(0, ValueType::Target);
    let second_chosen_target = Register::new(1, ValueType::Target);
    let ability = Register::new(2, ValueType::Ability);
    let controller = Register::new(3, ValueType::Player);
    let group = Register::new(4, ValueType::Int);
    let targets = Register::new(5, ValueType::TargetSet);
    let target = Register::new(6, ValueType::Target);
    let exile = Register::new(7, ValueType::Region);
    let damage = Register::new(8, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![
            first_chosen_target,
            second_chosen_target,
            ability,
            controller,
        ],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::RegionQuery,
            Capability::ZoneMoveProposal,
            Capability::DamageProposal,
        ]),
        operations: vec![
            Operation::ConstInt {
                out: group,
                value: 1,
            },
            Operation::Select {
                out: targets,
                selector: SelectorKind::LegalTargetsInGroup,
                inputs: vec![ability, group],
                maximum: 2,
            },
            Operation::ResolveRegion {
                out: exile,
                kind: RegionKind::Exile,
                owner: None,
            },
            Operation::Simultaneous {
                maximum: 2,
                operations: vec![Operation::ForEach {
                    collection: targets,
                    item: target,
                    maximum: 2,
                    authority: IterationAuthority::FiniteCollection,
                    operations: vec![Operation::ProposeEvent {
                        kind: ProposalKind::ZoneMove,
                        inputs: vec![target, exile, controller],
                    }],
                }],
            },
            Operation::ConstInt {
                out: damage,
                value: 5,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: vec![controller, damage],
            },
            Operation::Return,
        ],
    }
}
