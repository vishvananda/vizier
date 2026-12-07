//! One-shot characteristic selections reuse the static characteristic vocabulary.
use crate::{
    AbilityAst, CardTypeChangeMode, EffectDuration, EffectRecipient, EffectSpec,
    StaticControllerScope, StaticObjectRelation, StaticPermanentEffect as Part,
    StaticPermanentSelector,
};

#[path = "compiler_activated_characteristic_bundle_lower.rs"]
mod lowering;
pub(super) use lowering::{contributions, lower};

pub(crate) fn activated(
    activation: crate::ActivationSpec,
    additional_costs: Vec<crate::AdditionalCostSpec>,
    targets: Vec<crate::TargetSpec>,
    condition: Option<String>,
    parts: Vec<Part>,
    grant: Option<(AbilityAst, &'static str, &'static str)>,
    duration: EffectDuration,
) -> (AbilityAst, &'static str, &'static str) {
    let relation = if targets.is_empty() {
        StaticObjectRelation::Source
    } else {
        StaticObjectRelation::Any
    };
    let mut selector = StaticPermanentSelector {
        permanent_types: Vec::new(),
        excluded_permanent_types: Vec::new(),
        subtypes: condition.into_iter().collect(),
        supertype: None,
        color: None,
        color_negated: false,
        controller: StaticControllerScope::Any,
        tapped: None,
        source_tapped: None,
        with_counter: None,
        attacking: false,
        blocking: false,
        object_relation: relation,
    };
    // This selector's only predicate is the optional subject subtype at resolution.
    selector.subtypes.sort();
    let mut effects = vec![EffectSpec::StaticSelectedPermanentEffects {
        selector,
        effects: parts,
    }];
    if let Some((granted, syntax, mechanic)) = grant {
        effects.push(EffectSpec::GiveAbility {
            recipient: if relation == StaticObjectRelation::Source {
                EffectRecipient::Source
            } else {
                EffectRecipient::Target
            },
            granted: Box::new(granted),
            granted_syntax: syntax,
            granted_mechanic: mechanic,
            granted_ability_ordinal: 0,
        });
    }
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs,
            targets,
            mode_choice: None,
            effects,
            duration: Some(duration),
        },
        "activated.selected_characteristic_change",
        "continuous.selected_characteristic_change",
    )
}

pub(crate) fn subtype_parts<'a>(
    subtypes: impl Iterator<Item = &'a str>,
    replace: bool,
) -> Option<Vec<Part>> {
    let mut parts = Vec::new();
    for (index, subtype) in subtypes.enumerate() {
        vizier_content_magic::characteristic_subtype_tag(subtype)?;
        parts.push(Part::ChangeCardTypes {
            card_types: if index == 0 {
                vec![crate::PermanentType::Creature]
            } else {
                Vec::new()
            },
            subtype: Some(subtype.to_owned()),
            type_change: if index == 0 && replace {
                CardTypeChangeMode::RetainCardTypesReplaceCreatureSubtypes
            } else {
                CardTypeChangeMode::RetainExisting
            },
        });
    }
    (!parts.is_empty()).then_some(parts)
}
