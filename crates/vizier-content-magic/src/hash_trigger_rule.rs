//! Canonical hashing of a rule about how often abilities trigger. An ability
//! without the rule adds nothing to the hash.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_core::CanonicalHasher;

use crate::{
    TargetPredicateInput, TriggerCauseEvent, TriggerRuleDefinition, TriggerRuleEffect,
    TriggerRuleFilter,
};

pub(super) fn hash(hash: &mut CanonicalHasher, rule: &TriggerRuleDefinition) {
    hash.bytes(b"ability-trigger-rule-v1");
    hash.tag(match rule.effect {
        TriggerRuleEffect::AdditionalTime if rule.own_rooms => 3,
        TriggerRuleEffect::AdditionalTime => 1,
        TriggerRuleEffect::DoesNotTrigger => 2,
    });
    hash_filter(hash, rule.abilities.as_ref());
    match &rule.cause {
        Some(cause) => {
            hash.tag(match cause.event {
                TriggerCauseEvent::Enters => 1,
                TriggerCauseEvent::Dies => 2,
                TriggerCauseEvent::LeavesBattlefield => 3,
                TriggerCauseEvent::Attacks => 4,
                TriggerCauseEvent::CastsOrCopies => 5,
                TriggerCauseEvent::TurnsFaceUp => 6,
                TriggerCauseEvent::Draws => 7,
                TriggerCauseEvent::ControllerGainsLife => 8,
            });
            hash_filter(hash, cause.object.as_ref());
        }
        None => hash.tag(0),
    }
}

fn hash_filter(hash: &mut CanonicalHasher, filter: Option<&TriggerRuleFilter>) {
    let Some(filter) = filter else {
        hash.bool(false);
        return;
    };
    hash.bool(true);
    vizier_rules::program_hash::hash_predicate(hash, &filter.predicate);
    hash.u32(u32::try_from(filter.inputs.len()).unwrap_or(u32::MAX));
    for input in &filter.inputs {
        match input {
            TargetPredicateInput::Controller => hash.tag(1),
            TargetPredicateInput::Subtype(subtype) => {
                hash.tag(2);
                hash.u32(subtype.index());
            }
            TargetPredicateInput::Source => hash.tag(3),
            TargetPredicateInput::ChosenX => hash.tag(4),
            TargetPredicateInput::EventPlayer => hash.tag(6),
            TargetPredicateInput::EventAmount => hash.tag(7),
            TargetPredicateInput::SourceTimesKicked => hash.tag(12),
            TargetPredicateInput::ControllerGraveyardSize => hash.tag(15),
            TargetPredicateInput::ScaledX { times, plus } => {
                hash.tag(14);
                hash.tag(*times);
                hash.tag(*plus);
            }
            TargetPredicateInput::SourceSuccessor => hash.tag(8),
            TargetPredicateInput::EventSuccessor => hash.tag(13),
            TargetPredicateInput::DefendingPlayer => hash.tag(9),
            TargetPredicateInput::ActivePlayer => hash.tag(10),
            TargetPredicateInput::EventObject(number) => {
                hash.tag(11);
                hash.u32(u32::from(number.tag()));
            }
            TargetPredicateInput::Counted { program, register } => {
                hash.tag(5);
                hash.u32(program.index());
                hash.u32(u32::from(*register));
            }
        }
    }
}
