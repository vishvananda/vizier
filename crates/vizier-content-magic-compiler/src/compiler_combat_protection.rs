use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, DurationKind,
    IR_VERSION, IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind,
    Register, SelectorKind, ValueType,
};

use crate::{
    AbilityAst, CombatParticipationRole, DamagePreventionAmount, DamagePreventionRider,
    DamagePreventionSubject, DamageSourceSpec, EffectSpec, PermanentType, PreventedDamageKind,
};

pub(crate) fn combat_participants_protection() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::spell_effects(
            Vec::new(),
            vec![
                EffectSpec::SetChosenObjectsTapped {
                    tapped: Some(true),
                    selector: None,
                    combat_roles: vec![CombatParticipationRole::Blocker],
                    restrict_next_untap: false,
                },
                EffectSpec::Primitive(crate::EffectPrimitive::PreventDamage {
                    amount: DamagePreventionAmount::All,
                    subject: DamagePreventionSubject::All,
                    source: DamageSourceSpec::Any,
                    kind: PreventedDamageKind::Combat,
                    rider: DamagePreventionRider::None,
                }),
                EffectSpec::SetChosenObjectsTapped {
                    tapped: None,
                    selector: None,
                    combat_roles: vec![
                        CombatParticipationRole::Attacker,
                        CombatParticipationRole::Blocker,
                    ],
                    restrict_next_untap: true,
                },
            ],
            None,
        ),
        "spell.combat_participants_protection",
        "combat.participants_protection",
    )
}

pub(super) fn lower_effect(spec: &crate::AbilitySpec) -> Option<Program> {
    if matches!(
        spec.effects.as_slice(),
        [
            EffectSpec::SetChosenObjectsTapped {
                tapped: Some(true),
                selector: None,
                combat_roles: tap_roles,
                restrict_next_untap: false,
            },
            EffectSpec::Primitive(crate::EffectPrimitive::PreventDamage {
                amount: DamagePreventionAmount::All,
                subject: DamagePreventionSubject::All,
                source: DamageSourceSpec::Any,
                kind: PreventedDamageKind::Combat,
                rider: DamagePreventionRider::None,
            }),
            EffectSpec::SetChosenObjectsTapped {
                tapped: None,
                selector: None,
                combat_roles: untap_roles,
                restrict_next_untap: true,
            },
        ] if tap_roles == &[CombatParticipationRole::Blocker]
            && untap_roles == &[CombatParticipationRole::Attacker, CombatParticipationRole::Blocker]
    ) {
        return Some(combat_participants_protection_program());
    }
    let [effect] = spec.effects.as_slice() else {
        return None;
    };
    match effect {
        EffectSpec::SetChosenObjectsTapped {
            tapped: Some(tapped),
            selector: None,
            combat_roles,
            restrict_next_untap: false,
        } if combat_roles.len() == 1 => Some(set_role_tapped_program(combat_roles[0], *tapped)),
        EffectSpec::SetChosenObjectsTapped {
            tapped: None,
            selector: None,
            combat_roles,
            restrict_next_untap: true,
        } if !combat_roles.is_empty() => Some(restrict_role_untap_program(combat_roles)),
        _ => None,
    }
}

fn combat_participants_protection_program() -> Program {
    let region = Register::new(0, ValueType::Region);
    let mask = Register::new(1, ValueType::Int);
    let objects = Register::new(2, ValueType::ObjectSet);
    let selected = Register::new(3, ValueType::ObjectSet);
    let object = Register::new(4, ValueType::Object);
    let target = Register::new(5, ValueType::Target);
    let tapped = Register::new(6, ValueType::Bool);
    let mut operations = role_selector_operations(
        CombatParticipationRole::Blocker,
        region,
        mask,
        objects,
        selected,
    );
    operations.extend([
        Operation::ConstBool {
            out: tapped,
            value: true,
        },
        Operation::ForEach {
            collection: selected,
            item: object,
            maximum: MAXIMUM_BOUNDED_ITEMS,
            authority: IterationAuthority::FiniteCollection,
            operations: vec![
                Operation::AsTarget {
                    out: target,
                    input: object,
                },
                Operation::ApplyAction {
                    kind: ActionKind::SetObjectTapped,
                    inputs: vec![target, tapped],
                    continuation_slot: None,
                    item_bound: 1,
                },
            ],
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateCombatDamagePrevention,
            inputs: Vec::new(),
            continuation_slot: None,
            item_bound: 1,
        },
    ]);
    for (index, role) in [
        CombatParticipationRole::Attacker,
        CombatParticipationRole::Blocker,
    ]
    .into_iter()
    .enumerate()
    {
        let base = 7_u16 + u16::try_from(index).expect("two combat roles") * 7;
        let region = Register::new(base, ValueType::Region);
        let mask = Register::new(base + 1, ValueType::Int);
        let objects = Register::new(base + 2, ValueType::ObjectSet);
        let selected = Register::new(base + 3, ValueType::ObjectSet);
        let object = Register::new(base + 4, ValueType::Object);
        let target = Register::new(base + 5, ValueType::Target);
        let duration = Register::new(base + 6, ValueType::Duration);
        operations.extend(role_selector_operations(
            role, region, mask, objects, selected,
        ));
        operations.push(Operation::ForEach {
            collection: selected,
            item: object,
            maximum: MAXIMUM_BOUNDED_ITEMS,
            authority: IterationAuthority::FiniteCollection,
            operations: vec![
                Operation::AsTarget {
                    out: target,
                    input: object,
                },
                Operation::ConstDuration {
                    out: duration,
                    value: vizier_rules::CONTROLLER_UNTAP_PLACEHOLDER_DURATION,
                },
                Operation::ApplyAction {
                    kind: ActionKind::RestrictObjectUntap,
                    inputs: vec![target, duration],
                    continuation_slot: None,
                    item_bound: 1,
                },
            ],
        });
    }
    operations.push(Operation::Return);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::RegionQuery,
            Capability::CandidateSelection,
            Capability::CoreAction(ActionKind::SetObjectTapped),
            Capability::CoreAction(ActionKind::CreateCombatDamagePrevention),
            Capability::CoreAction(ActionKind::RestrictObjectUntap),
        ]),
        operations,
    }
}

fn role_selector_operations(
    role: CombatParticipationRole,
    region: Register,
    mask: Register,
    objects: Register,
    selected: Register,
) -> Vec<Operation> {
    let selector = match role {
        CombatParticipationRole::Attacker => SelectorKind::ObjectsInSetAttacking,
        CombatParticipationRole::Blocker => SelectorKind::ObjectsInSetBlocking,
    };
    vec![
        Operation::ResolveRegion {
            out: region,
            kind: vizier_rules::RegionKind::Battlefield,
            owner: None,
        },
        Operation::ConstInt {
            out: mask,
            value: i64::from(PermanentType::Creature.runtime_bit()),
        },
        Operation::Select {
            out: objects,
            selector: SelectorKind::ObjectsInRegionByCardType,
            inputs: vec![region, mask],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Select {
            out: selected,
            selector,
            inputs: vec![objects],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
    ]
}

fn set_role_tapped_program(role: CombatParticipationRole, tapped_value: bool) -> Program {
    let region = Register::new(0, ValueType::Region);
    let mask = Register::new(1, ValueType::Int);
    let objects = Register::new(2, ValueType::ObjectSet);
    let selected = Register::new(3, ValueType::ObjectSet);
    let object = Register::new(4, ValueType::Object);
    let target = Register::new(5, ValueType::Target);
    let tapped = Register::new(6, ValueType::Bool);
    let mut operations = role_selector_operations(role, region, mask, objects, selected);
    operations.extend([
        Operation::ConstBool {
            out: tapped,
            value: tapped_value,
        },
        Operation::ForEach {
            collection: selected,
            item: object,
            maximum: MAXIMUM_BOUNDED_ITEMS,
            authority: IterationAuthority::FiniteCollection,
            operations: vec![
                Operation::AsTarget {
                    out: target,
                    input: object,
                },
                Operation::ApplyAction {
                    kind: ActionKind::SetObjectTapped,
                    inputs: vec![target, tapped],
                    continuation_slot: None,
                    item_bound: 1,
                },
            ],
        },
        Operation::Return,
    ]);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::RegionQuery,
            Capability::CandidateSelection,
            Capability::CoreAction(ActionKind::SetObjectTapped),
        ]),
        operations,
    }
}

fn restrict_role_untap_program(roles: &[CombatParticipationRole]) -> Program {
    let ability = Register::new(0, ValueType::Ability);
    let mut operations = Vec::new();
    for (index, role) in roles.iter().copied().enumerate() {
        let base = 1_u16
            .checked_add(u16::try_from(index).expect("bounded combat roles") * 8)
            .expect("combat role registers");
        let region = Register::new(base, ValueType::Region);
        let mask = Register::new(base + 1, ValueType::Int);
        let objects = Register::new(base + 2, ValueType::ObjectSet);
        let selected = Register::new(base + 3, ValueType::ObjectSet);
        let object = Register::new(base + 4, ValueType::Object);
        let target = Register::new(base + 5, ValueType::Target);
        let duration = Register::new(base + 6, ValueType::Duration);
        operations.extend(role_selector_operations(
            role, region, mask, objects, selected,
        ));
        operations.push(Operation::ForEach {
            collection: selected,
            item: object,
            maximum: MAXIMUM_BOUNDED_ITEMS,
            authority: IterationAuthority::FiniteCollection,
            operations: vec![
                Operation::AsTarget {
                    out: target,
                    input: object,
                },
                Operation::Capture {
                    capture_tag: vizier_content_magic::UNTAP_STEP_RESTRICTION_TARGET_CAPTURE,
                    value: target,
                },
                Operation::ConstDuration {
                    out: duration,
                    value: DurationKind::UntilNextStep {
                        player: vizier_rules::DurationPlayer::EffectController,
                        step: vizier_rules::DurationStep::Upkeep,
                    },
                },
                Operation::ApplyAction {
                    kind: ActionKind::CreateReplacementEffect,
                    inputs: vec![ability, duration],
                    continuation_slot: None,
                    item_bound: 1,
                },
            ],
        });
    }
    operations.push(Operation::Return);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![ability],
        captures: vec![CaptureSpec {
            tag: vizier_content_magic::UNTAP_STEP_RESTRICTION_TARGET_CAPTURE,
            kind: CaptureKind::LockedTarget,
            value_type: ValueType::Target,
        }],
        required_capabilities: BTreeSet::from([
            Capability::RegionQuery,
            Capability::CandidateSelection,
            Capability::CoreAction(ActionKind::CreateReplacementEffect),
        ]),
        operations,
    }
}
