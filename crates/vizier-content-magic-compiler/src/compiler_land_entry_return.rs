//! Nontargeting entry returns compose the shared movement primitive and choice.
#[cfg(test)]
use crate::AbilityAst;
use crate::{
    EffectCondition, EffectSpec, PermanentType, ResolutionObjectChoiceSpec, TargetSpecPredicate,
    TriggerPlayer, ZoneMoveDestination,
};

fn selector() -> crate::ObjectSetSelector {
    crate::ObjectSetSelector {
        color: None,
        color_negated: false,
        region: vizier_rules::RegionKind::Battlefield,
        region_owner: None,
        permanent_types: vec![PermanentType::Land],
        controller: Some(crate::EffectRecipient::AbilityController),
        owner: None,
        required_subtypes: Vec::new(),
        excluded_subtypes: Vec::new(),
        excluded_keywords: Vec::new(),
        nontoken: false,
        tapped: None,
        tap_history: crate::ObjectSetTapHistory::Any,
        original_expansion: None,
        exclude_source: false,
    }
}

#[cfg(test)]
pub(super) fn entry_return(
    followup: Option<(String, u16)>,
) -> (AbilityAst, &'static str, &'static str) {
    let mut effects = vec![EffectSpec::Primitive(
        crate::EffectPrimitive::MoveObjectSet {
            choice: vizier_content_text::effect::ObjectSetChoice::One,
            selection: crate::MagicMovementSetSelection {
                selector: selector(),
                object_owner: None,
            },
            destination: ZoneMoveDestination::OwnerHand,
        },
    )];
    if let Some((subtype, count)) = followup {
        let mut matching = selector();
        matching.controller = None;
        matching.permanent_types.clear();
        matching.exclude_source = true;
        matching.required_subtypes = vec![subtype];
        effects.push(EffectSpec::Conditional {
            condition: EffectCondition::ResolutionObjectMatches(Box::new(matching)),
            effect: Box::new(crate::compiler_ordered_zones::surveil::effect(count)),
            otherwise: None,
        });
    }
    (
        crate::compiler_triggers::enter_draw::source_entry_effects(effects, Vec::new()),
        "trigger.source_entry_return_controlled_land",
        "trigger.source_entry_return_controlled_land",
    )
}

pub(crate) fn choice(effects: &[EffectSpec]) -> Option<ResolutionObjectChoiceSpec> {
    let EffectSpec::Primitive(crate::EffectPrimitive::MoveObjectSet {
        choice: vizier_content_text::effect::ObjectSetChoice::One,
        selection,
        destination: ZoneMoveDestination::OwnerHand,
    }) = effects.first()?
    else {
        return None;
    };
    (selection.selector == selector() && selection.object_owner.is_none()).then_some(())?;
    Some(land_choice())
}

pub(crate) fn land_choice() -> ResolutionObjectChoiceSpec {
    ResolutionObjectChoiceSpec {
        predicate: TargetSpecPredicate::SourceControllerPermanentTypes(vec![PermanentType::Land]),
        source_player: TriggerPlayer::AbilityController,
        chooser: TriggerPlayer::AbilityController,
        minimum: 1,
        maximum: 1,
        reveal: false,
    }
}

pub(crate) fn lower(spec: &crate::AbilitySpec) -> Option<vizier_rules::Program> {
    (spec.kind == crate::AbilityKind::Triggered && spec.targets.is_empty()).then_some(())?;
    choice(&spec.effects)?;
    let followup = match &spec.effects[1..] {
        [] => None,
        [
            EffectSpec::Conditional {
                condition: EffectCondition::ResolutionObjectMatches(matching),
                effect,
                otherwise: None,
            },
        ] => {
            let mut expected = selector();
            expected.controller = None;
            expected.permanent_types.clear();
            expected.exclude_source = true;
            expected
                .required_subtypes
                .clone_from(&matching.required_subtypes);
            (matching.as_ref() == &expected && matching.required_subtypes.len() == 1)
                .then_some(())?;
            let EffectSpec::ReorderRegionTop {
                count,
                destination:
                    Some(ZoneMoveDestination::PlayerRegion {
                        region: vizier_rules::RegionKind::Graveyard,
                        player: crate::EffectPlayer::AbilityController,
                        placement: crate::ZoneMovePlacement::Top,
                    }),
            } = effect.as_ref()
            else {
                return None;
            };
            Some((matching.required_subtypes[0].as_str(), *count))
        }
        _ => return None,
    };
    Some(vizier_content_magic::land_entry_return::program(followup))
}

#[cfg(test)]
#[path = "compiler_land_entry_return_tests.rs"]
mod tests;

#[cfg(test)]
pub(crate) fn assert_entry_return_contract() {
    tests::entry_return_compiles_roundtrips_and_renders_without_identity();
    tests::entry_return_decoder_rejects_a_changed_move_or_missing_rider_guard();
}
