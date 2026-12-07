pub(crate) fn targeted_combat_history_destroy() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::spell_effects(
            vec![crate::ability_spec::one(
                crate::TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Creature]),
            )],
            vec![EffectSpec::ScheduleEffect {
                unless_paid: None,
                boundary: ScheduleBoundaryKind::any(
                    vizier_rules::ScheduleStep::ThisTurnEndOfCombat,
                ),
                effect: crate::ScheduledPayload::Resolve(Box::new(
                    EffectSpec::DestroyRelatedObjects {
                        selector: crate::RelatedObjectSetSelector {
                            subject: EffectRecipient::Source,
                            relation: crate::ObjectRelationKind::CombatOpponent,
                            filters: Vec::new(),
                        },
                        regeneration_allowed: true,
                    },
                )),
            }],
            None,
        ),
        "spell.schedule_related_combat_destroy",
        "turn.schedule_related_combat_destroy",
    )
}

fn targeted_related_destroy_program(boundary_value: ScheduleBoundaryKind) -> Program {
    let target = Register::new(0, ValueType::Target);
    let ability = Register::new(1, ValueType::Ability);
    let boundary = Register::new(2, ValueType::ScheduleBoundary);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, ability],
        captures: vec![CaptureSpec {
            tag: SCHEDULED_OBJECT_CAPTURE,
            kind: CaptureKind::LockedTarget,
            value_type: ValueType::Target,
        }],
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CoreAction(ActionKind::ScheduleProgram),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::Capture {
                capture_tag: SCHEDULED_OBJECT_CAPTURE,
                value: target,
            },
            Operation::ConstScheduleBoundary {
                out: boundary,
                value: boundary_value,
            },
            Operation::ApplyAction {
                kind: ActionKind::ScheduleProgram,
                inputs: vec![ability, boundary],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}
