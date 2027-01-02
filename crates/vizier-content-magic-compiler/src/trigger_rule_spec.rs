//! The compiler's form of a rule about how often abilities trigger. Subtype
//! words stay names until the catalog assigns their registry entries.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{
    TargetPredicateInput, TriggerCause, TriggerCauseEvent, TriggerRuleDefinition,
    TriggerRuleEffect, TriggerRuleFilter,
};
use vizier_rules::ObjectPredicate;

use crate::{EffectSpec, StaticRuleEffect, TargetSpecPredicateInput};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriggerRuleFilterSpec {
    pub predicate: ObjectPredicate,
    pub inputs: Vec<TargetSpecPredicateInput>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriggerCauseSpec {
    pub event: TriggerCauseEvent,
    pub object: Option<TriggerRuleFilterSpec>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriggerRuleSpec {
    pub abilities: Option<TriggerRuleFilterSpec>,
    /// Only the room abilities of the dungeons that the controller owns.
    pub own_rooms: bool,
    pub cause: Option<TriggerCauseSpec>,
    pub effect: TriggerRuleEffect,
}

/// The rule that a static ability states. A rule under a condition keeps the
/// ability's guard program, so the effect itself is never wrapped.
pub(crate) fn rule_of(effects: &[EffectSpec]) -> Option<&TriggerRuleSpec> {
    effects.iter().find_map(|effect| {
        if let EffectSpec::StaticEffectDiscardMayTopdeck(StaticRuleEffect::Trigger(rule)) = effect {
            Some(rule.as_ref())
        } else {
            None
        }
    })
}

impl TriggerRuleSpec {
    /// The subtype words that the filters of the rule read.
    pub(crate) fn subtypes(&self) -> impl Iterator<Item = &str> {
        self.abilities
            .iter()
            .chain(self.cause.iter().filter_map(|cause| cause.object.as_ref()))
            .flat_map(|filter| &filter.inputs)
            .filter_map(|input| match input {
                TargetSpecPredicateInput::Subtype(subtype) => Some(subtype.as_str()),
                TargetSpecPredicateInput::Source
                | TargetSpecPredicateInput::Controller
                | TargetSpecPredicateInput::ChosenX
                | TargetSpecPredicateInput::Counted(_)
                | TargetSpecPredicateInput::EventPlayer
                | TargetSpecPredicateInput::SourceSuccessor
                | TargetSpecPredicateInput::EventSuccessor
                | TargetSpecPredicateInput::DefendingPlayer
                | TargetSpecPredicateInput::ActivePlayer
                | TargetSpecPredicateInput::EventObject(_)
                | TargetSpecPredicateInput::ControllerGraveyardSize
                | TargetSpecPredicateInput::SourceTimesKicked
                | TargetSpecPredicateInput::ScaledX { .. }
                | TargetSpecPredicateInput::EventAmount => None,
            })
    }

    /// The catalog's form, with each subtype word bound by `subtype`.
    pub(crate) fn definition<E>(
        &self,
        subtype: impl Fn(&str) -> Result<vizier_content_magic::SubtypeId, E>,
    ) -> Result<TriggerRuleDefinition, E> {
        let filter = |spec: &TriggerRuleFilterSpec| -> Result<TriggerRuleFilter, E> {
            Ok(TriggerRuleFilter {
                predicate: spec.predicate.clone(),
                inputs: spec
                    .inputs
                    .iter()
                    .map(|input| {
                        Ok(match input {
                            TargetSpecPredicateInput::Source => TargetPredicateInput::Source,
                            TargetSpecPredicateInput::Controller => {
                                TargetPredicateInput::Controller
                            }
                            TargetSpecPredicateInput::Subtype(name) => {
                                TargetPredicateInput::Subtype(subtype(name)?)
                            }
                            TargetSpecPredicateInput::ChosenX
                            | TargetSpecPredicateInput::Counted(_)
                            | TargetSpecPredicateInput::EventPlayer
                            | TargetSpecPredicateInput::SourceSuccessor
                            | TargetSpecPredicateInput::EventSuccessor
                            | TargetSpecPredicateInput::DefendingPlayer
                            | TargetSpecPredicateInput::ActivePlayer
                            | TargetSpecPredicateInput::EventObject(_)
                            | TargetSpecPredicateInput::ControllerGraveyardSize
                            | TargetSpecPredicateInput::SourceTimesKicked
                            | TargetSpecPredicateInput::ScaledX { .. }
                            | TargetSpecPredicateInput::EventAmount => {
                                unreachable!("a trigger rule refuses a computed value as it lowers")
                            }
                        })
                    })
                    .collect::<Result<_, E>>()?,
            })
        };
        Ok(TriggerRuleDefinition {
            abilities: self.abilities.as_ref().map(&filter).transpose()?,
            own_rooms: self.own_rooms,
            cause: self
                .cause
                .as_ref()
                .map(|cause| {
                    Ok(TriggerCause {
                        event: cause.event,
                        object: cause.object.as_ref().map(&filter).transpose()?,
                    })
                })
                .transpose()?,
            effect: self.effect,
        })
    }
}
