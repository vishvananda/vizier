#![forbid(clippy::wildcard_enum_match_arm)]
use std::collections::BTreeMap;

use vizier_content_magic::{
    AbilityDefId, BasicLandType, CardDefId, CardNameId, CardTypeId, ColorSet, FaceDefId,
    KeywordAbilityId, ProgramId, SubtypeId, SupertypeId, TokenDefId, TypeLine,
};
use vizier_core::{
    CheckedI64, ClientCommandId, DenseId, EntityId as DomainEntityId, EventSeq, Hash256, ObjectId,
    PlayerId, RngAlgorithm,
};
use vizier_protocol::vizier::{core::v1 as core, mtg::v2 as wire};

use super::{WireError, WireErrorKind, bounded, decode_step, encode_step, required};
use crate::state::{
    AbilityInstanceId, ActionOccurrenceId, BandId, CardComponentId, CauseRef, Color, CombatId,
    ComponentOwner, ContinuationId, CostComponentId, CounterKindId, DesignationKindId,
    DesignationOccurrenceId, DesignationState, Duration, EffectDependencyId, EffectKindId,
    EventProvenance, FaceDownCastMana, FaceOrientation, FaceState, FormatRuleId, GameInstanceId,
    KnowledgeGrantId, LastKnownId, ManaRestrictionId, ManaRiderId, ModeId, ObjectLineageId,
    ObjectLocation, ObjectReference, OwnerBindingId, OwnerBindingKindId, PredicateId, RecordId,
    RecordSchemaId, ReplacementClassId, RuleTag, RulesSource, SeatId, SelectorId,
    TargetOccurrenceId, TargetRef, TargetSpecId, TeamId, Timestamp, TransactionId, TriggerId,
    TurnId, TurnIdRef, TypedValue, VariableId,
};
use crate::{DamageInterceptionKind, ObjectGroupChoiceKind, ReplacementChoiceKind};

macro_rules! dense_id_codec {
    ($encode:ident, $decode:ident, $domain:ty, $wire:ty) => {
        pub(crate) fn $encode(value: $domain) -> $wire {
            let mut encoded = <$wire>::default();
            encoded.value = value.index();
            encoded
        }

        pub(crate) fn $decode(
            value: Option<$wire>,
            field: &'static str,
        ) -> Result<$domain, WireError> {
            Ok(DenseId::from_index(required(value, field)?.value))
        }
    };
}

macro_rules! scalar_id_codec {
    ($encode:ident, $decode:ident, $domain:ident, $wire:ty) => {
        pub(crate) fn $encode(value: $domain) -> $wire {
            let mut encoded = <$wire>::default();
            encoded.value = value.0;
            encoded
        }

        pub(crate) fn $decode(
            value: Option<$wire>,
            field: &'static str,
        ) -> Result<$domain, WireError> {
            Ok($domain(required(value, field)?.value))
        }
    };
}

dense_id_codec!(
    encode_game_id,
    decode_game_id,
    GameInstanceId,
    wire::GameInstanceId
);
dense_id_codec!(
    encode_region_id,
    decode_region_id,
    crate::state::RegionId,
    wire::RegionId
);
dense_id_codec!(
    encode_component_id,
    decode_component_id,
    CardComponentId,
    wire::CardComponentId
);
dense_id_codec!(
    encode_owner_binding_id,
    decode_owner_binding_id,
    OwnerBindingId,
    wire::OwnerBindingId
);
dense_id_codec!(encode_lki_id, decode_lki_id, LastKnownId, wire::LastKnownId);
dense_id_codec!(encode_record_id, decode_record_id, RecordId, wire::RecordId);
dense_id_codec!(
    encode_card_id,
    decode_card_id,
    CardDefId,
    wire::CardDefinitionId
);
dense_id_codec!(
    encode_token_id,
    decode_token_id,
    TokenDefId,
    wire::TokenDefinitionId
);
dense_id_codec!(
    encode_face_id,
    decode_face_id,
    FaceDefId,
    wire::FaceDefinitionId
);
dense_id_codec!(
    encode_ability_definition_id,
    decode_ability_definition_id,
    AbilityDefId,
    wire::AbilityDefinitionId
);
dense_id_codec!(
    encode_keyword_ability_id,
    decode_keyword_ability_id,
    KeywordAbilityId,
    wire::KeywordAbilityId
);
dense_id_codec!(
    encode_program_id,
    decode_program_id,
    ProgramId,
    wire::ProgramId
);
dense_id_codec!(
    encode_card_name_id,
    decode_card_name_id,
    CardNameId,
    wire::CardNameId
);

// The v2 protocol predates the generic scalar basic-land-type choice and has
// no oneof arm for it. Keep the transport round-trip lossless without
// changing that protocol from this engine-only crate: the high CardNameId
// range is outside the catalog's dense registry and is reserved as a private
// tagged representation for this value domain.
const BASIC_LAND_TYPE_DECISION_MARKER: u32 = u32::MAX - 9;

pub(crate) fn encode_basic_land_type_decision(value: BasicLandType) -> wire::CardNameId {
    let index = BasicLandType::ALL
        .into_iter()
        .position(|candidate| candidate == value)
        .expect("basic land type is in the canonical domain");
    wire::CardNameId {
        value: BASIC_LAND_TYPE_DECISION_MARKER + u32::try_from(index).expect("bounded index"),
    }
}

pub(crate) fn decode_basic_land_type_decision(value: wire::CardNameId) -> Option<BasicLandType> {
    value
        .value
        .checked_sub(BASIC_LAND_TYPE_DECISION_MARKER)
        .and_then(|index| {
            BasicLandType::ALL
                .get(usize::try_from(index).ok()?)
                .copied()
        })
}

/// Sentinel range in `CardNameId` carrying `DeckCardType` without a proto change.
const CARD_TYPE_DECISION_MARKER: u32 = u32::MAX - 32;

pub(crate) fn encode_card_type_decision(
    value: vizier_content_magic::DeckCardType,
) -> wire::CardNameId {
    wire::CardNameId {
        value: CARD_TYPE_DECISION_MARKER + u32::from(value.tag() - 1),
    }
}

pub(crate) fn decode_card_type_decision(
    value: wire::CardNameId,
) -> Option<vizier_content_magic::DeckCardType> {
    let index = value.value.checked_sub(CARD_TYPE_DECISION_MARKER)?;
    vizier_content_magic::DeckCardType::ALL
        .get(usize::try_from(index).ok()?)
        .copied()
}

dense_id_codec!(
    encode_supertype_id,
    decode_supertype_id,
    SupertypeId,
    wire::SupertypeId
);
dense_id_codec!(
    encode_card_type_id,
    decode_card_type_id,
    CardTypeId,
    wire::CardTypeId
);
dense_id_codec!(
    encode_subtype_id,
    decode_subtype_id,
    SubtypeId,
    wire::SubtypeId
);

scalar_id_codec!(encode_team_id, decode_team_id, TeamId, wire::TeamId);
scalar_id_codec!(encode_rule_tag, decode_rule_tag, RuleTag, wire::RuleTag);
scalar_id_codec!(
    encode_counter_kind_id,
    decode_counter_kind_id,
    CounterKindId,
    wire::CounterKindId
);

pub(crate) const fn encode_damage_interception_kind(value: DamageInterceptionKind) -> i32 {
    match value {
        DamageInterceptionKind::Prevention => wire::DamageInterceptionKind::Prevention as i32,
        DamageInterceptionKind::Redirection => wire::DamageInterceptionKind::Redirection as i32,
        DamageInterceptionKind::Decline => wire::DamageInterceptionKind::Decline as i32,
        DamageInterceptionKind::Replacement => wire::DamageInterceptionKind::Replacement as i32,
    }
}

pub(crate) fn decode_damage_interception_kind(
    value: i32,
    field: &'static str,
) -> Result<DamageInterceptionKind, WireError> {
    match wire::DamageInterceptionKind::try_from(value) {
        Ok(wire::DamageInterceptionKind::Prevention) => Ok(DamageInterceptionKind::Prevention),
        Ok(wire::DamageInterceptionKind::Redirection) => Ok(DamageInterceptionKind::Redirection),
        Ok(wire::DamageInterceptionKind::Decline) => Ok(DamageInterceptionKind::Decline),
        Ok(wire::DamageInterceptionKind::Replacement) => Ok(DamageInterceptionKind::Replacement),
        Ok(wire::DamageInterceptionKind::Unspecified) | Err(_) => {
            Err(WireError::new(super::WireErrorKind::UnknownEnum, field))
        }
    }
}

pub(crate) const fn encode_damage_interception_basis(
    value: vizier_magic::DamageInterceptionBasis,
) -> i32 {
    use vizier_magic::DamageInterceptionBasis as Basis;
    match value {
        Basis::CreatedEffect => wire::DamageInterceptionBasis::CreatedEffect as i32,
        Basis::StaticAbility => wire::DamageInterceptionBasis::StaticAbility as i32,
        Basis::CounterBacked => wire::DamageInterceptionBasis::CounterBacked as i32,
    }
}

pub(crate) fn decode_damage_interception_basis(
    value: i32,
    field: &'static str,
) -> Result<vizier_magic::DamageInterceptionBasis, WireError> {
    use vizier_magic::DamageInterceptionBasis as Basis;
    match wire::DamageInterceptionBasis::try_from(value) {
        Ok(wire::DamageInterceptionBasis::CreatedEffect) => Ok(Basis::CreatedEffect),
        Ok(wire::DamageInterceptionBasis::StaticAbility) => Ok(Basis::StaticAbility),
        Ok(wire::DamageInterceptionBasis::CounterBacked) => Ok(Basis::CounterBacked),
        Ok(wire::DamageInterceptionBasis::Unspecified) | Err(_) => {
            Err(WireError::new(super::WireErrorKind::UnknownEnum, field))
        }
    }
}

pub(crate) const fn encode_replacement_choice_kind(value: ReplacementChoiceKind) -> i32 {
    match value {
        ReplacementChoiceKind::SkipDraw => wire::ReplacementChoiceKind::SkipDraw as i32,
        ReplacementChoiceKind::SkipTurn => wire::ReplacementChoiceKind::SkipTurn as i32,
        ReplacementChoiceKind::DeathExile => wire::ReplacementChoiceKind::DeathExile as i32,
        ReplacementChoiceKind::DeathReturnToHand => {
            wire::ReplacementChoiceKind::DeathReturnToHand as i32
        }
        ReplacementChoiceKind::LifeGainWithDraw => {
            wire::ReplacementChoiceKind::LifeGainWithDraw as i32
        }
        ReplacementChoiceKind::Regeneration => wire::ReplacementChoiceKind::Regeneration as i32,
        ReplacementChoiceKind::UmbraArmor => wire::ReplacementChoiceKind::UmbraArmor as i32,
        ReplacementChoiceKind::AuraIndestructible => {
            wire::ReplacementChoiceKind::AuraIndestructible as i32
        }
        ReplacementChoiceKind::DestructionRemoveDamage => {
            wire::ReplacementChoiceKind::DestructionRemoveDamage as i32
        }
        ReplacementChoiceKind::ShieldCounter => wire::ReplacementChoiceKind::ShieldCounter as i32,
        ReplacementChoiceKind::DeathToLibrary => wire::ReplacementChoiceKind::DeathToLibrary as i32,
        ReplacementChoiceKind::LifeGainAsLoss => wire::ReplacementChoiceKind::LifeGainAsLoss as i32,
        ReplacementChoiceKind::LifeGainPrevented => {
            wire::ReplacementChoiceKind::LifeGainPrevented as i32
        }
        ReplacementChoiceKind::CountMultiplied => {
            wire::ReplacementChoiceKind::CountMultiplied as i32
        }
        ReplacementChoiceKind::CountIncreased => wire::ReplacementChoiceKind::CountIncreased as i32,
        ReplacementChoiceKind::CountHalved => wire::ReplacementChoiceKind::CountHalved as i32,
        ReplacementChoiceKind::CountOfTokens => wire::ReplacementChoiceKind::CountOfTokens as i32,
        ReplacementChoiceKind::CopyAttachedTokens => {
            wire::ReplacementChoiceKind::CopyAttachedTokens as i32
        }
        ReplacementChoiceKind::MayCopyCreatureTokens => {
            wire::ReplacementChoiceKind::MayCopyCreatureTokens as i32
        }
        ReplacementChoiceKind::TokenCopyCreature => {
            wire::ReplacementChoiceKind::TokenCopyCreature as i32
        }
    }
}

pub(crate) fn decode_replacement_choice_kind(
    value: i32,
    field: &'static str,
) -> Result<ReplacementChoiceKind, WireError> {
    match wire::ReplacementChoiceKind::try_from(value) {
        Ok(wire::ReplacementChoiceKind::SkipDraw) => Ok(ReplacementChoiceKind::SkipDraw),
        Ok(wire::ReplacementChoiceKind::SkipTurn) => Ok(ReplacementChoiceKind::SkipTurn),
        Ok(wire::ReplacementChoiceKind::DeathExile) => Ok(ReplacementChoiceKind::DeathExile),
        Ok(wire::ReplacementChoiceKind::DeathReturnToHand) => {
            Ok(ReplacementChoiceKind::DeathReturnToHand)
        }
        Ok(wire::ReplacementChoiceKind::LifeGainAsLoss) => {
            Ok(ReplacementChoiceKind::LifeGainAsLoss)
        }
        Ok(wire::ReplacementChoiceKind::LifeGainPrevented) => {
            Ok(ReplacementChoiceKind::LifeGainPrevented)
        }
        Ok(wire::ReplacementChoiceKind::CountMultiplied) => {
            Ok(ReplacementChoiceKind::CountMultiplied)
        }
        Ok(wire::ReplacementChoiceKind::CountIncreased) => {
            Ok(ReplacementChoiceKind::CountIncreased)
        }
        Ok(wire::ReplacementChoiceKind::CountHalved) => Ok(ReplacementChoiceKind::CountHalved),
        Ok(wire::ReplacementChoiceKind::CountOfTokens) => Ok(ReplacementChoiceKind::CountOfTokens),
        Ok(wire::ReplacementChoiceKind::CopyAttachedTokens) => {
            Ok(ReplacementChoiceKind::CopyAttachedTokens)
        }
        Ok(wire::ReplacementChoiceKind::MayCopyCreatureTokens) => {
            Ok(ReplacementChoiceKind::MayCopyCreatureTokens)
        }
        Ok(wire::ReplacementChoiceKind::TokenCopyCreature) => {
            Ok(ReplacementChoiceKind::TokenCopyCreature)
        }
        Ok(wire::ReplacementChoiceKind::DeathToLibrary) => {
            Ok(ReplacementChoiceKind::DeathToLibrary)
        }
        Ok(wire::ReplacementChoiceKind::LifeGainWithDraw) => {
            Ok(ReplacementChoiceKind::LifeGainWithDraw)
        }
        Ok(wire::ReplacementChoiceKind::Regeneration) => Ok(ReplacementChoiceKind::Regeneration),
        Ok(wire::ReplacementChoiceKind::UmbraArmor) => Ok(ReplacementChoiceKind::UmbraArmor),
        Ok(wire::ReplacementChoiceKind::AuraIndestructible) => {
            Ok(ReplacementChoiceKind::AuraIndestructible)
        }
        Ok(wire::ReplacementChoiceKind::DestructionRemoveDamage) => {
            Ok(ReplacementChoiceKind::DestructionRemoveDamage)
        }
        Ok(wire::ReplacementChoiceKind::ShieldCounter) => Ok(ReplacementChoiceKind::ShieldCounter),
        Ok(wire::ReplacementChoiceKind::Unspecified) | Err(_) => {
            Err(WireError::new(super::WireErrorKind::UnknownEnum, field))
        }
    }
}

pub(crate) const fn encode_object_group_choice_kind(value: ObjectGroupChoiceKind) -> i32 {
    const PUT_PERMANENT_FROM_HAND_KIND: i32 = 7;
    match value {
        ObjectGroupChoiceKind::MiracleReveal => wire::ObjectGroupChoiceKind::MiracleReveal as i32,
        ObjectGroupChoiceKind::CostPayment => wire::ObjectGroupChoiceKind::CostPayment as i32,
        ObjectGroupChoiceKind::CleanupDiscard => wire::ObjectGroupChoiceKind::CleanupDiscard as i32,
        ObjectGroupChoiceKind::SacrificePermanents => {
            wire::ObjectGroupChoiceKind::SacrificePermanents as i32
        }
        ObjectGroupChoiceKind::LibrarySelection => {
            wire::ObjectGroupChoiceKind::LibrarySelection as i32
        }
        ObjectGroupChoiceKind::OpeningHandBottom => {
            wire::ObjectGroupChoiceKind::OpeningHandBottom as i32
        }
        ObjectGroupChoiceKind::CoordinatedLandSelection => {
            wire::ObjectGroupChoiceKind::CoordinatedLandSelection as i32
        }
        ObjectGroupChoiceKind::PutPermanentFromHand => PUT_PERMANENT_FROM_HAND_KIND,
        ObjectGroupChoiceKind::RevealHandCards => {
            wire::ObjectGroupChoiceKind::RevealHandCards as i32
        }
        ObjectGroupChoiceKind::PhaseOutSubset => wire::ObjectGroupChoiceKind::PhaseOutSubset as i32,
        ObjectGroupChoiceKind::CommanderReturn => {
            wire::ObjectGroupChoiceKind::CommanderReturn as i32
        }
        ObjectGroupChoiceKind::FaceUpHost => wire::ObjectGroupChoiceKind::FaceUpHost as i32,
        ObjectGroupChoiceKind::PlayerOrPlaneswalker => {
            wire::ObjectGroupChoiceKind::PlayerOrPlaneswalker as i32
        }
    }
}

pub(crate) fn decode_object_group_choice_kind(
    value: i32,
    field: &'static str,
) -> Result<ObjectGroupChoiceKind, WireError> {
    const PUT_PERMANENT_FROM_HAND_KIND: i32 = 7;
    if value == PUT_PERMANENT_FROM_HAND_KIND {
        return Ok(ObjectGroupChoiceKind::PutPermanentFromHand);
    }
    match wire::ObjectGroupChoiceKind::try_from(value) {
        Ok(wire::ObjectGroupChoiceKind::MiracleReveal) => Ok(ObjectGroupChoiceKind::MiracleReveal),
        Ok(wire::ObjectGroupChoiceKind::CostPayment) => Ok(ObjectGroupChoiceKind::CostPayment),
        Ok(wire::ObjectGroupChoiceKind::CleanupDiscard) => {
            Ok(ObjectGroupChoiceKind::CleanupDiscard)
        }
        Ok(wire::ObjectGroupChoiceKind::SacrificePermanents) => {
            Ok(ObjectGroupChoiceKind::SacrificePermanents)
        }
        Ok(wire::ObjectGroupChoiceKind::LibrarySelection) => {
            Ok(ObjectGroupChoiceKind::LibrarySelection)
        }
        Ok(wire::ObjectGroupChoiceKind::OpeningHandBottom) => {
            Ok(ObjectGroupChoiceKind::OpeningHandBottom)
        }
        Ok(wire::ObjectGroupChoiceKind::CoordinatedLandSelection) => {
            Ok(ObjectGroupChoiceKind::CoordinatedLandSelection)
        }
        Ok(wire::ObjectGroupChoiceKind::RevealHandCards) => {
            Ok(ObjectGroupChoiceKind::RevealHandCards)
        }
        Ok(wire::ObjectGroupChoiceKind::PhaseOutSubset) => {
            Ok(ObjectGroupChoiceKind::PhaseOutSubset)
        }
        Ok(wire::ObjectGroupChoiceKind::CommanderReturn) => {
            Ok(ObjectGroupChoiceKind::CommanderReturn)
        }
        Ok(wire::ObjectGroupChoiceKind::FaceUpHost) => Ok(ObjectGroupChoiceKind::FaceUpHost),
        Ok(wire::ObjectGroupChoiceKind::PlayerOrPlaneswalker) => {
            Ok(ObjectGroupChoiceKind::PlayerOrPlaneswalker)
        }
        Ok(wire::ObjectGroupChoiceKind::Unspecified) | Err(_) => {
            Err(WireError::new(super::WireErrorKind::UnknownEnum, field))
        }
    }
}

pub(crate) const fn encode_rng_algorithm(value: RngAlgorithm) -> i32 {
    match value {
        RngAlgorithm::VizierChaCha20V1 => core::rng_state::Algorithm::VizierChacha20V1 as i32,
    }
}

pub(crate) fn decode_rng_algorithm(
    value: i32,
    field: &'static str,
) -> Result<RngAlgorithm, WireError> {
    match core::rng_state::Algorithm::try_from(value) {
        Ok(core::rng_state::Algorithm::VizierChacha20V1) => Ok(RngAlgorithm::VizierChaCha20V1),
        Ok(core::rng_state::Algorithm::Unspecified) | Err(_) => {
            Err(WireError::new(super::WireErrorKind::UnknownEnum, field))
        }
    }
}
scalar_id_codec!(
    encode_ability_instance_id,
    decode_ability_instance_id,
    AbilityInstanceId,
    wire::AbilityInstanceId
);
scalar_id_codec!(
    encode_action_occurrence_id,
    decode_action_occurrence_id,
    ActionOccurrenceId,
    wire::ActionOccurrenceId
);
scalar_id_codec!(encode_band_id, decode_band_id, BandId, wire::BandId);
scalar_id_codec!(encode_combat_id, decode_combat_id, CombatId, wire::CombatId);
scalar_id_codec!(
    encode_cost_component_id,
    decode_cost_component_id,
    CostComponentId,
    wire::CostComponentId
);
scalar_id_codec!(
    encode_continuation_id,
    decode_continuation_id,
    ContinuationId,
    wire::ContinuationId
);
scalar_id_codec!(
    encode_designation_kind_id,
    decode_designation_kind_id,
    DesignationKindId,
    wire::DesignationKindId
);
scalar_id_codec!(
    encode_designation_occurrence_id,
    decode_designation_occurrence_id,
    DesignationOccurrenceId,
    wire::DesignationOccurrenceId
);
scalar_id_codec!(
    encode_effect_dependency_id,
    decode_effect_dependency_id,
    EffectDependencyId,
    wire::EffectDependencyId
);
scalar_id_codec!(
    encode_effect_kind_id,
    decode_effect_kind_id,
    EffectKindId,
    wire::EffectKindId
);
scalar_id_codec!(
    encode_format_rule_id,
    decode_format_rule_id,
    FormatRuleId,
    wire::FormatRuleId
);
scalar_id_codec!(
    encode_knowledge_grant_id,
    decode_knowledge_grant_id,
    KnowledgeGrantId,
    wire::KnowledgeGrantId
);
scalar_id_codec!(
    encode_mana_restriction_id,
    decode_mana_restriction_id,
    ManaRestrictionId,
    wire::ManaRestrictionId
);
scalar_id_codec!(
    encode_mana_rider_id,
    decode_mana_rider_id,
    ManaRiderId,
    wire::ManaRiderId
);
scalar_id_codec!(encode_mode_id, decode_mode_id, ModeId, wire::ModeId);
scalar_id_codec!(
    encode_object_lineage_id,
    decode_object_lineage_id,
    ObjectLineageId,
    wire::ObjectLineageId
);
scalar_id_codec!(
    encode_owner_binding_kind_id,
    decode_owner_binding_kind_id,
    OwnerBindingKindId,
    wire::OwnerBindingKindId
);
scalar_id_codec!(
    encode_predicate_id,
    decode_predicate_id,
    PredicateId,
    wire::PredicateId
);
scalar_id_codec!(
    encode_record_schema_id,
    decode_record_schema_id,
    RecordSchemaId,
    wire::RecordSchemaId
);
scalar_id_codec!(
    encode_replacement_class_id,
    decode_replacement_class_id,
    ReplacementClassId,
    wire::ReplacementClassId
);
scalar_id_codec!(encode_seat_id, decode_seat_id, SeatId, wire::SeatId);
scalar_id_codec!(
    encode_selector_id,
    decode_selector_id,
    SelectorId,
    wire::SelectorId
);
scalar_id_codec!(
    encode_target_occurrence_id,
    decode_target_occurrence_id,
    TargetOccurrenceId,
    wire::TargetOccurrenceId
);
scalar_id_codec!(
    encode_target_spec_id,
    decode_target_spec_id,
    TargetSpecId,
    wire::TargetSpecId
);
scalar_id_codec!(
    encode_trigger_id,
    decode_trigger_id,
    TriggerId,
    wire::TriggerId
);
scalar_id_codec!(encode_turn_id, decode_turn_id, TurnId, wire::TurnId);
scalar_id_codec!(
    encode_variable_id,
    decode_variable_id,
    VariableId,
    wire::VariableId
);
scalar_id_codec!(
    encode_transaction_id,
    decode_transaction_id,
    TransactionId,
    wire::TransactionId
);

pub(crate) fn encode_counter_pick(value: vizier_magic::state::CounterPick) -> wire::CounterPick {
    wire::CounterPick {
        object: Some(encode_object_id(value.object)),
        kind: Some(wire::CounterKindId {
            value: value.kind.0,
        }),
    }
}

pub(crate) fn decode_counter_pick(
    value: wire::CounterPick,
) -> Result<vizier_magic::state::CounterPick, WireError> {
    Ok(vizier_magic::state::CounterPick {
        object: decode_object_id(required(value.object, "counter_pick.object")?)?,
        kind: vizier_magic::state::CounterKindId(required(value.kind, "counter_pick.kind")?.value),
    })
}

pub(crate) fn encode_object_id(value: ObjectId) -> core::ObjectId {
    core::ObjectId {
        slot: value.slot,
        generation: value.generation,
    }
}

pub(crate) fn decode_object_id(value: core::ObjectId) -> Result<ObjectId, WireError> {
    ObjectId::try_from_parts(value.slot, value.generation)
        .map_err(|_| WireError::new(super::WireErrorKind::InvalidId, "object.generation"))
}

pub(crate) fn encode_entity<K>(value: DomainEntityId<K>) -> wire::EntityId {
    wire::EntityId {
        slot: value.slot,
        generation: value.generation,
    }
}

pub(crate) fn decode_entity<K>(value: wire::EntityId) -> Result<DomainEntityId<K>, WireError> {
    DomainEntityId::try_from_parts(value.slot, value.generation)
        .map_err(|_| WireError::new(super::WireErrorKind::InvalidId, "entity.generation"))
}

pub(crate) const fn encode_player(value: PlayerId) -> core::PlayerId {
    core::PlayerId { value: value.0 }
}

pub(crate) const fn decode_player(value: core::PlayerId) -> PlayerId {
    PlayerId(value.value)
}

pub(crate) fn encode_hash(value: Hash256) -> core::Hash256 {
    core::Hash256 {
        value: value.0.to_vec(),
    }
}

pub(crate) fn decode_hash(value: core::Hash256, field: &'static str) -> Result<Hash256, WireError> {
    let bytes: [u8; 32] = value
        .value
        .try_into()
        .map_err(|_| WireError::new(super::WireErrorKind::InvalidHash, field))?;
    Ok(Hash256(bytes))
}

pub(crate) fn encode_reference(value: &ObjectReference) -> wire::ObjectReference {
    use wire::object_reference::Kind;
    wire::ObjectReference {
        kind: Some(match value {
            ObjectReference::Live(object) => Kind::Live(encode_object_id(*object)),
            ObjectReference::LastKnown(id) => Kind::LastKnown(encode_lki_id(*id)),
        }),
    }
}

pub(crate) fn decode_reference(value: wire::ObjectReference) -> Result<ObjectReference, WireError> {
    use wire::object_reference::Kind;
    match required(value.kind, "object_reference.kind")? {
        Kind::Live(object) => decode_object_id(object).map(ObjectReference::Live),
        Kind::LastKnown(id) => Ok(ObjectReference::LastKnown(DenseId::from_index(id.value))),
    }
}

pub(crate) fn encode_location(value: ObjectLocation) -> wire::ObjectLocation {
    let ObjectLocation { region, container } = value;
    wire::ObjectLocation {
        region: Some(encode_region_id(region)),
        container: container.map(encode_entity),
    }
}

pub(crate) fn decode_location(value: wire::ObjectLocation) -> Result<ObjectLocation, WireError> {
    Ok(ObjectLocation {
        region: decode_region_id(value.region, "object_location.region")?,
        container: value.container.map(decode_entity).transpose()?,
    })
}

pub(crate) fn encode_typed(value: &TypedValue) -> wire::TypedValue {
    use wire::typed_value::Kind;
    wire::TypedValue {
        kind: Some(match value {
            TypedValue::Bool(value) => Kind::Boolean(*value),
            TypedValue::Integer(value) => Kind::Integer(value.get()),
            TypedValue::Player(value) => Kind::Player(encode_player(*value)),
            TypedValue::Object(value) => Kind::Object(encode_reference(value)),
            TypedValue::Component(value) => Kind::Component(encode_component_id(*value)),
            TypedValue::AbilityDefinition(value) => {
                Kind::AbilityDefinition(encode_ability_definition_id(*value))
            }
            TypedValue::CardDefinition(value) => Kind::CardDefinition(encode_card_id(*value)),
            TypedValue::CardName(value) => Kind::CardName(encode_card_name_id(*value)),
            TypedValue::CreatureType(value) => Kind::CreatureType(encode_subtype_id(*value)),
            TypedValue::CardType(value) => Kind::CardType(encode_card_type_id(*value)),
            TypedValue::Color(value) => Kind::Color(encode_color(*value)),
            TypedValue::KeywordAbility(value) => {
                Kind::KeywordAbility(encode_keyword_ability_id(*value))
            }
            TypedValue::Rule(value) => Kind::Rule(encode_rule_tag(*value)),
            TypedValue::BasicLandType(value) => Kind::BasicLandType(encode_basic_land_type(*value)),
        }),
    }
}

pub(crate) fn decode_typed(value: wire::TypedValue) -> Result<TypedValue, WireError> {
    use wire::typed_value::Kind;
    match required(value.kind, "typed_value.kind")? {
        Kind::RecipientComponent(_) => Err(WireError::new(
            super::WireErrorKind::InvalidDomain,
            "typed_value.recipient_component",
        )),
        Kind::Boolean(value) => Ok(TypedValue::Bool(value)),
        Kind::Integer(value) => Ok(TypedValue::Integer(value.into())),
        Kind::Player(value) => Ok(TypedValue::Player(decode_player(value))),
        Kind::Object(value) => decode_reference(value).map(TypedValue::Object),
        Kind::Component(value) => Ok(TypedValue::Component(decode_component_id(
            Some(value),
            "typed_value.component",
        )?)),
        Kind::AbilityDefinition(value) => Ok(TypedValue::AbilityDefinition(
            decode_ability_definition_id(Some(value), "typed_value.ability_definition")?,
        )),
        Kind::CardDefinition(value) => Ok(TypedValue::CardDefinition(decode_card_id(
            Some(value),
            "typed_value.card_definition",
        )?)),
        Kind::CardName(value) => Ok(TypedValue::CardName(decode_card_name_id(
            Some(value),
            "typed_value.card_name",
        )?)),
        Kind::CreatureType(value) => decode_subtype_id(Some(value), "typed_value.creature_type")
            .map(TypedValue::CreatureType),
        Kind::CardType(value) => {
            decode_card_type_id(Some(value), "typed_value.card_type").map(TypedValue::CardType)
        }
        Kind::Color(value) => decode_color(value).map(TypedValue::Color),
        Kind::KeywordAbility(value) => Ok(TypedValue::KeywordAbility(decode_keyword_ability_id(
            Some(value),
            "typed_value.keyword_ability",
        )?)),
        Kind::Rule(value) => Ok(TypedValue::Rule(decode_rule_tag(
            Some(value),
            "typed_value.rule",
        )?)),
        Kind::BasicLandType(value) => decode_basic_land_type(value, "typed_value.basic_land_type")
            .map(TypedValue::BasicLandType),
    }
}

pub(crate) const fn encode_basic_land_type(value: BasicLandType) -> i32 {
    match value {
        BasicLandType::Plains => wire::BasicLandType::Plains as i32,
        BasicLandType::Island => wire::BasicLandType::Island as i32,
        BasicLandType::Swamp => wire::BasicLandType::Swamp as i32,
        BasicLandType::Mountain => wire::BasicLandType::Mountain as i32,
        BasicLandType::Forest => wire::BasicLandType::Forest as i32,
    }
}

pub(crate) fn decode_basic_land_type(
    value: i32,
    field: &'static str,
) -> Result<BasicLandType, WireError> {
    match wire::BasicLandType::try_from(value)
        .map_err(|_| WireError::new(super::WireErrorKind::UnknownEnum, field))?
    {
        wire::BasicLandType::Plains => Ok(BasicLandType::Plains),
        wire::BasicLandType::Island => Ok(BasicLandType::Island),
        wire::BasicLandType::Swamp => Ok(BasicLandType::Swamp),
        wire::BasicLandType::Mountain => Ok(BasicLandType::Mountain),
        wire::BasicLandType::Forest => Ok(BasicLandType::Forest),
        wire::BasicLandType::Unspecified => {
            Err(WireError::new(super::WireErrorKind::UnknownEnum, field))
        }
    }
}

pub(crate) const fn encode_color(value: Color) -> i32 {
    match value {
        Color::White => 1,
        Color::Blue => 2,
        Color::Black => 3,
        Color::Red => 4,
        Color::Green => 5,
    }
}

pub(crate) fn decode_color(value: i32) -> Result<Color, WireError> {
    match wire::Color::try_from(value)
        .map_err(|_| WireError::new(super::WireErrorKind::UnknownEnum, "color"))?
    {
        wire::Color::White => Ok(Color::White),
        wire::Color::Blue => Ok(Color::Blue),
        wire::Color::Black => Ok(Color::Black),
        wire::Color::Red => Ok(Color::Red),
        wire::Color::Green => Ok(Color::Green),
        wire::Color::Unspecified => Err(WireError::new(super::WireErrorKind::UnknownEnum, "color")),
    }
}

pub(crate) const fn encode_text_word_domain(value: vizier_content_magic::TextWordDomain) -> i32 {
    match value {
        vizier_content_magic::TextWordDomain::BasicLandType => {
            wire::TextWordDomain::BasicLandType as i32
        }
        vizier_content_magic::TextWordDomain::Color => wire::TextWordDomain::Color as i32,
        vizier_content_magic::TextWordDomain::ColorOrBasicLandType => {
            wire::TextWordDomain::ColorOrBasicLandType as i32
        }
    }
}

pub(crate) fn decode_text_word_domain(
    value: i32,
    field: &'static str,
) -> Result<vizier_content_magic::TextWordDomain, WireError> {
    match wire::TextWordDomain::try_from(value)
        .map_err(|_| WireError::new(super::WireErrorKind::UnknownEnum, field))?
    {
        wire::TextWordDomain::BasicLandType => {
            Ok(vizier_content_magic::TextWordDomain::BasicLandType)
        }
        wire::TextWordDomain::Color => Ok(vizier_content_magic::TextWordDomain::Color),
        wire::TextWordDomain::ColorOrBasicLandType => {
            Ok(vizier_content_magic::TextWordDomain::ColorOrBasicLandType)
        }
        wire::TextWordDomain::Unspecified => {
            Err(WireError::new(super::WireErrorKind::UnknownEnum, field))
        }
    }
}

pub(crate) fn encode_text_word_substitution(
    value: crate::state::TextWordSubstitution,
) -> wire::TextWordSubstitution {
    use wire::text_word_substitution::Kind;
    wire::TextWordSubstitution {
        kind: Some(match value {
            crate::state::TextWordSubstitution::BasicLandType { from, to } => {
                Kind::BasicLandType(wire::BasicLandTypeSubstitution {
                    from: encode_basic_land_type(from),
                    to: encode_basic_land_type(to),
                })
            }
            crate::state::TextWordSubstitution::Color { from, to } => {
                Kind::Color(wire::ColorSubstitution {
                    from: encode_color(from),
                    to: encode_color(to),
                })
            }
        }),
    }
}

pub(crate) fn decode_text_word_substitution(
    value: wire::TextWordSubstitution,
) -> Result<crate::state::TextWordSubstitution, WireError> {
    use wire::text_word_substitution::Kind;
    let substitution = match required(value.kind, "text_word_substitution.kind")? {
        Kind::BasicLandType(value) => crate::state::TextWordSubstitution::BasicLandType {
            from: decode_basic_land_type(value.from, "text_word_substitution.from")?,
            to: decode_basic_land_type(value.to, "text_word_substitution.to")?,
        },
        Kind::Color(value) => crate::state::TextWordSubstitution::Color {
            from: decode_color(value.from)?,
            to: decode_color(value.to)?,
        },
    };
    substitution
        .has_distinct_words()
        .then_some(substitution)
        .ok_or_else(|| WireError::new(super::WireErrorKind::OutOfRange, "text_word_substitution"))
}

pub(crate) fn encode_source(value: &RulesSource) -> wire::RulesSource {
    use wire::rules_source::Kind;
    wire::RulesSource {
        kind: Some(match value {
            RulesSource::Object(value) => Kind::Object(encode_reference(value)),
            RulesSource::Ability(value) => Kind::Ability(encode_ability_instance_id(*value)),
            RulesSource::Rule(value) => Kind::Rule(encode_rule_tag(*value)),
            RulesSource::Format(value) => Kind::Format(encode_format_rule_id(*value)),
        }),
    }
}

pub(crate) fn decode_source(value: wire::RulesSource) -> Result<RulesSource, WireError> {
    use wire::rules_source::Kind;
    match required(value.kind, "rules_source.kind")? {
        Kind::Object(value) => decode_reference(value).map(RulesSource::Object),
        Kind::Ability(value) => Ok(RulesSource::Ability(decode_ability_instance_id(
            Some(value),
            "rules_source.ability",
        )?)),
        Kind::Rule(value) => Ok(RulesSource::Rule(decode_rule_tag(
            Some(value),
            "rules_source.rule",
        )?)),
        Kind::Format(value) => Ok(RulesSource::Format(decode_format_rule_id(
            Some(value),
            "rules_source.format",
        )?)),
    }
}

fn encode_cause(value: CauseRef) -> wire::Cause {
    use wire::cause::Kind;
    wire::Cause {
        kind: Some(match value {
            CauseRef::Command(value) => Kind::Command(core::ClientCommandId { value: value.0 }),
            CauseRef::Event(value) => Kind::Event(core::EventSeq { value: value.0 }),
            CauseRef::Action(value) => Kind::Action(encode_action_occurrence_id(value)),
            CauseRef::Rule(value) => Kind::Rule(encode_rule_tag(value)),
        }),
    }
}

fn decode_cause(value: wire::Cause) -> Result<CauseRef, WireError> {
    use wire::cause::Kind;
    match required(value.kind, "cause.kind")? {
        Kind::Command(value) => Ok(CauseRef::Command(ClientCommandId(value.value))),
        Kind::Event(value) => Ok(CauseRef::Event(EventSeq(value.value))),
        Kind::Action(value) => Ok(CauseRef::Action(decode_action_occurrence_id(
            Some(value),
            "cause.action",
        )?)),
        Kind::Rule(value) => Ok(CauseRef::Rule(decode_rule_tag(Some(value), "cause.rule")?)),
    }
}

pub(crate) fn encode_provenance(value: &EventProvenance) -> wire::EventProvenance {
    let EventProvenance {
        source,
        cause,
        parent,
        transaction,
    } = value;
    wire::EventProvenance {
        source: Some(encode_source(source)),
        cause: Some(encode_cause(*cause)),
        parent: parent.map(|value| core::EventSeq { value: value.0 }),
        transaction: Some(encode_transaction_id(*transaction)),
    }
}

pub(crate) fn decode_provenance(
    value: wire::EventProvenance,
) -> Result<EventProvenance, WireError> {
    Ok(EventProvenance {
        source: decode_source(required(value.source, "event_provenance.source")?)?,
        cause: decode_cause(required(value.cause, "event_provenance.cause")?)?,
        parent: value.parent.map(|value| EventSeq(value.value)),
        transaction: decode_transaction_id(value.transaction, "event_provenance.transaction")?,
    })
}

pub(crate) fn encode_duration(value: &Duration) -> wire::Duration {
    use wire::duration::Kind;
    wire::Duration {
        kind: Some(match value {
            Duration::Permanent => Kind::Permanent(wire::Empty {}),
            Duration::UntilEndOfTurn(TurnIdRef { game, flow, turn }) => {
                Kind::UntilEndOfTurn(wire::TurnReference {
                    game: Some(encode_game_id(*game)),
                    flow: Some(encode_entity(*flow)),
                    turn: Some(encode_turn_id(*turn)),
                })
            }
            Duration::UntilEndOfCombat(TurnIdRef { game, flow, turn }) => {
                Kind::UntilEndOfCombat(wire::TurnReference {
                    game: Some(encode_game_id(*game)),
                    flow: Some(encode_entity(*flow)),
                    turn: Some(encode_turn_id(*turn)),
                })
            }
            Duration::UntilNextTurn {
                game,
                flow,
                player,
                created_during,
            } => Kind::UntilNextTurn(wire::NextTurnReference {
                game: Some(encode_game_id(*game)),
                flow: Some(encode_entity(*flow)),
                player: Some(encode_player(*player)),
                created_during: Some(encode_turn_id(*created_during)),
            }),
            Duration::UntilNextStep {
                game,
                flow,
                player,
                step,
                created_during,
            } => Kind::UntilNextStep(wire::NextStepReference {
                game: Some(encode_game_id(*game)),
                flow: Some(encode_entity(*flow)),
                player: Some(encode_player(*player)),
                step: encode_step(*step),
                created_during: Some(encode_turn_id(*created_during)),
            }),
            Duration::MiracleReveal { source, ability } => {
                Kind::MiracleReveal(wire::MiracleRevealReference {
                    source: Some(encode_reference(source)),
                    ability: ability.index(),
                })
            }
            Duration::ForecastReveal { source, scope } => {
                Kind::ForecastReveal(wire::ForecastRevealReference {
                    source: Some(encode_reference(source)),
                    scope: Some(wire::TurnReference {
                        game: Some(encode_game_id(scope.game)),
                        flow: Some(encode_entity(scope.flow)),
                        turn: Some(encode_turn_id(scope.turn)),
                    }),
                })
            }
            Duration::UntilControllerUntap(target) => {
                Kind::UntilControllerUntap(encode_reference(target))
            }
            Duration::WhileSource(value) => Kind::WhileSource(encode_reference(value)),
            Duration::WhileSourceControlled(value) => {
                Kind::WhileSourceControlled(encode_reference(value))
            }
            Duration::DuringNextTurn {
                game,
                flow,
                player,
                created_during,
            } => Kind::DuringNextTurn(wire::NextTurnReference {
                game: Some(encode_game_id(*game)),
                flow: Some(encode_entity(*flow)),
                player: Some(encode_player(*player)),
                created_during: Some(encode_turn_id(*created_during)),
            }),
            Duration::WhileSourceRemainsTapped {
                source,
                tap_state_epoch,
            } => Kind::WhileSourceRemainsTapped(wire::TappedIntervalReference {
                source: Some(encode_reference(source)),
                tap_state_epoch: tap_state_epoch.0,
            }),
            Duration::UntilEvent(value) => Kind::UntilEvent(core::EventSeq { value: value.0 }),
            Duration::Uses(value) => Kind::Uses(value.get()),
            Duration::UntilOccurrence { scope, event } => {
                Kind::UntilOccurrence(wire::OccurrenceReference {
                    scope: Some(wire::TurnReference {
                        game: Some(encode_game_id(scope.game)),
                        flow: Some(encode_entity(scope.flow)),
                        turn: Some(encode_turn_id(scope.turn)),
                    }),
                    event: u32::from(event.tag()),
                })
            }
        }),
    }
}

pub(crate) fn decode_duration(value: wire::Duration) -> Result<Duration, WireError> {
    use wire::duration::Kind;
    match required(value.kind, "duration.kind")? {
        Kind::Permanent(_) => Ok(Duration::Permanent),
        Kind::UntilEndOfTurn(value) => Ok(Duration::UntilEndOfTurn(TurnIdRef {
            game: decode_game_id(value.game, "turn_reference.game")?,
            flow: decode_entity(required(value.flow, "turn_reference.flow")?)?,
            turn: decode_turn_id(value.turn, "turn_reference.turn")?,
        })),
        Kind::UntilEndOfCombat(value) => Ok(Duration::UntilEndOfCombat(TurnIdRef {
            game: decode_game_id(value.game, "combat_reference.game")?,
            flow: decode_entity(required(value.flow, "combat_reference.flow")?)?,
            turn: decode_turn_id(value.turn, "combat_reference.turn")?,
        })),
        Kind::UntilNextTurn(value) => Ok(Duration::UntilNextTurn {
            game: decode_game_id(value.game, "next_turn_reference.game")?,
            flow: decode_entity(required(value.flow, "next_turn_reference.flow")?)?,
            player: decode_player(required(value.player, "next_turn_reference.player")?),
            created_during: decode_turn_id(
                value.created_during,
                "next_turn_reference.created_during",
            )?,
        }),
        Kind::UntilNextStep(value) => Ok(Duration::UntilNextStep {
            game: decode_game_id(value.game, "next_step_reference.game")?,
            flow: decode_entity(required(value.flow, "next_step_reference.flow")?)?,
            player: decode_player(required(value.player, "next_step_reference.player")?),
            step: decode_step(value.step)?,
            created_during: decode_turn_id(
                value.created_during,
                "next_step_reference.created_during",
            )?,
        }),
        Kind::ForecastReveal(value) => {
            let scope = required(value.scope, "forecast_reveal.scope")?;
            Ok(Duration::ForecastReveal {
                source: decode_reference(required(value.source, "forecast_reveal.source")?)?,
                scope: TurnIdRef {
                    game: decode_game_id(scope.game, "forecast_reveal.game")?,
                    flow: decode_entity(required(scope.flow, "forecast_reveal.flow")?)?,
                    turn: decode_turn_id(scope.turn, "forecast_reveal.turn")?,
                },
            })
        }
        Kind::MiracleReveal(value) => Ok(Duration::MiracleReveal {
            source: decode_reference(required(value.source, "miracle.duration.source")?)?,
            ability: vizier_content_magic::AbilityDefId::from_index(value.ability),
        }),
        Kind::UntilControllerUntap(target) => {
            decode_reference(target).map(Duration::UntilControllerUntap)
        }
        Kind::WhileSource(value) => decode_reference(value).map(Duration::WhileSource),
        Kind::WhileSourceControlled(value) => {
            decode_reference(value).map(Duration::WhileSourceControlled)
        }
        Kind::DuringNextTurn(value) => Ok(Duration::DuringNextTurn {
            game: decode_game_id(value.game, "during_next_turn.game")?,
            flow: decode_entity(required(value.flow, "during_next_turn.flow")?)?,
            player: decode_player(required(value.player, "during_next_turn.player")?),
            created_during: decode_turn_id(
                value.created_during,
                "during_next_turn.created_during",
            )?,
        }),
        Kind::WhileSourceRemainsTapped(value) => Ok(Duration::WhileSourceRemainsTapped {
            source: decode_reference(required(value.source, "tapped_interval_reference.source")?)?,
            tap_state_epoch: Timestamp(value.tap_state_epoch),
        }),
        Kind::UntilEvent(value) => Ok(Duration::UntilEvent(EventSeq(value.value))),
        Kind::Uses(value) => Ok(Duration::Uses(value.into())),
        Kind::UntilOccurrence(value) => {
            let scope = required(value.scope, "until_occurrence.scope")?;
            let event = u8::try_from(value.event)
                .ok()
                .and_then(vizier_rules::DurationEvent::from_tag)
                .ok_or_else(super::evaluation::invalid)?;
            Ok(Duration::UntilOccurrence {
                scope: TurnIdRef {
                    game: decode_game_id(scope.game, "until_occurrence.game")?,
                    flow: decode_entity(required(scope.flow, "until_occurrence.flow")?)?,
                    turn: decode_turn_id(scope.turn, "until_occurrence.turn")?,
                },
                event,
            })
        }
    }
}

pub(crate) fn encode_designation(value: &DesignationState) -> wire::Designation {
    let DesignationState {
        id,
        kind,
        slot,
        value,
        source,
        created_at,
        duration,
    } = value;
    wire::Designation {
        id: Some(encode_designation_occurrence_id(*id)),
        kind: Some(encode_designation_kind_id(*kind)),
        value: Some(encode_typed(value)),
        source: Some(encode_source(source)),
        created_at: created_at.0,
        duration: Some(encode_duration(duration)),
        slot: u32::from(*slot),
    }
}

pub(crate) fn decode_designation(value: wire::Designation) -> Result<DesignationState, WireError> {
    Ok(DesignationState {
        id: decode_designation_occurrence_id(value.id, "designation.id")?,
        kind: decode_designation_kind_id(value.kind, "designation.kind")?,
        slot: u16::try_from(value.slot)
            .map_err(|_| WireError::new(WireErrorKind::OutOfRange, "designation.slot"))?,
        value: decode_typed(required(value.value, "designation.value")?)?,
        source: decode_source(required(value.source, "designation.source")?)?,
        created_at: Timestamp(value.created_at),
        duration: decode_duration(required(value.duration, "designation.duration")?)?,
    })
}

pub(crate) fn encode_counters(
    values: &BTreeMap<crate::state::CounterKindId, crate::state::GameInt>,
) -> Vec<wire::CounterEntry> {
    values
        .iter()
        .map(|(kind, value)| wire::CounterEntry {
            kind: Some(encode_counter_kind_id(*kind)),
            value: value.get(),
        })
        .collect()
}

pub(crate) fn decode_counters(
    values: Vec<wire::CounterEntry>,
) -> Result<BTreeMap<crate::state::CounterKindId, crate::state::GameInt>, WireError> {
    bounded(values.len(), "counters")?;
    let mut result = BTreeMap::new();
    for value in values {
        if result
            .insert(
                decode_counter_kind_id(value.kind, "counters.kind")?,
                value.value.into(),
            )
            .is_some()
        {
            return Err(WireError::new(
                super::WireErrorKind::DuplicateKey,
                "counters.kind",
            ));
        }
    }
    Ok(result)
}

pub(crate) fn encode_face(value: &FaceState) -> wire::FaceState {
    let FaceState {
        face,
        face_down,
        orientation,
        cast_method,
        mask_payment,
    } = value;
    wire::FaceState {
        face: Some(encode_face_id(*face)),
        face_down_rule: face_down.map(encode_rule_tag),
        orientation: match orientation {
            FaceOrientation::Normal => 1,
            FaceOrientation::Transformed => 2,
            FaceOrientation::Flipped => 3,
        },
        cast_method_rule: cast_method.map(encode_rule_tag),
        mask_payment: mask_payment
            .as_deref()
            .map(|units| encode_mask_payment(units)),
    }
}

pub(crate) fn decode_face(value: wire::FaceState) -> Result<FaceState, WireError> {
    let orientation = match wire::FaceOrientation::try_from(value.orientation)
        .map_err(|_| WireError::new(super::WireErrorKind::UnknownEnum, "face.orientation"))?
    {
        wire::FaceOrientation::Normal => FaceOrientation::Normal,
        wire::FaceOrientation::Transformed => FaceOrientation::Transformed,
        wire::FaceOrientation::Flipped => FaceOrientation::Flipped,
        wire::FaceOrientation::Unspecified => {
            return Err(WireError::new(
                super::WireErrorKind::UnknownEnum,
                "face.orientation",
            ));
        }
    };
    Ok(FaceState {
        face: decode_face_id(value.face, "face.face")?,
        face_down: value
            .face_down_rule
            .map(|value| decode_rule_tag(Some(value), "face.face_down_rule"))
            .transpose()?,
        orientation,
        cast_method: value
            .cast_method_rule
            .map(|value| decode_rule_tag(Some(value), "face.cast_method_rule"))
            .transpose()?,
        mask_payment: value
            .mask_payment
            .map(decode_mask_payment)
            .transpose()?
            .map(Box::new),
    })
}

pub(crate) fn encode_mask_payment(value: &[FaceDownCastMana]) -> wire::FaceDownMaskPayment {
    wire::FaceDownMaskPayment {
        units: value
            .iter()
            .map(|unit| wire::FaceDownMaskMana {
                kind: super::encode_mana_kind(unit.kind),
                amount: unit.amount.get(),
                snow: unit.snow,
                restrictions: unit.restrictions.iter().map(|id| id.0).collect(),
            })
            .collect(),
    }
}

pub(crate) fn decode_mask_payment(
    value: wire::FaceDownMaskPayment,
) -> Result<Vec<FaceDownCastMana>, WireError> {
    bounded(value.units.len(), "face.mask_payment")?;
    value
        .units
        .into_iter()
        .map(|unit| {
            bounded(unit.restrictions.len(), "face.mask_payment.restrictions")?;
            let restrictions = unit
                .restrictions
                .into_iter()
                .map(ManaRestrictionId)
                .collect::<Vec<_>>();
            if unit.amount <= 0
                || restrictions
                    .iter()
                    .any(|restriction| restriction.definition().is_none())
            {
                return Err(WireError::new(
                    WireErrorKind::InvalidDomain,
                    "face.mask_payment",
                ));
            }
            Ok(FaceDownCastMana {
                kind: super::decode_mana_kind(unit.kind)?,
                amount: CheckedI64::new(unit.amount),
                snow: unit.snow,
                restrictions,
            })
        })
        .collect()
}

pub(crate) fn encode_type_line(value: &TypeLine) -> wire::TypeLine {
    let TypeLine {
        supertypes,
        card_types,
        subtypes,
    } = value;
    wire::TypeLine {
        supertypes: supertypes
            .iter()
            .copied()
            .map(encode_supertype_id)
            .collect(),
        card_types: card_types
            .iter()
            .copied()
            .map(encode_card_type_id)
            .collect(),
        subtypes: subtypes.iter().copied().map(encode_subtype_id).collect(),
    }
}

pub(crate) fn decode_type_line(value: wire::TypeLine) -> Result<TypeLine, WireError> {
    Ok(TypeLine {
        supertypes: value
            .supertypes
            .into_iter()
            .map(|value| decode_supertype_id(Some(value), "type_line.supertypes"))
            .collect::<Result<_, _>>()?,
        card_types: value
            .card_types
            .into_iter()
            .map(|value| decode_card_type_id(Some(value), "type_line.card_types"))
            .collect::<Result<_, _>>()?,
        subtypes: value
            .subtypes
            .into_iter()
            .map(|value| decode_subtype_id(Some(value), "type_line.subtypes"))
            .collect::<Result<_, _>>()?,
    })
}

pub(crate) fn decode_color_set(bits: u32) -> Result<ColorSet, WireError> {
    let bits = u8::try_from(bits)
        .map_err(|_| WireError::new(super::WireErrorKind::InvalidBits, "color_bits"))?;
    ColorSet::from_bits(bits)
        .map_err(|_| WireError::new(super::WireErrorKind::InvalidBits, "color_bits"))
}

pub(crate) fn encode_target(value: &TargetRef) -> wire::Target {
    use wire::target::Kind;
    wire::Target {
        kind: Some(match value {
            TargetRef::Object(value) => Kind::Object(encode_object_id(*value)),
            TargetRef::Player(value) => Kind::Player(encode_player(*value)),
            TargetRef::Team(value) => Kind::Team(encode_team_id(*value)),
        }),
    }
}

pub(crate) fn decode_target(value: wire::Target) -> Result<TargetRef, WireError> {
    use wire::target::Kind;
    match required(value.kind, "target.kind")? {
        Kind::Object(value) => decode_object_id(value).map(TargetRef::Object),
        Kind::Player(value) => Ok(TargetRef::Player(decode_player(value))),
        Kind::Team(value) => Ok(TargetRef::Team(decode_team_id(Some(value), "target.team")?)),
    }
}

pub(crate) fn encode_component_owner(value: ComponentOwner) -> wire::ComponentOwner {
    use wire::component_owner::Kind;
    wire::ComponentOwner {
        kind: Some(match value {
            ComponentOwner::Player(value) => Kind::Player(encode_player(value)),
            ComponentOwner::Binding(value) => Kind::Binding(encode_owner_binding_id(value)),
        }),
    }
}

pub(crate) fn decode_component_owner(
    value: wire::ComponentOwner,
) -> Result<ComponentOwner, WireError> {
    use wire::component_owner::Kind;
    match required(value.kind, "component_owner.kind")? {
        Kind::Player(value) => Ok(ComponentOwner::Player(decode_player(value))),
        Kind::Binding(value) => Ok(ComponentOwner::Binding(OwnerBindingId::from_index(
            value.value,
        ))),
    }
}

#[cfg(test)]
pub(crate) fn game_id(value: u32) -> GameInstanceId {
    GameInstanceId::from_index(value)
}

#[cfg(test)]
mod token_choice_tests {
    use super::{
        ReplacementChoiceKind, decode_replacement_choice_kind, encode_replacement_choice_kind,
    };

    #[test]
    fn optional_and_required_token_choice_tags_are_distinct() {
        for (kind, tag) in [
            (ReplacementChoiceKind::CopyAttachedTokens, 25),
            (ReplacementChoiceKind::MayCopyCreatureTokens, 26),
            (ReplacementChoiceKind::TokenCopyCreature, 27),
        ] {
            assert_eq!(encode_replacement_choice_kind(kind), tag);
            assert_eq!(decode_replacement_choice_kind(tag, "choice").unwrap(), kind);
        }
        for tag in [0, -1, i32::MAX] {
            assert!(decode_replacement_choice_kind(tag, "choice").is_err());
        }
    }
}
