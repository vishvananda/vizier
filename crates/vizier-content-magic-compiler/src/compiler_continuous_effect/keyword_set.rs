use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, IterationAuthority,
    MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind, Register, ValueType,
};

use crate::compiler_continuous_captures::target_value_effect_captures;
use crate::compiler_continuous_effect::{KEYWORD_CAPTURE, target_value_actions};
use crate::{
    AbilitySpec, EffectDuration, EffectRecipient, EffectSpec, GrantedKeyword, ObjectSetSelector,
    PermanentSetColor, StaticControllerScope, StaticObjectRelation, StaticPermanentEffect,
    StaticPermanentSelector,
};

pub(super) fn selected_keyword_removal_contributions(spec: &AbilitySpec) -> Option<Vec<Program>> {
    let [EffectSpec::StaticSelectedPermanentEffects { effects, .. }] = spec.effects.as_slice()
    else {
        return None;
    };
    (matches!(
        spec.kind,
        crate::AbilityKind::Spell | crate::AbilityKind::Activated
    ) && spec.duration == Some(EffectDuration::UntilEndOfTurn)
        && matches!(
            effects.as_slice(),
            [StaticPermanentEffect::RemoveKeyword(_)]
        ))
    .then(|| vec![super::keyword_removal::captured_target_keyword_removal_contribution()])
}

pub(crate) fn selected_keyword_removal_resolution(
    selector: &StaticPermanentSelector,
    keyword: GrantedKeyword,
    duration: EffectDuration,
) -> Option<Program> {
    let selector = object_selector(selector)?;
    let mut parameters = Vec::new();
    let controller = if selector.controller == Some(EffectRecipient::AbilityController) {
        let controller = Register::new(0, ValueType::Player);
        parameters.push(controller);
        Some((EffectRecipient::AbilityController, controller))
    } else {
        None
    };
    let ability = Register::new(
        u16::try_from(parameters.len()).expect("keyword-set parameter count"),
        ValueType::Ability,
    );
    parameters.push(ability);
    let mut registers = crate::compiler_object_set::RegisterAllocator::at(
        u16::try_from(parameters.len()).expect("keyword-set register count"),
    );
    let (mut operations, selected) =
        crate::compiler_object_set::select_objects(&selector, None, controller, &mut registers)?;
    let object = registers.next(ValueType::Object);
    let target = registers.next(ValueType::Target);
    let keyword_register = registers.next(ValueType::Int);
    let duration_register = registers.next(ValueType::Duration);
    operations.push(Operation::ForEach {
        collection: selected,
        item: object,
        maximum: MAXIMUM_BOUNDED_ITEMS,
        authority: IterationAuthority::FiniteCollection,
        operations: [Operation::AsTarget {
            out: target,
            input: object,
        }]
        .into_iter()
        .chain(target_value_actions(
            [target, ability, keyword_register, duration_register],
            keyword.runtime_tag(),
            KEYWORD_CAPTURE,
            duration,
        ))
        .collect(),
    });
    operations.push(Operation::Return);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters,
        captures: target_value_effect_captures(KEYWORD_CAPTURE),
        required_capabilities: BTreeSet::from([
            Capability::RegionQuery,
            Capability::CandidateSelection,
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
        ]),
        operations,
    })
}

fn object_selector(selector: &StaticPermanentSelector) -> Option<ObjectSetSelector> {
    if selector.object_filter.is_some()
        || !selector.excluded_permanent_types.is_empty()
        || selector.source_tapped.is_some()
        || selector.attacking
        || selector.object_relation != StaticObjectRelation::Any
    {
        return None;
    }
    let controller = match selector.controller {
        StaticControllerScope::Any => None,
        StaticControllerScope::SourceController => Some(EffectRecipient::AbilityController),
        StaticControllerScope::EnchantedPlayer => return None,
        StaticControllerScope::OpponentOfSourceController => {
            Some(EffectRecipient::OpponentsOfAbilityController)
        }
    };
    Some(ObjectSetSelector {
        color: selector.color.map(PermanentSetColor::Constant),
        color_negated: false,
        region: vizier_rules::RegionKind::Battlefield,
        region_owner: None,
        permanent_types: selector.permanent_types.clone(),
        controller,
        owner: None,
        required_subtypes: selector.subtypes.clone(),
        excluded_subtypes: Vec::new(),
        excluded_keywords: Vec::new(),
        nontoken: false,
        tap_history: crate::ObjectSetTapHistory::Any,
        original_expansion: None,
        exclude_source: false,
        tapped: selector.tapped,
    })
}
