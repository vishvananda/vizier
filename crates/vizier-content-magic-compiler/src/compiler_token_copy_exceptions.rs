//! Printed self-copy exceptions lower into copiable values and a delayed companion.
use crate::{
    AbilityAst, AbilityKind, AbilitySpec, EffectSpec, TokenSpec, TriggerControllerScope,
    TriggerEventKind, TriggerStep,
};
use vizier_rules::{ScheduleBoundaryKind, ScheduleStep};

pub(crate) fn combat_self_copy(
    keyword: crate::GrantedKeyword,
) -> (AbilityAst, &'static str, &'static str) {
    let mut ast = crate::compiler_triggers::source_death_trigger_ast(
        EffectSpec::TokenCopyWithKeywordException {
            token: TokenSpec {
                mana_cost: None,
                supertypes: Vec::new(),
                transform_into: None,
                entry_mode: crate::TokenEntryMode::Standard,
                name: "Copy Token".to_owned(),
                copy_target: true,
                colors: Vec::new(),
                permanent_types: vec![crate::PermanentType::Creature],
                subtypes: Vec::new(),
                power: 0,
                toughness: 0,
                keywords: vec![keyword],
                abilities: Vec::new(),
                abilities_as_sentence: false,
                self_reference_is_creature: true,
            },
            keyword,
            loses_soulbond: true,
            boundary: ScheduleBoundaryKind::any(ScheduleStep::EndOfCombat),
        },
    );
    let AbilityAst::TriggeredEffects { trigger, .. } = &mut ast else {
        unreachable!()
    };
    trigger.event = TriggerEventKind::StepOrPhase;
    trigger.from_zone = None;
    trigger.to_zone = None;
    trigger.step = Some(TriggerStep::BeginningOfCombat);
    trigger.controller_scope = TriggerControllerScope::SourceController;
    (
        ast,
        "trigger.self_copy_keyword_exception",
        "object.self_copy_keyword_exception",
    )
}

pub(crate) fn schedule(spec: &AbilitySpec) -> Option<crate::compiler_schedule::ScheduledPlan> {
    if !matches!(spec.kind, AbilityKind::Triggered | AbilityKind::Activated)
        || !spec.targets.is_empty()
    {
        return None;
    }
    let [
        EffectSpec::TokenCopyWithKeywordException {
            keyword,
            loses_soulbond,
            boundary,
            ..
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    Some(crate::compiler_schedule::ScheduledPlan::new(
        vizier_content_magic::token_copy_program::program(
            keyword.runtime_tag(),
            *loses_soulbond,
            *boundary,
            match spec.kind {
                AbilityKind::Activated => vizier_rules::ProgramKind::Resolution,
                AbilityKind::Triggered => vizier_rules::ProgramKind::TriggerResolution,
                AbilityKind::Spell | AbilityKind::Static => return None,
            },
        ),
        crate::compiler_schedule::DelayedTiming::Boundary(*boundary),
        crate::compiler_schedule::ScheduledAction::MoveCapturedObject(
            crate::ZoneMoveDestination::SharedRegion {
                region: vizier_rules::RegionKind::Exile,
                placement: crate::ZoneMovePlacement::Top,
            },
        ),
    ))
}

pub(crate) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    let EffectSpec::TokenCopyWithKeywordException {
        token,
        keyword,
        loses_soulbond,
        boundary,
    } = effect
    else {
        return false;
    };
    hash.bytes(b"effect.create-source-copy-token-v1");
    hash.i64(keyword.runtime_tag());
    hash.bool(*loses_soulbond);
    hash.tag(boundary.tag());
    crate::hash::hash_token_spec(hash, &crate::ResolutionNumberExpression::Constant(1), token);
    true
}
