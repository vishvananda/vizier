use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, IterationAuthority,
    MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind, RegionKind, Register, SelectorKind,
    ValueType,
};

use crate::{AbilityKind, EffectRecipient, EffectSpec, ObjectSetSelector, PermanentSetColor};

pub(super) fn untap_controlled_creatures(
    selector: ObjectSetSelector,
) -> (crate::AbilityAst, &'static str, &'static str) {
    let mechanic = if selector.color.is_none() {
        "permanent.untap_controlled_creatures"
    } else {
        "permanent.untap_object_set"
    };
    (
        crate::ability_spec::spell_effects(
            Vec::new(),
            vec![EffectSpec::SetChosenObjectsTapped {
                tapped: Some(false),
                selector: Some(selector),
                combat_roles: Vec::new(),
                restrict_next_untap: false,
            }],
            None,
        ),
        "spell.untap_color_creatures",
        mechanic,
    )
}

pub(super) fn creature_selector(
    color: Option<crate::ManaColor>,
    controller: Option<EffectRecipient>,
) -> ObjectSetSelector {
    ObjectSetSelector {
        color: color.map(PermanentSetColor::Constant),
        permanent_types: vec![crate::PermanentType::Creature],
        controller,
        ..battlefield_selector()
    }
}

pub(super) fn battlefield_selector() -> ObjectSetSelector {
    ObjectSetSelector {
        color: None,
        color_negated: false,
        region: vizier_rules::RegionKind::Battlefield,
        region_owner: None,
        permanent_types: Vec::new(),
        controller: None,
        owner: None,
        required_subtypes: Vec::new(),
        excluded_subtypes: Vec::new(),
        excluded_keywords: Vec::new(),
        nontoken: false,
        tap_history: crate::ObjectSetTapHistory::Any,
        original_expansion: None,
        exclude_source: false,
        tapped: None,
    }
}

pub(super) fn lower_effect(effect: &EffectSpec, ability_kind: AbilityKind) -> Option<Program> {
    let kind = match ability_kind {
        AbilityKind::Activated | AbilityKind::Spell => ProgramKind::Resolution,
        AbilityKind::Triggered => ProgramKind::TriggerResolution,
        AbilityKind::Static => return None,
    };
    match effect {
        EffectSpec::SacrificeObjectSet {
            selector,
            count: None,
            otherwise,
        } if otherwise.is_empty() => sacrifice_program(selector, kind),
        EffectSpec::DestroyObjectSet {
            method,
            selector,
            conditions,
            regeneration_allowed,
        } if conditions.is_empty() => match method {
            crate::ObjectSetDestruction::Immediate => {
                destroy_program(selector, *regeneration_allowed, kind)
            }
            crate::ObjectSetDestruction::UncalledCoinTails
                if kind == ProgramKind::TriggerResolution =>
            {
                uncalled_coin_destruction(selector, *regeneration_allowed)
            }
            crate::ObjectSetDestruction::UncalledCoinTails
            | crate::ObjectSetDestruction::Scheduled(_) => None,
        },
        EffectSpec::SetChosenObjectsTapped {
            selector: Some(selector),
            tapped: Some(tapped),
            combat_roles,
            restrict_next_untap: false,
        } if combat_roles.is_empty() => set_object_set_tapped_program(selector, *tapped, kind),
        _ => None,
    }
}

pub(super) fn condition_program(selector: &ObjectSetSelector) -> Option<Program> {
    let source = Register::new(0, ValueType::Object);
    let mut registers = RegisterAllocator::after(source);
    let (mut operations, objects) = select_objects(selector, Some(source), None, &mut registers)?;
    let object = registers.next(ValueType::Object);
    operations.extend([
        Operation::ForEach {
            collection: objects,
            item: object,
            maximum: MAXIMUM_BOUNDED_ITEMS,
            authority: IterationAuthority::FiniteCollection,
            operations: vec![Operation::Return],
        },
        Operation::Fail { code: 1 },
    ]);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerCondition,
        parameters: vec![source],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::RegionQuery,
            Capability::CandidateSelection,
        ]),
        operations,
    })
}

pub(super) fn select_related_objects(
    selector: &crate::RelatedObjectSetSelector,
    source: Register,
    next: &mut u16,
    operations: &mut Vec<Operation>,
) -> Option<Register> {
    if selector.subject != EffectRecipient::Source || selector.filters.len() > 8 {
        return None;
    }
    let mut allocate = |kind| {
        let register = Register::new(*next, kind);
        *next = next.checked_add(1)?;
        Some(register)
    };
    let relation = allocate(ValueType::Int)?;
    let mut objects = allocate(ValueType::ObjectSet)?;
    operations.extend([
        Operation::ConstInt {
            out: relation,
            value: selector.relation.runtime_tag(),
        },
        Operation::Select {
            out: objects,
            selector: SelectorKind::RelatedObjectsOfObject,
            inputs: vec![source, relation],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
    ]);
    for filter in &selector.filters {
        let (kind, inputs) = match filter {
            crate::ObjectSetFilter::BlockedOnlyByThisCombat {
                blocker: EffectRecipient::Source,
            } => (
                SelectorKind::ObjectsInSetBlockedOnlyByObjectThisCombat,
                vec![objects, source],
            ),
            crate::ObjectSetFilter::BlockedOnlyByThisCombat { .. } => return None,
            crate::ObjectSetFilter::BlockingThisCombat => {
                (SelectorKind::ObjectsInSetBlocking, vec![objects])
            }
            crate::ObjectSetFilter::WithCardType(card_type) => {
                let mask = allocate(ValueType::Int)?;
                operations.push(Operation::ConstInt {
                    out: mask,
                    value: i64::from(card_type.runtime_bit()),
                });
                (SelectorKind::ObjectsInSetByCardType, vec![objects, mask])
            }
            crate::ObjectSetFilter::WithoutSubtype(subtype) => {
                let value = allocate(ValueType::Subtype)?;
                operations.push(Operation::ConstSubtype {
                    out: value,
                    value: subtype.clone(),
                });
                (
                    SelectorKind::ObjectsInSetWithoutSubtype,
                    vec![objects, value],
                )
            }
        };
        let selected = allocate(ValueType::ObjectSet)?;
        operations.push(Operation::Select {
            out: selected,
            selector: kind,
            inputs,
            maximum: MAXIMUM_BOUNDED_ITEMS,
        });
        objects = selected;
    }
    Some(objects)
}

fn sacrifice_program(selector: &ObjectSetSelector, kind: ProgramKind) -> Option<Program> {
    let source = Register::new(0, ValueType::Object);
    let mut registers = RegisterAllocator::after(source);
    let (mut operations, objects) = select_objects(selector, Some(source), None, &mut registers)?;
    let object = registers.next(ValueType::Object);
    let target = registers.next(ValueType::Target);
    operations.extend([
        Operation::ForEach {
            collection: objects,
            item: object,
            maximum: MAXIMUM_BOUNDED_ITEMS,
            authority: IterationAuthority::FiniteCollection,
            operations: vec![
                Operation::AsTarget {
                    out: target,
                    input: object,
                },
                Operation::ApplyAction {
                    kind: ActionKind::SacrificeObject,
                    inputs: vec![target],
                    continuation_slot: None,
                    item_bound: 1,
                },
            ],
        },
        Operation::Return,
    ]);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters: vec![source],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::RegionQuery,
            Capability::CandidateSelection,
            Capability::CoreAction(ActionKind::SacrificeObject),
        ]),
        operations,
    })
}

fn set_object_set_tapped_program(
    selector: &ObjectSetSelector,
    tapped: bool,
    kind: ProgramKind,
) -> Option<Program> {
    let source = Register::new(0, ValueType::Object);
    let mut registers = RegisterAllocator::after(source);
    let mut parameters = vec![source];
    let controller = selector.controller.map(|_| {
        let player = registers.next(ValueType::Player);
        parameters.push(player);
        (EffectRecipient::AbilityController, player)
    });
    let mut operations =
        set_tapped_operations(selector, Some(source), controller, tapped, &mut registers)?;
    operations.push(Operation::Return);
    Some(tapped_program(parameters, kind, operations))
}

fn tapped_program(
    parameters: Vec<Register>,
    kind: ProgramKind,
    operations: Vec<Operation>,
) -> Program {
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters,
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::RegionQuery,
            Capability::CandidateSelection,
            Capability::CoreAction(ActionKind::SetObjectTapped),
        ]),
        operations,
    }
}

pub(super) fn set_tapped_operations(
    selector: &ObjectSetSelector,
    source: Option<Register>,
    controller: Option<(EffectRecipient, Register)>,
    tapped_value: bool,
    registers: &mut RegisterAllocator,
) -> Option<Vec<Operation>> {
    let (mut operations, objects) = select_objects(selector, source, controller, registers)?;
    operations.extend(set_selected_tapped_operations(
        objects,
        tapped_value,
        registers,
    ));
    Some(operations)
}

pub(super) fn set_selected_tapped_operations(
    objects: Register,
    tapped_value: bool,
    registers: &mut RegisterAllocator,
) -> [Operation; 2] {
    let object = registers.next(ValueType::Object);
    let target = registers.next(ValueType::Target);
    let tapped = registers.next(ValueType::Bool);
    let state = Operation::ConstBool {
        out: tapped,
        value: tapped_value,
    };
    let apply = Operation::ForEach {
        collection: objects,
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
    };
    [state, apply]
}

pub(super) fn select_objects(
    selector: &ObjectSetSelector,
    source: Option<Register>,
    controller: Option<(EffectRecipient, Register)>,
    registers: &mut RegisterAllocator,
) -> Option<(Vec<Operation>, Register)> {
    let region_owner = match selector.region_owner {
        None => None,
        Some(crate::EffectPlayer::AbilityController) => {
            let (EffectRecipient::AbilityController, player) = controller? else {
                return None;
            };
            Some(player)
        }
        _ => return None,
    };
    if selector
        .color
        .is_some_and(|color| !matches!(color, crate::PermanentSetColor::Constant(_)))
        || (selector.color_negated
            && (selector.color.is_none() || selector.permanent_types.is_empty()))
    {
        return None;
    }
    let type_mask = selector
        .permanent_types
        .iter()
        .fold(0, |mask, ty| mask | ty.runtime_bit());
    let excluded_color = if selector.color_negated {
        let crate::PermanentSetColor::Constant(color) = selector.color? else {
            unreachable!("nonconstant colors rejected above")
        };
        Some(color)
    } else {
        None
    };
    let (mut operations, mut objects) = select_region_objects(
        selector.region,
        region_owner,
        type_mask,
        excluded_color,
        registers,
    );
    objects = filter_selection(
        &mut operations,
        objects,
        selector,
        source,
        controller,
        registers,
    )?;
    Some((operations, objects))
}

pub(super) fn filter_existing_objects(
    operations: &mut Vec<Operation>,
    mut objects: Register,
    selector: &ObjectSetSelector,
    source: Option<Register>,
    controller: Option<(EffectRecipient, Register)>,
    registers: &mut RegisterAllocator,
) -> Option<Register> {
    if selector.region_owner.is_some()
        || selector.owner.is_some()
        || selector.color_negated
        || selector
            .color
            .is_some_and(|color| !matches!(color, crate::PermanentSetColor::Constant(_)))
    {
        return None;
    }
    if !selector.permanent_types.is_empty() {
        let mask = selector
            .permanent_types
            .iter()
            .fold(0, |mask, kind| mask | kind.runtime_bit());
        let value = registers.next(ValueType::Int);
        operations.push(Operation::ConstInt {
            out: value,
            value: i64::from(mask),
        });
        objects = filter(
            operations,
            registers,
            SelectorKind::ObjectsInSetByCardType,
            vec![objects, value],
        );
    }
    filter_selection(operations, objects, selector, source, controller, registers)
}

fn filter_selection(
    operations: &mut Vec<Operation>,
    mut objects: Register,
    selector: &ObjectSetSelector,
    source: Option<Register>,
    controller: Option<(EffectRecipient, Register)>,
    registers: &mut RegisterAllocator,
) -> Option<Register> {
    if let Some(expected) = selector.controller {
        let (actual, player) = controller?;
        if player.value_type != ValueType::Player
            || (actual != expected
                && !(actual == EffectRecipient::AbilityController
                    && matches!(
                        expected,
                        EffectRecipient::OpponentsOfAbilityController
                            | EffectRecipient::NotAbilityController
                    )))
        {
            return None;
        }
        objects = filter(
            operations,
            registers,
            if expected == EffectRecipient::NotAbilityController {
                SelectorKind::ObjectsInSetNotControlledByPlayer
            } else if expected == EffectRecipient::OpponentsOfAbilityController {
                SelectorKind::ObjectsInSetControlledByOpponent
            } else {
                SelectorKind::ObjectsInSetControlledByPlayer
            },
            vec![objects, player],
        );
    }
    if let Some(owner) = selector.owner {
        let (actual, player) = controller?;
        if owner != crate::EffectPlayer::AbilityController
            || actual != EffectRecipient::AbilityController
            || player.value_type != ValueType::Player
        {
            return None;
        }
        objects = filter(
            operations,
            registers,
            SelectorKind::ObjectsInSetOwnedByPlayer,
            vec![objects, player],
        );
    }
    if !selector.color_negated
        && let Some(crate::PermanentSetColor::Constant(color)) = selector.color
    {
        let color_value = registers.next(ValueType::Int);
        operations.push(Operation::ConstInt {
            out: color_value,
            value: i64::from(color.runtime_bit()),
        });
        objects = filter(
            operations,
            registers,
            SelectorKind::ObjectsInSetWithColor,
            vec![objects, color_value],
        );
    }
    for (subtype, kind) in selector
        .required_subtypes
        .iter()
        .map(|subtype| (subtype, SelectorKind::ObjectsInSetWithSubtype))
        .chain(
            selector
                .excluded_subtypes
                .iter()
                .map(|subtype| (subtype, SelectorKind::ObjectsInSetWithoutSubtype)),
        )
    {
        let value = registers.next(ValueType::Subtype);
        operations.push(Operation::ConstSubtype {
            out: value,
            value: subtype.clone(),
        });
        objects = filter(operations, registers, kind, vec![objects, value]);
    }
    for keyword in &selector.excluded_keywords {
        let value = registers.next(ValueType::Int);
        operations.push(Operation::ConstInt {
            out: value,
            value: keyword.runtime_tag(),
        });
        objects = filter(
            operations,
            registers,
            SelectorKind::ObjectsInSetWithoutKeyword,
            vec![objects, value],
        );
    }
    if selector.nontoken {
        objects = filter(
            operations,
            registers,
            SelectorKind::ObjectsInSetWithoutTokens,
            vec![objects],
        );
    }
    if let Some(tapped) = selector.tapped {
        let kind = if tapped {
            SelectorKind::ObjectsInSetTapped
        } else {
            SelectorKind::ObjectsInSetUntapped
        };
        objects = filter(operations, registers, kind, vec![objects]);
    }
    if selector.tap_history == crate::ObjectSetTapHistory::ForAbilityThisTurn {
        objects = filter(
            operations,
            registers,
            SelectorKind::ObjectsInSetTappedForAbilityThisTurn,
            vec![objects, source?],
        );
    }
    if let Some(expansion) = selector.original_expansion {
        let expansion_register = registers.next(ValueType::Int);
        operations.push(Operation::ConstInt {
            out: expansion_register,
            value: i64::try_from(expansion.raw()).ok()?,
        });
        objects = filter(
            operations,
            registers,
            SelectorKind::ObjectsInSetWithOriginalExpansion,
            vec![objects, expansion_register],
        );
    }
    if selector.exclude_source {
        objects = filter(
            operations,
            registers,
            SelectorKind::ObjectsInSetOtherThanObject,
            vec![objects, source?],
        );
    }
    Some(objects)
}

/// Exclude every object with any of the given card types. An empty list keeps
/// the original set; callers retain the authoritative source/owner filters.
pub(super) fn exclude_types(
    operations: &mut Vec<Operation>,
    registers: &mut RegisterAllocator,
    objects: Register,
    excluded: &[crate::PermanentType],
) -> Register {
    if excluded.is_empty() {
        return objects;
    }
    let mask = registers.next(ValueType::Int);
    let filtered = registers.next(ValueType::ObjectSet);
    operations.extend([
        Operation::ConstInt {
            out: mask,
            value: i64::from(
                excluded
                    .iter()
                    .fold(0_u8, |value, kind| value | kind.runtime_bit()),
            ),
        },
        Operation::Select {
            out: filtered,
            selector: SelectorKind::ObjectsInSetWithoutCardType,
            inputs: vec![objects, mask],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
    ]);
    filtered
}

fn destroy_program(
    selector: &ObjectSetSelector,
    regeneration_allowed_value: bool,
    kind: ProgramKind,
) -> Option<Program> {
    let source = (selector.tap_history == crate::ObjectSetTapHistory::ForAbilityThisTurn)
        .then(|| Register::new(0, ValueType::Object));
    let mut registers =
        RegisterAllocator::after(source.unwrap_or(Register::new(0, ValueType::Unit)));
    let (mut operations, objects) = select_objects(selector, source, None, &mut registers)?;
    let regeneration_allowed = registers.next(ValueType::Bool);
    operations.extend([
        Operation::ConstBool {
            out: regeneration_allowed,
            value: regeneration_allowed_value,
        },
        Operation::ApplyAction {
            kind: ActionKind::DestroyObjects,
            inputs: vec![objects, regeneration_allowed],
            continuation_slot: None,
            item_bound: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Return,
    ]);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters: source.into_iter().collect(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::RegionQuery,
            Capability::CandidateSelection,
            Capability::CoreAction(ActionKind::DestroyObjects),
        ]),
        operations,
    })
}

pub(super) fn select_region_objects(
    region_kind: RegionKind,
    owner: Option<Register>,
    type_mask: u8,
    excluded_color: Option<crate::ManaColor>,
    registers: &mut RegisterAllocator,
) -> (Vec<Operation>, Register) {
    let region = registers.next(ValueType::Region);
    let objects = registers.next(ValueType::ObjectSet);
    let mut operations = vec![Operation::ResolveRegion {
        out: region,
        kind: region_kind,
        owner,
    }];
    let mut inputs = vec![region];
    let selector = if type_mask == 0 {
        SelectorKind::ObjectsInRegion
    } else {
        let mask = registers.next(ValueType::Int);
        operations.push(Operation::ConstInt {
            out: mask,
            value: i64::from(type_mask),
        });
        inputs.push(mask);
        if let Some(color) = excluded_color {
            let value = registers.next(ValueType::Int);
            operations.push(Operation::ConstInt {
                out: value,
                value: i64::from(color.runtime_bit()),
            });
            inputs.push(value);
            SelectorKind::ObjectsInRegionByCardTypeWithoutColor
        } else {
            SelectorKind::ObjectsInRegionByCardType
        }
    };
    operations.push(Operation::Select {
        out: objects,
        selector,
        inputs,
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    (operations, objects)
}

fn filter(
    operations: &mut Vec<Operation>,
    registers: &mut RegisterAllocator,
    selector: SelectorKind,
    inputs: Vec<Register>,
) -> Register {
    let out = registers.next(ValueType::ObjectSet);
    operations.push(Operation::Select {
        out,
        selector,
        inputs,
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    out
}

pub(super) struct RegisterAllocator(u16);

impl RegisterAllocator {
    pub(super) fn at(index: u16) -> Self {
        Self(index)
    }

    pub(super) fn index(&self) -> u16 {
        self.0
    }

    pub(super) fn after(register: Register) -> Self {
        Self(register.index.saturating_add(1))
    }

    pub(super) fn next(&mut self, value_type: ValueType) -> Register {
        let register = Register::new(self.0, value_type);
        self.0 = self.0.checked_add(1).expect("bounded object-set registers");
        register
    }
}

fn uncalled_coin_destruction(
    selector: &ObjectSetSelector,
    regeneration_allowed: bool,
) -> Option<Program> {
    let mut registers = RegisterAllocator::at(0);
    let (mut operations, objects) = select_objects(selector, None, None, &mut registers)?;
    let regeneration = registers.next(ValueType::Bool);
    operations.extend([
        Operation::ConstBool {
            out: regeneration,
            value: regeneration_allowed,
        },
        Operation::ApplyAction {
            kind: ActionKind::SampleUncalledCoinsPerObject,
            inputs: vec![objects, regeneration],
            continuation_slot: None,
            item_bound: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Return,
    ]);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: [
            Capability::CoreAction(ActionKind::SampleUncalledCoinsPerObject),
            Capability::CandidateSelection,
            Capability::RegionQuery,
            Capability::StateQuery,
            Capability::ZoneMoveProposal,
        ]
        .into(),
        operations,
    })
}

#[cfg(test)]
mod owned_controller_tests {
    use super::*;

    #[test]
    fn excluded_card_type_keeps_mixed_type_objects_out() {
        let original = Register::new(0, ValueType::ObjectSet);
        let mut registers = RegisterAllocator::at(1);
        let mut operations = Vec::new();
        assert_eq!(
            exclude_types(&mut operations, &mut registers, original, &[]),
            original
        );
        assert!(operations.is_empty());
        let filtered = exclude_types(
            &mut operations,
            &mut registers,
            original,
            &[crate::PermanentType::Land],
        );
        assert!(matches!(operations.as_slice(), [
            Operation::ConstInt { out: mask, value },
            Operation::Select { out, selector: SelectorKind::ObjectsInSetWithoutCardType, inputs, maximum }
        ] if *out == filtered && *value == i64::from(crate::PermanentType::Land.runtime_bit())
            && inputs.as_slice() == [original, *mask] && *maximum == MAXIMUM_BOUNDED_ITEMS));
    }

    #[test]
    fn object_set_conjoins_controller_owner_and_other_source() {
        let source = Register::new(0, ValueType::Object);
        let player = Register::new(1, ValueType::Player);
        let mut selector = creature_selector(None, Some(EffectRecipient::AbilityController));
        selector.permanent_types.clear();
        selector.owner = Some(crate::EffectPlayer::AbilityController);
        selector.exclude_source = true;
        let mut registers = RegisterAllocator::at(2);
        let (ops, _) = select_objects(
            &selector,
            Some(source),
            Some((EffectRecipient::AbilityController, player)),
            &mut registers,
        )
        .unwrap();
        let kinds: Vec<_> = ops
            .iter()
            .filter_map(|op| match op {
                Operation::Select { selector, .. } => Some(*selector),
                _ => None,
            })
            .collect();
        assert_eq!(
            kinds,
            [
                SelectorKind::ObjectsInRegion,
                SelectorKind::ObjectsInSetControlledByPlayer,
                SelectorKind::ObjectsInSetOwnedByPlayer,
                SelectorKind::ObjectsInSetOtherThanObject
            ]
        );
        let mut registers = RegisterAllocator::at(2);
        assert!(select_objects(&selector, Some(source), None, &mut registers).is_none());
        selector.owner = Some(crate::EffectPlayer::Target);
        let mut registers = RegisterAllocator::at(2);
        assert!(
            select_objects(
                &selector,
                Some(source),
                Some((EffectRecipient::AbilityController, player)),
                &mut registers
            )
            .is_none()
        );
    }
}
