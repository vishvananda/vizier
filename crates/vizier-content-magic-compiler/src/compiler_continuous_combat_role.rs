use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, ContributionKind, IR_VERSION, Operation, Program,
    ProgramKind, Register, RestrictionKind, ValueType,
};

use super::{
    COMBINED_KEYWORD_CAPTURE, POWER_CAPTURE, TARGET_CAPTURE, TOUGHNESS_CAPTURE,
    combined_pump_keyword_captures, duration_kind, effect_captures, recipient_capture,
    scalar_register, target_effect_captures, target_resolution, value_captures,
};
use crate::{
    AbilitySpec, CombatCountSpec, CombatParticipationRole, EffectDuration, EffectRecipient,
    EffectSpec, NumberExpr, NumberVariable,
};

pub(crate) fn related_keyword_resolution(
    keyword: crate::GrantedKeyword,
    selector: &crate::RelatedObjectSetSelector,
    duration: &EffectDuration,
    kind: ProgramKind,
) -> Program {
    if selector.subject == EffectRecipient::AttachedObject {
        return vizier_content_magic::attached_type_grant::resolution(
            keyword,
            selector.relation,
            &duration_kind(duration.clone()),
            kind,
        );
    }
    let source = Register::new(0, ValueType::Object);
    let ability = Register::new(1, ValueType::Ability);
    let relation = Register::new(2, ValueType::Int);
    let objects = Register::new(3, ValueType::ObjectSet);
    let object = Register::new(4, ValueType::Object);
    let target = Register::new(5, ValueType::Target);
    let keyword_register = Register::new(6, ValueType::Int);
    let duration_register = Register::new(7, ValueType::Duration);
    debug_assert_eq!(selector.subject, EffectRecipient::Source);
    debug_assert!(selector.filters.is_empty());
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters: vec![source, ability],
        captures: crate::compiler_continuous_captures::target_value_effect_captures(
            crate::compiler_continuous_effect::KEYWORD_CAPTURE,
        ),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: relation,
                value: selector.relation.runtime_tag(),
            },
            Operation::Select {
                out: objects,
                selector: vizier_rules::SelectorKind::RelatedObjectsOfObject,
                inputs: vec![source, relation],
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ForEach {
                collection: objects,
                item: object,
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                authority: vizier_rules::IterationAuthority::FiniteCollection,
                operations: vec![
                    Operation::AsTarget {
                        out: target,
                        input: object,
                    },
                    Operation::ConstInt {
                        out: keyword_register,
                        value: keyword.runtime_tag(),
                    },
                    Operation::Capture {
                        capture_tag: crate::compiler_continuous_effect::TARGET_CAPTURE,
                        value: target,
                    },
                    Operation::Capture {
                        capture_tag: crate::compiler_continuous_effect::KEYWORD_CAPTURE,
                        value: keyword_register,
                    },
                    Operation::ConstDuration {
                        out: duration_register,
                        value: duration_kind((*duration).clone()),
                    },
                    Operation::ApplyAction {
                        kind: ActionKind::CreateContinuousEffect,
                        inputs: vec![ability, duration_register],
                        continuation_slot: None,
                        item_bound: 1,
                    },
                ],
            },
            Operation::Return,
        ],
    }
}

pub(crate) fn rampage_resolution(spec: &AbilitySpec) -> Option<Program> {
    match spec.effects.as_slice() {
        [
            EffectSpec::RampageGrant {
                recipient: EffectRecipient::Target,
                ..
            },
        ]
        | [
            EffectSpec::GrantKeyword {
                recipient: EffectRecipient::Target,
                ..
            },
            EffectSpec::RampageGrant {
                recipient: EffectRecipient::Target,
                ..
            },
        ] => Some(target_resolution(spec.duration.clone()?)),
        _ => None,
    }
}

/// Lowers CR 702.23a: the source gets `amount`/`amount` until end of turn for
/// each creature blocking it beyond the first. The blocker count is read as
/// the trigger resolves, so the program computes it instead of pinning a
/// constant modification.
pub(crate) fn rampage_pump_resolution(amount: i64, duration: EffectDuration) -> Program {
    let source = Register::new(0, ValueType::Object);
    let ability = Register::new(1, ValueType::Ability);
    let relation = Register::new(2, ValueType::Int);
    let blockers = Register::new(3, ValueType::ObjectSet);
    let blocker_count = Register::new(4, ValueType::Int);
    let first = Register::new(5, ValueType::Int);
    let beyond_first = Register::new(6, ValueType::Int);
    let modification = Register::new(7, ValueType::Int);
    let delta = Register::new(8, ValueType::Int);
    let duration_register = Register::new(9, ValueType::Duration);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![source, ability],
        captures: vec![
            recipient_capture(EffectRecipient::Source)
                .expect("source is a characteristic recipient"),
            value_captures()[0],
            value_captures()[1],
        ],
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: relation,
                value: vizier_rules::ObjectRelationKind::CombatOpponent.runtime_tag(),
            },
            Operation::Select {
                out: blockers,
                selector: vizier_rules::SelectorKind::RelatedObjectsOfObject,
                inputs: vec![source, relation],
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Query {
                out: blocker_count,
                kind: vizier_rules::QueryKind::ObjectSetSize,
                inputs: vec![blockers],
            },
            Operation::ConstInt {
                out: first,
                value: 1,
            },
            Operation::CheckedSubtractFloorZero {
                out: beyond_first,
                left: blocker_count,
                right: first,
            },
            Operation::ConstInt {
                out: modification,
                value: amount,
            },
            Operation::CheckedMultiply {
                out: delta,
                left: beyond_first,
                right: modification,
            },
            Operation::Capture {
                capture_tag: TARGET_CAPTURE,
                value: source,
            },
            Operation::Capture {
                capture_tag: POWER_CAPTURE,
                value: delta,
            },
            Operation::Capture {
                capture_tag: TOUGHNESS_CAPTURE,
                value: delta,
            },
            Operation::ConstDuration {
                out: duration_register,
                value: duration_kind(duration),
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateContinuousEffect,
                inputs: vec![ability, duration_register],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

pub(crate) fn source_pump_resolution(
    power: &NumberExpr,
    toughness: &NumberExpr,
    duration: EffectDuration,
    kind: ProgramKind,
) -> Program {
    if *power == NumberExpr::Extension(crate::NumberQuery::ControllerOpponentsAttackedThisCombat)
        && power == toughness
    {
        return vizier_content_magic::melee::resolution(kind, duration_kind(duration));
    }
    let source = Register::new(0, ValueType::Object);
    let ability = Register::new(1, ValueType::Ability);
    let chosen_x = Register::new(2, ValueType::Int);
    let uses_chosen_x = [power, toughness]
        .into_iter()
        .any(|value| matches!(value, NumberExpr::Variable(NumberVariable::ChosenX)));
    let mut parameters = vec![source, ability];
    if uses_chosen_x {
        parameters.push(chosen_x);
    }
    let mut operations = Vec::new();
    let mut next_register = u16::try_from(parameters.len()).expect("source pump parameter count");
    let power = scalar_register(power, chosen_x, &mut next_register, &mut operations);
    let toughness = scalar_register(toughness, chosen_x, &mut next_register, &mut operations);
    let duration_register = Register::new(next_register, ValueType::Duration);
    super::append_stat_resolution(
        &mut operations,
        source,
        power,
        Some(toughness),
        ability,
        (duration_register, duration),
    );
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters,
        captures: vec![
            recipient_capture(EffectRecipient::Source).expect("source capture"),
            value_captures()[0],
            value_captures()[1],
        ],
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::CreateContinuousEffect,
        )]),
        operations,
    }
}

/// Lowers a blocked-trigger modification whose power and toughness are
/// independent constants. This is the typed form for cards that use the
/// blocked-count rider without having the Rampage keyword.
pub(crate) fn blocked_count_pump_resolution(
    power: i64,
    toughness: i64,
    duration: EffectDuration,
) -> Program {
    let source = Register::new(0, ValueType::Object);
    let ability = Register::new(1, ValueType::Ability);
    let relation = Register::new(2, ValueType::Int);
    let blockers = Register::new(3, ValueType::ObjectSet);
    let blocker_count = Register::new(4, ValueType::Int);
    let first = Register::new(5, ValueType::Int);
    let beyond_first = Register::new(6, ValueType::Int);
    let power_modification = Register::new(7, ValueType::Int);
    let power_delta = Register::new(8, ValueType::Int);
    let toughness_modification = Register::new(9, ValueType::Int);
    let toughness_delta = Register::new(10, ValueType::Int);
    let duration_register = Register::new(11, ValueType::Duration);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![source, ability],
        captures: vec![
            recipient_capture(EffectRecipient::Source)
                .expect("source is a characteristic recipient"),
            value_captures()[0],
            value_captures()[1],
        ],
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: relation,
                value: vizier_rules::ObjectRelationKind::CombatOpponent.runtime_tag(),
            },
            Operation::Select {
                out: blockers,
                selector: vizier_rules::SelectorKind::RelatedObjectsOfObject,
                inputs: vec![source, relation],
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Query {
                out: blocker_count,
                kind: vizier_rules::QueryKind::ObjectSetSize,
                inputs: vec![blockers],
            },
            Operation::ConstInt {
                out: first,
                value: 1,
            },
            Operation::CheckedSubtractFloorZero {
                out: beyond_first,
                left: blocker_count,
                right: first,
            },
            Operation::ConstInt {
                out: power_modification,
                value: power,
            },
            Operation::CheckedMultiply {
                out: power_delta,
                left: beyond_first,
                right: power_modification,
            },
            Operation::ConstInt {
                out: toughness_modification,
                value: toughness,
            },
            Operation::CheckedMultiply {
                out: toughness_delta,
                left: beyond_first,
                right: toughness_modification,
            },
            Operation::Capture {
                capture_tag: TARGET_CAPTURE,
                value: source,
            },
            Operation::Capture {
                capture_tag: POWER_CAPTURE,
                value: power_delta,
            },
            Operation::Capture {
                capture_tag: TOUGHNESS_CAPTURE,
                value: toughness_delta,
            },
            Operation::ConstDuration {
                out: duration_register,
                value: duration_kind(duration),
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateContinuousEffect,
                inputs: vec![ability, duration_register],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

pub(crate) fn captured_unblockable_contribution() -> Program {
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: target_effect_captures(),
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::EmitContribution {
                kind: ContributionKind::CantBeBlocked,
                inputs: Vec::new(),
            },
            Operation::Return,
        ],
    }
}

pub(super) fn captured_cant_be_blocked_by_walls_contribution() -> Program {
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: target_effect_captures(),
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::EmitRestriction {
                kind: RestrictionKind::CantBeBlockedByWalls,
                inputs: Vec::new(),
            },
            Operation::Return,
        ],
    }
}

pub(super) fn captured_no_defender_contribution() -> Program {
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: target_effect_captures(),
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::EmitContribution {
                kind: ContributionKind::CanAttackAsThoughNoDefender,
                inputs: Vec::new(),
            },
            Operation::Return,
        ],
    }
}

pub(super) fn captured_regeneration_prohibition_contribution() -> Program {
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: target_effect_captures(),
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::EmitContribution {
                kind: ContributionKind::CantBeRegenerated,
                inputs: Vec::new(),
            },
            Operation::Return,
        ],
    }
}

pub(crate) fn object_set_pump_resolution(
    effect: &EffectSpec,
    duration: EffectDuration,
    kind: ProgramKind,
) -> Program {
    if matches!(
        effect,
        EffectSpec::Primitive(crate::EffectPrimitive::ModifyCharacteristicsOfSet {
            selection: crate::MagicCharacteristicSetSelection { selector: None, .. },
            rider: None,
            ..
        })
    ) {
        return legacy_object_set_pump_resolution(effect, duration, kind);
    }
    let needs_source = object_set_pump_requires_source(effect);
    let uses_controller = object_set_pump_uses_controller(effect);
    let uses_chosen_x = object_set_pump_uses_chosen_x(effect);
    let (parameters, source, controller, ability, next_register) =
        object_set_pump_parameters(needs_source, uses_controller, uses_chosen_x);
    let mut operations = Vec::new();
    let mut has_keyword = false;
    let mut next_register = next_register;
    append_object_set_pump(
        effect,
        ObjectSetPumpAppend {
            duration: &duration,
            source,
            controller,
            ability,
            next_register: &mut next_register,
            operations: &mut operations,
            has_keyword: &mut has_keyword,
        },
    );
    operations.push(Operation::Return);
    object_set_pump_program(kind, parameters, operations, has_keyword)
}

pub(crate) fn object_set_animation_resolution(spec: &AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::AnimateObjectSet {
            power: NumberExpr::Constant(power),
            toughness: NumberExpr::Constant(toughness),
            selector,
            ..
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let duration = spec.duration.clone()?;
    let controller = Register::new(0, ValueType::Player);
    let ability = Register::new(1, ValueType::Ability);
    let mut registers = crate::compiler_object_set::RegisterAllocator::at(2);
    let (mut operations, selected) = crate::compiler_object_set::select_objects(
        selector,
        None,
        Some((EffectRecipient::AbilityController, controller)),
        &mut registers,
    )?;
    let object = registers.next(ValueType::Object);
    let target = registers.next(ValueType::Target);
    let power_register = registers.next(ValueType::Int);
    let toughness_register = registers.next(ValueType::Int);
    let duration_register = registers.next(ValueType::Duration);
    operations.push(Operation::ForEach {
        collection: selected,
        item: object,
        maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        authority: vizier_rules::IterationAuthority::FiniteCollection,
        operations: vec![
            Operation::AsTarget {
                out: target,
                input: object,
            },
            Operation::ConstInt {
                out: power_register,
                value: *power,
            },
            Operation::ConstInt {
                out: toughness_register,
                value: *toughness,
            },
            Operation::Capture {
                capture_tag: TARGET_CAPTURE,
                value: target,
            },
            Operation::Capture {
                capture_tag: POWER_CAPTURE,
                value: power_register,
            },
            Operation::Capture {
                capture_tag: TOUGHNESS_CAPTURE,
                value: toughness_register,
            },
            Operation::ConstDuration {
                out: duration_register,
                value: duration_kind(duration),
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateContinuousEffect,
                inputs: vec![ability, duration_register],
                continuation_slot: None,
                item_bound: 1,
            },
        ],
    });
    operations.push(Operation::Return);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![controller, ability],
        captures: effect_captures(),
        required_capabilities: BTreeSet::from([
            Capability::RegionQuery,
            Capability::CandidateSelection,
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
        ]),
        operations,
    })
}

fn legacy_object_set_pump_resolution(
    effect: &EffectSpec,
    duration: EffectDuration,
    kind: ProgramKind,
) -> Program {
    let EffectSpec::Primitive(crate::EffectPrimitive::ModifyCharacteristicsOfSet {
        changes,
        selection,
        scale_by_count,
        ..
    }) = effect
    else {
        unreachable!("object-set pump effect")
    };
    combat_set_pump(&changes.values, selection, *scale_by_count, duration, kind)
}

/// Select the matching combatants once and create a locked change for
/// each, capturing both magnitudes at resolution.
pub(crate) fn combat_set_pump(
    [power, toughness]: &[NumberExpr; 2],
    selection: &crate::MagicCharacteristicSetSelection,
    scale_by_count: bool,
    duration: EffectDuration,
    kind: ProgramKind,
) -> Program {
    let crate::MagicCharacteristicSetSelection {
        color,
        attacking,
        blocking,
        exclude_source,
        ..
    } = selection;
    assert!(
        !(*attacking && *blocking),
        "at most one combat role is required"
    );
    let source = Register::new(0, ValueType::Object);
    let ability = Register::new(u16::from(*exclude_source), ValueType::Ability);
    let chosen_x = Register::new(ability.index + 1, ValueType::Int);
    let uses_chosen_x = [power, toughness]
        .into_iter()
        .any(|value| matches!(value, NumberExpr::Variable(NumberVariable::ChosenX)));
    let mut parameters = if *exclude_source {
        vec![source, ability]
    } else {
        vec![ability]
    };
    if uses_chosen_x {
        parameters.push(chosen_x);
    }
    let mut next_register = u16::try_from(parameters.len()).expect("object-set pump parameters");
    let battlefield = Register::new(next_register, ValueType::Region);
    next_register += 1;
    let creature_type = Register::new(next_register, ValueType::Int);
    next_register += 1;
    let creatures = Register::new(next_register, ValueType::ObjectSet);
    next_register += 1;
    let color_filter = color.map(|color| {
        let color_register = Register::new(next_register, ValueType::Int);
        next_register += 1;
        let colored = Register::new(next_register, ValueType::ObjectSet);
        next_register += 1;
        (color, color_register, colored)
    });
    let color_selected = color_filter.map_or(creatures, |(_, _, colored)| colored);
    let combat_selected = if *attacking || *blocking {
        let selected = Register::new(next_register, ValueType::ObjectSet);
        next_register += 1;
        Some(selected)
    } else {
        None
    };
    let selected = combat_selected.unwrap_or(color_selected);
    let object = Register::new(next_register, ValueType::Object);
    next_register += 1;
    let target = Register::new(next_register, ValueType::Target);
    next_register += 1;
    let mut prefix = select_battlefield_creatures(battlefield, creature_type, creatures);
    if let Some((color, color_register, colored)) = color_filter {
        prefix.extend([
            Operation::ConstInt {
                out: color_register,
                value: i64::from(color.runtime_bit()),
            },
            Operation::Select {
                out: colored,
                selector: vizier_rules::SelectorKind::ObjectsInSetWithColor,
                inputs: vec![creatures, color_register],
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
        ]);
    }
    if let Some(combat_selected) = combat_selected {
        prefix.push(Operation::Select {
            out: combat_selected,
            selector: if *attacking {
                vizier_rules::SelectorKind::ObjectsInSetAttacking
            } else {
                vizier_rules::SelectorKind::ObjectsInSetBlocking
            },
            inputs: vec![color_selected],
            maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        });
    }
    let selected = if *exclude_source {
        let others = Register::new(next_register, ValueType::ObjectSet);
        next_register += 1;
        prefix.push(Operation::Select {
            out: others,
            selector: vizier_rules::SelectorKind::ObjectsInSetOtherThanObject,
            inputs: vec![selected, source],
            maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        });
        others
    } else {
        selected
    };
    let count = if scale_by_count {
        let count = Register::new(next_register, ValueType::Int);
        next_register += 1;
        prefix.push(Operation::Query {
            out: count,
            kind: vizier_rules::QueryKind::ObjectSetSize,
            inputs: vec![selected],
        });
        Some(count)
    } else {
        None
    };
    let mut each = vec![Operation::AsTarget {
        out: target,
        input: object,
    }];
    let power = scalar_register(power, chosen_x, &mut next_register, &mut each);
    let toughness = scalar_register(toughness, chosen_x, &mut next_register, &mut each);
    let (power, toughness) = if let Some(count) = count {
        let scaled_power = Register::new(next_register, ValueType::Int);
        let scaled_toughness = Register::new(next_register + 1, ValueType::Int);
        next_register += 2;
        each.extend([
            Operation::CheckedMultiply {
                out: scaled_power,
                left: power,
                right: count,
            },
            Operation::CheckedMultiply {
                out: scaled_toughness,
                left: toughness,
                right: count,
            },
        ]);
        (scaled_power, scaled_toughness)
    } else {
        (power, toughness)
    };
    let duration_register = Register::new(next_register, ValueType::Duration);
    each.extend([
        Operation::Capture {
            capture_tag: TARGET_CAPTURE,
            value: target,
        },
        Operation::Capture {
            capture_tag: POWER_CAPTURE,
            value: power,
        },
        Operation::Capture {
            capture_tag: TOUGHNESS_CAPTURE,
            value: toughness,
        },
        Operation::ConstDuration {
            out: duration_register,
            value: duration_kind(duration),
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs: vec![ability, duration_register],
            continuation_slot: None,
            item_bound: 1,
        },
    ]);
    prefix.extend([
        Operation::ForEach {
            collection: selected,
            item: object,
            maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            authority: vizier_rules::IterationAuthority::FiniteCollection,
            operations: each,
        },
        Operation::Return,
    ]);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters,
        captures: effect_captures(),
        required_capabilities: BTreeSet::from([
            Capability::RegionQuery,
            Capability::CandidateSelection,
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
        ]),
        operations: prefix,
    }
}

pub(crate) fn object_set_pump_pair_resolution(
    first: &EffectSpec,
    second: &EffectSpec,
    duration: &EffectDuration,
    kind: ProgramKind,
) -> Program {
    let first_needs_source = object_set_pump_requires_source(first);
    assert_eq!(
        first_needs_source,
        object_set_pump_requires_source(second),
        "object-set pump pair must use matching source parameters"
    );
    let uses_controller = object_set_pump_uses_controller(first);
    assert_eq!(
        uses_controller,
        object_set_pump_uses_controller(second),
        "object-set pump pair must use matching controller parameters"
    );
    let uses_chosen_x =
        object_set_pump_uses_chosen_x(first) || object_set_pump_uses_chosen_x(second);
    let (parameters, source, controller, ability, next_register) =
        object_set_pump_parameters(first_needs_source, uses_controller, uses_chosen_x);
    let mut operations = Vec::new();
    let mut has_keyword = false;
    let mut next_register = next_register;
    for effect in [first, second] {
        append_object_set_pump(
            effect,
            ObjectSetPumpAppend {
                duration,
                source,
                controller,
                ability,
                next_register: &mut next_register,
                operations: &mut operations,
                has_keyword: &mut has_keyword,
            },
        );
    }
    operations.push(Operation::Return);
    object_set_pump_program(kind, parameters, operations, has_keyword)
}

type ObjectSetPumpParameters = (
    Vec<Register>,
    Option<Register>,
    Option<(EffectRecipient, Register)>,
    Register,
    u16,
);

fn object_set_pump_parameters(
    needs_source: bool,
    uses_controller: bool,
    uses_chosen_x: bool,
) -> ObjectSetPumpParameters {
    let mut parameters = Vec::new();
    let source = needs_source.then(|| {
        let source = Register::new(0, ValueType::Object);
        parameters.push(source);
        source
    });
    let controller = uses_controller.then(|| {
        let controller = Register::new(
            u16::try_from(parameters.len()).expect("controller parameter index"),
            ValueType::Player,
        );
        parameters.push(controller);
        (EffectRecipient::AbilityController, controller)
    });
    let ability = Register::new(
        u16::try_from(parameters.len()).expect("ability parameter index"),
        ValueType::Ability,
    );
    parameters.push(ability);
    let chosen_x = Register::new(ability.index + 1, ValueType::Int);
    if uses_chosen_x {
        parameters.push(chosen_x);
    }
    let next_register = u16::try_from(parameters.len()).expect("object-set pump parameters");
    (parameters, source, controller, ability, next_register)
}

fn object_set_pump_requires_source(effect: &EffectSpec) -> bool {
    let EffectSpec::Primitive(crate::EffectPrimitive::ModifyCharacteristicsOfSet {
        selection:
            crate::MagicCharacteristicSetSelection {
                exclude_source,
                relation,
                selector,
                ..
            },
        ..
    }) = effect
    else {
        unreachable!("object-set pump effect")
    };
    *exclude_source
        || *relation == crate::MagicCharacteristicSetRelation::AttachedCreatureAndSharedTypes
        || selector
            .as_ref()
            .is_some_and(|selector| selector.exclude_source)
}

fn object_set_pump_uses_chosen_x(effect: &EffectSpec) -> bool {
    let EffectSpec::Primitive(crate::EffectPrimitive::ModifyCharacteristicsOfSet {
        changes:
            crate::CharacteristicValues {
                values: [power, toughness],
                keys: std::marker::PhantomData,
            },
        ..
    }) = effect
    else {
        unreachable!("object-set pump effect")
    };
    [power, toughness]
        .into_iter()
        .any(|value| matches!(value, NumberExpr::Variable(NumberVariable::ChosenX)))
}

fn object_set_pump_uses_controller(effect: &EffectSpec) -> bool {
    let EffectSpec::Primitive(crate::EffectPrimitive::ModifyCharacteristicsOfSet {
        selection: crate::MagicCharacteristicSetSelection { selector, .. },
        ..
    }) = effect
    else {
        unreachable!("object-set pump effect")
    };
    selector
        .as_ref()
        .is_some_and(|selector| selector.controller.is_some())
}

struct ObjectSetPumpAppend<'a> {
    duration: &'a EffectDuration,
    source: Option<Register>,
    controller: Option<(EffectRecipient, Register)>,
    ability: Register,
    next_register: &'a mut u16,
    operations: &'a mut Vec<Operation>,
    has_keyword: &'a mut bool,
}

fn append_object_set_pump(effect: &EffectSpec, context: ObjectSetPumpAppend<'_>) {
    let ObjectSetPumpAppend {
        duration,
        source,
        controller,
        ability,
        next_register,
        operations,
        has_keyword,
    } = context;
    let EffectSpec::Primitive(crate::EffectPrimitive::ModifyCharacteristicsOfSet {
        changes:
            crate::CharacteristicValues {
                values: [power, toughness],
                keys: std::marker::PhantomData,
            },
        selection:
            crate::MagicCharacteristicSetSelection {
                color: _,
                attacking,
                blocking,
                exclude_source,
                relation,
                selector,
            },
        scale_by_count,
        rider: keyword,
    }) = effect
    else {
        unreachable!("object-set pump effect")
    };
    assert!(
        !(*attacking && *blocking),
        "at most one combat role is required"
    );
    let object = Register::new(*next_register, ValueType::Object);
    *next_register += 1;
    let target = Register::new(*next_register, ValueType::Target);
    *next_register += 1;
    let ObjectSetSelectionPlan {
        mut prefix,
        selected,
        next_register: selection_next,
    } = object_set_selection_plan(
        selector.as_ref(),
        *attacking,
        *blocking,
        *relation == crate::MagicCharacteristicSetRelation::AttachedCreatureAndSharedTypes,
        source,
        controller,
        *next_register,
    );
    *next_register = selection_next;
    let selected = if *exclude_source {
        let source = source.expect("source exclusion requires a source parameter");
        let others = Register::new(*next_register, ValueType::ObjectSet);
        *next_register += 1;
        prefix.push(Operation::Select {
            out: others,
            selector: vizier_rules::SelectorKind::ObjectsInSetOtherThanObject,
            inputs: vec![selected, source],
            maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        });
        others
    } else {
        selected
    };
    let count = if *scale_by_count {
        let count = Register::new(*next_register, ValueType::Int);
        *next_register += 1;
        prefix.push(Operation::Query {
            out: count,
            kind: vizier_rules::QueryKind::ObjectSetSize,
            inputs: vec![selected],
        });
        Some(count)
    } else {
        None
    };
    let mut each = vec![Operation::AsTarget {
        out: target,
        input: object,
    }];
    let power = scalar_register(
        power,
        Register::new(ability.index + 1, ValueType::Int),
        next_register,
        &mut each,
    );
    let toughness = scalar_register(
        toughness,
        Register::new(ability.index + 1, ValueType::Int),
        next_register,
        &mut each,
    );
    let (power, toughness) = if let Some(count) = count {
        let scaled_power = Register::new(*next_register, ValueType::Int);
        let scaled_toughness = Register::new(*next_register + 1, ValueType::Int);
        *next_register += 2;
        each.extend([
            Operation::CheckedMultiply {
                out: scaled_power,
                left: power,
                right: count,
            },
            Operation::CheckedMultiply {
                out: scaled_toughness,
                left: toughness,
                right: count,
            },
        ]);
        (scaled_power, scaled_toughness)
    } else {
        (power, toughness)
    };
    if let Some(keyword) = keyword {
        let keyword_register = Register::new(*next_register, ValueType::Int);
        *next_register += 1;
        each.extend([
            Operation::ConstInt {
                out: keyword_register,
                value: keyword.runtime_tag(),
            },
            Operation::Capture {
                capture_tag: COMBINED_KEYWORD_CAPTURE,
                value: keyword_register,
            },
        ]);
        *has_keyword = true;
    }
    let duration_register = Register::new(*next_register, ValueType::Duration);
    *next_register += 1;
    each.extend([
        Operation::Capture {
            capture_tag: TARGET_CAPTURE,
            value: target,
        },
        Operation::Capture {
            capture_tag: POWER_CAPTURE,
            value: power,
        },
        Operation::Capture {
            capture_tag: TOUGHNESS_CAPTURE,
            value: toughness,
        },
        Operation::ConstDuration {
            out: duration_register,
            value: duration_kind(duration.clone()),
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs: vec![ability, duration_register],
            continuation_slot: None,
            item_bound: 1,
        },
    ]);
    prefix.push(Operation::ForEach {
        collection: selected,
        item: object,
        maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        authority: vizier_rules::IterationAuthority::FiniteCollection,
        operations: each,
    });
    operations.extend(prefix);
}

fn object_set_pump_program(
    kind: ProgramKind,
    parameters: Vec<Register>,
    operations: Vec<Operation>,
    has_keyword: bool,
) -> Program {
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters,
        captures: if has_keyword {
            combined_pump_keyword_captures()
        } else {
            effect_captures()
        },
        required_capabilities: BTreeSet::from([
            Capability::RegionQuery,
            Capability::CandidateSelection,
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
        ]),
        operations,
    }
}

struct ObjectSetSelectionPlan {
    prefix: Vec<Operation>,
    selected: Register,
    next_register: u16,
}

fn object_set_selection_plan(
    selector: Option<&crate::ObjectSetSelector>,
    attacking: bool,
    blocking: bool,
    shared_creature_type_with_attached_object: bool,
    source: Option<Register>,
    controller: Option<(EffectRecipient, Register)>,
    mut next_register: u16,
) -> ObjectSetSelectionPlan {
    let mut prefix = Vec::new();
    let has_explicit_selector = selector.is_some();
    let mut selected = if let Some(selector) = selector {
        let mut registers = crate::compiler_object_set::RegisterAllocator::at(next_register);
        let (operations, selected) = crate::compiler_object_set::select_objects(
            selector,
            source,
            controller,
            &mut registers,
        )
        .expect("supported object-set pump selector");
        next_register = registers.index();
        prefix.extend(operations);
        selected
    } else {
        let battlefield = Register::new(next_register, ValueType::Region);
        next_register += 1;
        let creature_type = Register::new(next_register, ValueType::Int);
        next_register += 1;
        let creatures = Register::new(next_register, ValueType::ObjectSet);
        next_register += 1;
        let selected = if attacking || blocking {
            let selected = Register::new(next_register, ValueType::ObjectSet);
            next_register += 1;
            selected
        } else {
            creatures
        };
        prefix.extend([
            Operation::ResolveRegion {
                out: battlefield,
                kind: vizier_rules::RegionKind::Battlefield,
                owner: None,
            },
            Operation::ConstInt {
                out: creature_type,
                value: i64::from(crate::PermanentType::Creature.runtime_bit()),
            },
            Operation::Select {
                out: creatures,
                selector: vizier_rules::SelectorKind::ObjectsInRegionByCardType,
                inputs: vec![battlefield, creature_type],
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
        ]);
        if attacking || blocking {
            prefix.push(Operation::Select {
                out: selected,
                selector: if attacking {
                    vizier_rules::SelectorKind::ObjectsInSetAttacking
                } else {
                    vizier_rules::SelectorKind::ObjectsInSetBlocking
                },
                inputs: vec![creatures],
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            });
        }
        selected
    };
    if shared_creature_type_with_attached_object {
        let source = source.expect("attached type selection requires the Aura source");
        let sharing = Register::new(next_register, ValueType::ObjectSet);
        next_register += 1;
        prefix.push(Operation::Select {
            out: sharing,
            selector: vizier_rules::SelectorKind::ObjectsInSetSharingCreatureTypeWithAttachedObject,
            inputs: vec![selected, source],
            maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        });
        selected = sharing;
    }
    let selected = if has_explicit_selector && (attacking || blocking) {
        let combat_selected = Register::new(next_register, ValueType::ObjectSet);
        next_register += 1;
        prefix.push(Operation::Select {
            out: combat_selected,
            selector: if attacking {
                vizier_rules::SelectorKind::ObjectsInSetAttacking
            } else {
                vizier_rules::SelectorKind::ObjectsInSetBlocking
            },
            inputs: vec![selected],
            maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        });
        combat_selected
    } else {
        selected
    };
    ObjectSetSelectionPlan {
        prefix,
        selected,
        next_register,
    }
}

/// Lowers a source combat-role trigger whose modification is multiplied by
/// the number of other attacking or blocking permanents with one subtype.
pub(crate) fn source_combat_role_count_pump_resolution(
    effect: &EffectSpec,
    duration: EffectDuration,
    kind: ProgramKind,
) -> Program {
    let EffectSpec::CombatCountPowerToughness {
        power,
        toughness,
        count:
            CombatCountSpec::OtherParticipantsWithSubtype {
                role,
                subtype: required_subtype,
            },
        recipient: EffectRecipient::Source,
    } = effect
    else {
        unreachable!("source combat-role pump effect")
    };
    let source = Register::new(0, ValueType::Object);
    let ability = Register::new(1, ValueType::Ability);
    let chosen_x = Register::new(2, ValueType::Int);
    let uses_chosen_x = [power, toughness]
        .into_iter()
        .any(|value| matches!(value, NumberExpr::Variable(NumberVariable::ChosenX)));
    let parameters = if uses_chosen_x {
        vec![source, ability, chosen_x]
    } else {
        vec![source, ability]
    };
    let mut next_register = u16::try_from(parameters.len()).expect("combat-role parameters");
    let battlefield = Register::new(next_register, ValueType::Region);
    next_register += 1;
    let creature_type = Register::new(next_register, ValueType::Int);
    next_register += 1;
    let creatures = Register::new(next_register, ValueType::ObjectSet);
    next_register += 1;
    let subtype = Register::new(next_register, ValueType::Subtype);
    next_register += 1;
    let matching = Register::new(next_register, ValueType::ObjectSet);
    next_register += 1;
    let role_set = Register::new(next_register, ValueType::ObjectSet);
    next_register += 1;
    let others = Register::new(next_register, ValueType::ObjectSet);
    next_register += 1;
    let count = Register::new(next_register, ValueType::Int);
    next_register += 1;
    let mut operations = vec![
        Operation::ResolveRegion {
            out: battlefield,
            kind: vizier_rules::RegionKind::Battlefield,
            owner: None,
        },
        Operation::ConstInt {
            out: creature_type,
            value: i64::from(crate::PermanentType::Creature.runtime_bit()),
        },
        Operation::Select {
            out: creatures,
            selector: vizier_rules::SelectorKind::ObjectsInRegionByCardType,
            inputs: vec![battlefield, creature_type],
            maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::ConstSubtype {
            out: subtype,
            value: required_subtype.clone(),
        },
        Operation::Select {
            out: matching,
            selector: vizier_rules::SelectorKind::ObjectsInSetWithSubtype,
            inputs: vec![creatures, subtype],
            maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Select {
            out: role_set,
            selector: match role {
                CombatParticipationRole::Attacker => {
                    vizier_rules::SelectorKind::ObjectsInSetAttacking
                }
                CombatParticipationRole::Blocker => {
                    vizier_rules::SelectorKind::ObjectsInSetBlocking
                }
            },
            inputs: vec![matching],
            maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Select {
            out: others,
            selector: vizier_rules::SelectorKind::ObjectsInSetOtherThanObject,
            inputs: vec![role_set, source],
            maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Query {
            out: count,
            kind: vizier_rules::QueryKind::ObjectSetSize,
            inputs: vec![others],
        },
    ];
    let power = scalar_register(power, chosen_x, &mut next_register, &mut operations);
    let toughness = scalar_register(toughness, chosen_x, &mut next_register, &mut operations);
    let scaled_power = Register::new(next_register, ValueType::Int);
    let scaled_toughness = Register::new(next_register + 1, ValueType::Int);
    next_register += 2;
    let duration_register = Register::new(next_register, ValueType::Duration);
    operations.extend([
        Operation::CheckedMultiply {
            out: scaled_power,
            left: power,
            right: count,
        },
        Operation::CheckedMultiply {
            out: scaled_toughness,
            left: toughness,
            right: count,
        },
        Operation::Capture {
            capture_tag: TARGET_CAPTURE,
            value: source,
        },
        Operation::Capture {
            capture_tag: POWER_CAPTURE,
            value: scaled_power,
        },
        Operation::Capture {
            capture_tag: TOUGHNESS_CAPTURE,
            value: scaled_toughness,
        },
        Operation::ConstDuration {
            out: duration_register,
            value: duration_kind(duration),
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs: vec![ability, duration_register],
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ]);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters,
        captures: vec![
            recipient_capture(EffectRecipient::Source).expect("source recipient capture"),
            value_captures()[0],
            value_captures()[1],
        ],
        required_capabilities: BTreeSet::from([
            Capability::RegionQuery,
            Capability::CandidateSelection,
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
        ]),
        operations,
    }
}

pub(super) fn unblockable_contribution(recipient: EffectRecipient) -> Program {
    let mut contribution = captured_unblockable_contribution();
    contribution.captures = vec![recipient_capture(recipient).expect("object recipient")];
    contribution
}

fn select_battlefield_creatures(
    battlefield: Register,
    creature_type: Register,
    creatures: Register,
) -> Vec<Operation> {
    vec![
        Operation::ResolveRegion {
            out: battlefield,
            kind: vizier_rules::RegionKind::Battlefield,
            owner: None,
        },
        Operation::ConstInt {
            out: creature_type,
            value: i64::from(crate::PermanentType::Creature.runtime_bit()),
        },
        Operation::Select {
            out: creatures,
            selector: vizier_rules::SelectorKind::ObjectsInRegionByCardType,
            inputs: vec![battlefield, creature_type],
            maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        },
    ]
}
