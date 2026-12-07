//! Compose producers and consumers over typed object-result registers.
use vizier_rules::{
    ActionKind, Capability, IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation, Program,
    ProposalKind, RegionKind, Register, SelectorKind, ValueType,
};

use crate::ability_spec::ObjectSetOperand;
use crate::compiler_continuous_effect::{
    KEYWORD_CAPTURE, captured_keyword_captures, captured_keyword_contribution, target_value_actions,
};
use crate::compiler_object_count::{CountBindings, append_effect, excludes_source, invocation};
use crate::compiler_object_set::{RegisterAllocator, select_objects};
use crate::{
    AbilitySpec, EffectRecipient, EffectSpec, ObjectSetDestruction, ObjectSetZoneChangeFollowup,
    ObjectSetZoneChangeReason, ObjectSetZoneChangeSelection, ZoneMoveDestination,
    ZoneMovePlacement,
};

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    if spec.targets.len() > 1
        || !spec
            .effects
            .iter()
            .any(|effect| matches!(effect, EffectSpec::BindObjectResult { .. }))
    {
        return None;
    }
    let source = spec.effects.iter().any(|effect| match effect {
        EffectSpec::CountedObjects { amount, .. } => excludes_source(amount),
        EffectSpec::BindObjectResult { effect, .. } => matches!(effect.as_ref(),
            EffectSpec::DestroyObjectSet { selector, .. } if selector.exclude_source),
        _ => false,
    });
    let (mut program, bindings, mut registers) = invocation(spec.kind, None, source)?;
    let keyword = spec
        .effects
        .iter()
        .any(|effect| keyword_grant(effect).is_some());
    let ability = (keyword || !spec.targets.is_empty()).then(|| {
        let ability = registers.next(ValueType::Ability);
        program.parameters.push(ability);
        ability
    });
    if keyword {
        program.captures.extend(captured_keyword_captures());
    }
    let targets = spec.targets.first().zip(ability).map(|(target, ability)| {
        announced_objects(&mut program, &mut registers, ability, target.maximum)
    });
    let mut receipts = Vec::new();
    for effect in &spec.effects {
        let binding = CountBindings {
            receipts: &receipts,
            ..bindings
        };
        match effect {
            EffectSpec::BindObjectResult { result, effect } => {
                if receipts.iter().any(|(id, _)| id == result) {
                    return None;
                }
                let output = produce(&mut program, &mut registers, binding, targets, effect)?;
                receipts.push((*result, output));
            }
            EffectSpec::CountedObjects { amount, consumer } => {
                append_effect(&mut program, &mut registers, binding, amount, consumer)?;
            }
            EffectSpec::ObjectSetZoneChange { .. } => {
                append_move(&mut program, &mut registers, binding, targets, effect)?;
            }
            effect => {
                let (objects, keyword) = keyword_grant(effect)?;
                let objects =
                    append_selection(&mut program, &mut registers, binding, targets, objects)?;
                append_keyword(
                    &mut program,
                    &mut registers,
                    ability?,
                    spec.duration.clone()?,
                    objects,
                    keyword,
                );
            }
        }
    }
    program.operations.push(Operation::Return);
    Some(program)
}

fn announced_objects(
    program: &mut Program,
    registers: &mut RegisterAllocator,
    ability: Register,
    maximum: u16,
) -> Register {
    let targets = registers.next(ValueType::TargetSet);
    let objects = registers.next(ValueType::ObjectSet);
    program
        .required_capabilities
        .insert(Capability::CandidateSelection);
    program.operations.extend([
        Operation::Select {
            out: targets,
            selector: SelectorKind::LegalTargets,
            inputs: vec![ability],
            maximum,
        },
        Operation::Select {
            out: objects,
            selector: SelectorKind::ObjectsFromTargets,
            inputs: vec![targets],
            maximum,
        },
    ]);
    objects
}

fn keyword_grant(effect: &EffectSpec) -> Option<(&ObjectSetOperand, crate::GrantedKeyword)> {
    let EffectSpec::ForEachObjectSet { selector, effect } = effect else {
        return None;
    };
    let EffectSpec::GrantKeyword {
        keyword,
        recipient: EffectRecipient::Target,
    } = effect.as_ref()
    else {
        return None;
    };
    Some((selector, *keyword))
}

pub(super) fn contributions(spec: &AbilitySpec) -> Option<Vec<Program>> {
    (spec
        .effects
        .iter()
        .any(|effect| matches!(effect, EffectSpec::BindObjectResult { .. }))
        && spec
            .effects
            .iter()
            .any(|effect| keyword_grant(effect).is_some()))
    .then(|| vec![captured_keyword_contribution()])
}

fn append_keyword(
    program: &mut Program,
    registers: &mut RegisterAllocator,
    ability: Register,
    duration: crate::EffectDuration,
    objects: Register,
    keyword: crate::GrantedKeyword,
) {
    let item = registers.next(ValueType::Object);
    let target = registers.next(ValueType::Target);
    let value = registers.next(ValueType::Int);
    let deadline = registers.next(ValueType::Duration);
    program
        .required_capabilities
        .insert(Capability::CoreAction(ActionKind::CreateContinuousEffect));
    program.operations.push(Operation::ForEach {
        collection: objects,
        item,
        maximum: MAXIMUM_BOUNDED_ITEMS,
        authority: IterationAuthority::FiniteCollection,
        operations: [Operation::AsTarget {
            out: target,
            input: item,
        }]
        .into_iter()
        .chain(target_value_actions(
            [target, ability, value, deadline],
            keyword.runtime_tag(),
            KEYWORD_CAPTURE,
            duration,
        ))
        .collect(),
    });
}

fn produce(
    program: &mut Program,
    registers: &mut RegisterAllocator,
    bindings: CountBindings<'_>,
    targets: Option<Register>,
    effect: &EffectSpec,
) -> Option<Register> {
    if matches!(effect, EffectSpec::ObjectSetZoneChange { .. }) {
        return append_move(program, registers, bindings, targets, effect);
    }
    let EffectSpec::DestroyObjectSet {
        method: ObjectSetDestruction::Immediate,
        selector,
        conditions,
        regeneration_allowed,
    } = effect
    else {
        return None;
    };
    if !conditions.is_empty() {
        return None;
    }
    let (selection, objects) = select_objects(
        selector,
        bindings.source,
        Some((EffectRecipient::AbilityController, bindings.controller)),
        registers,
    )?;
    let regeneration = registers.next(ValueType::Bool);
    let receipt = registers.next(ValueType::ObjectSet);
    program.required_capabilities.extend([
        Capability::RegionQuery,
        Capability::CandidateSelection,
        Capability::ZoneMoveProposal,
    ]);
    program.operations.extend(selection);
    program.operations.extend([
        Operation::ConstBool {
            out: regeneration,
            value: *regeneration_allowed,
        },
        Operation::ProposeEventWithResult {
            out: receipt,
            kind: ProposalKind::DestroyObjects,
            inputs: vec![objects, regeneration],
        },
    ]);
    Some(receipt)
}

fn append_move(
    program: &mut Program,
    registers: &mut RegisterAllocator,
    bindings: CountBindings<'_>,
    targets: Option<Register>,
    effect: &EffectSpec,
) -> Option<Register> {
    let EffectSpec::ObjectSetZoneChange {
        selection: ObjectSetZoneChangeSelection::Operand(objects),
        excluded_types,
        destination,
        reason: ObjectSetZoneChangeReason::Move,
        reveal: false,
        followup: ObjectSetZoneChangeFollowup::None,
    } = effect
    else {
        return None;
    };
    if !excluded_types.is_empty() {
        return None;
    }
    let (region, owner_control, tapped) = match *destination {
        ZoneMoveDestination::SharedRegion {
            region,
            placement: ZoneMovePlacement::Top,
        } if matches!(region, RegionKind::Exile | RegionKind::Battlefield) => {
            (region, false, false)
        }
        ZoneMoveDestination::SourceControllerBattlefield => (RegionKind::Battlefield, false, false),
        ZoneMoveDestination::SourceControllerBattlefieldTapped => {
            (RegionKind::Battlefield, false, true)
        }
        ZoneMoveDestination::OwnerRegion {
            region: RegionKind::Battlefield,
            placement: ZoneMovePlacement::Top,
        } => (RegionKind::Battlefield, true, false),
        ZoneMoveDestination::OwnerBattlefieldTapped => (RegionKind::Battlefield, true, true),
        _ => return None,
    };
    let objects = append_selection(program, registers, bindings, targets, objects)?;
    let destination = append_region(program, registers, region);
    let owner = registers.next(ValueType::Bool);
    let entry = registers.next(ValueType::Bool);
    let receipt = registers.next(ValueType::ObjectSet);
    program
        .captures
        .push(vizier_rules::zone_move_arrivals_capture(receipt)?);
    program
        .required_capabilities
        .insert(Capability::ZoneMoveProposal);
    program.operations.extend([
        Operation::ConstBool {
            out: owner,
            value: owner_control,
        },
        Operation::ConstBool {
            out: entry,
            value: tapped,
        },
        Operation::ProposeEventWithResult {
            out: receipt,
            kind: ProposalKind::ZoneMove,
            inputs: vec![objects, destination, bindings.controller, owner, entry],
        },
    ]);
    Some(receipt)
}

fn append_selection(
    program: &mut Program,
    registers: &mut RegisterAllocator,
    bindings: CountBindings<'_>,
    targets: Option<Register>,
    objects: &ObjectSetOperand,
) -> Option<Register> {
    let (selector, inputs) = match objects {
        ObjectSetOperand::AnnouncedTargets => return targets,
        ObjectSetOperand::Region(selector) => {
            let (selection, objects) = select_objects(
                selector,
                bindings.source,
                Some((EffectRecipient::AbilityController, bindings.controller)),
                registers,
            )?;
            program
                .required_capabilities
                .extend([Capability::RegionQuery, Capability::CandidateSelection]);
            program.operations.extend(selection);
            return Some(objects);
        }
        ObjectSetOperand::Before(result) => {
            return bindings
                .receipts
                .iter()
                .find(|(id, _)| id == result)
                .map(|(_, register)| *register);
        }
        ObjectSetOperand::After(result) => {
            let (_, source) = bindings.receipts.iter().find(|(id, _)| id == result)?;
            let capture = vizier_rules::zone_move_arrivals_capture(*source)?;
            if !program.captures.contains(&capture) {
                return None;
            }
            let out = registers.next(ValueType::ObjectSet);
            program.operations.push(Operation::LoadCapture {
                out,
                capture_tag: capture.tag,
            });
            return Some(out);
        }
        ObjectSetOperand::InRegion { objects, region } => {
            let objects = append_selection(program, registers, bindings, targets, objects)?;
            let region = append_region(program, registers, *region);
            (SelectorKind::ObjectsInSetInRegion, vec![objects, region])
        }
    };
    let out = registers.next(ValueType::ObjectSet);
    program
        .required_capabilities
        .insert(Capability::CandidateSelection);
    program.operations.push(Operation::Select {
        out,
        selector,
        inputs,
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    Some(out)
}

fn append_region(
    program: &mut Program,
    registers: &mut RegisterAllocator,
    kind: RegionKind,
) -> Register {
    let out = registers.next(ValueType::Region);
    program
        .required_capabilities
        .insert(Capability::RegionQuery);
    program.operations.push(Operation::ResolveRegion {
        out,
        kind,
        owner: None,
    });
    out
}
