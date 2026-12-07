//! Typed object/player references that can become a target without a new grant.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::Reference;
use vizier_rules::ValueType;

pub(super) fn as_target(
    input: ValueType,
    existing: Option<&(ValueType, Reference)>,
) -> Option<Reference> {
    match input {
        ValueType::Object if matches!(existing, Some((ValueType::Object, Reference::Object))) => {
            Some(Reference::Object)
        }
        ValueType::Player if matches!(existing, Some((ValueType::Player, Reference::Player))) => {
            Some(Reference::Player)
        }
        ValueType::Object
        | ValueType::Player
        | ValueType::Bool
        | ValueType::Int
        | ValueType::ObjectSet
        | ValueType::Region
        | ValueType::Definition
        | ValueType::Ability
        | ValueType::Target
        | ValueType::TargetSet
        | ValueType::Cost
        | ValueType::Payment
        | ValueType::Characteristics
        | ValueType::Duration
        | ValueType::ScheduleBoundary
        | ValueType::EventProposal
        | ValueType::EventSet
        | ValueType::DecisionOptionSet
        | ValueType::Visibility
        | ValueType::Unit
        | ValueType::PlayerSet
        | ValueType::Subtype
        | ValueType::DamageResult
        | ValueType::VoteDomain
        | ValueType::EntryValueDomain
        | ValueType::CapturedRule
        | ValueType::CombatMembership
        | ValueType::CardName
        | ValueType::Color
        | ValueType::CounterKind
        | ValueType::BasicLandType => None,
    }
}
