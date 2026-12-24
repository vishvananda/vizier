//! Offered-action wire codecs, including engine-owned editable damage defaults.
use super::client_projection::decode_wire_enum;
use super::{
    WireError, decode_mana_pick, decode_player, encode_pick_combination, encode_pick_kind,
    encode_player, required,
};
use crate::{ActionOffer, VisibleActionKind};
use vizier_core::StateRevision;
use vizier_protocol::vizier::{core::v1 as core, mtg::v2 as wire};

pub(super) fn encode_action(value: &ActionOffer) -> wire::ActionOffer {
    wire::ActionOffer {
        damage_defaults: value
            .damage_defaults
            .iter()
            .map(|default| wire::DamageDefault {
                recipient: Some(super::projection::encode_visible_target(default.recipient)),
                amount: default.amount,
            })
            .collect(),
        offer_id: Some(wire::ActionOfferId { value: value.id }),
        preview: value
            .preview
            .as_ref()
            .map(super::action_preview::encode_preview),
        kind: encode_action_kind(value.kind) as i32,
        source: value
            .source
            .map(|handle| core::ViewHandle { value: handle }),
        ability_ordinal: value.ability_ordinal,
        ability_definition: value
            .ability_definition
            .map(vizier_content_magic::AbilityDefId::index),
        mana_kind: encode_pick_kind(value.mana_kind),
        mana_combination: encode_pick_combination(value.mana_kind),
        triggered_mana_options: value
            .triggered_mana_options
            .iter()
            .map(super::projection::mana_bonus::encode_option)
            .collect(),
        effect_handle: value.effect_handle.map(|handle| handle.0),
        label: value.label.clone(),
        object_candidates: value
            .object_candidates
            .iter()
            .map(|handle| core::ViewHandle { value: *handle })
            .collect(),
        player_candidates: value
            .player_candidates
            .iter()
            .copied()
            .map(encode_player)
            .collect(),
        banding_candidates: value
            .banding_candidates
            .iter()
            .map(|handle| core::ViewHandle { value: *handle })
            .collect(),
        auto_payment_sources: value
            .auto_payment_sources
            .iter()
            .map(|handle| core::ViewHandle { value: *handle })
            .collect(),
        priority_grant_id: Some(wire::PriorityGrantId {
            value: value.priority_grant_id,
        }),
        expiry_revision: Some(core::StateRevision {
            value: value.expiry_revision.0,
        }),
    }
}

pub(super) fn decode_action(value: wire::ActionOffer) -> Result<ActionOffer, WireError> {
    Ok(ActionOffer {
        damage_defaults: value
            .damage_defaults
            .into_iter()
            .map(|default| {
                Ok(crate::VisibleDamageDefault {
                    recipient: super::projection::decode_visible_target(required(
                        default.recipient,
                        "damage_default.recipient",
                    )?)?,
                    amount: default.amount,
                })
            })
            .collect::<Result<_, WireError>>()?,
        id: required(value.offer_id, "client.action.offer_id")?.value,
        preview: value
            .preview
            .map(super::action_preview::decode_preview)
            .transpose()?,
        kind: decode_action_kind(value.kind)?,
        source: value.source.map(|handle| handle.value),
        ability_ordinal: value.ability_ordinal,
        ability_definition: value
            .ability_definition
            .map(vizier_content_magic::AbilityDefId::from_index),
        mana_kind: decode_mana_pick(value.mana_kind, value.mana_combination)?,
        triggered_mana_options: super::projection::mana_bonus::decode_options(
            value.triggered_mana_options,
        )?,
        effect: None,
        effect_handle: value.effect_handle.map(vizier_magic::SemanticEffectHandle),
        label: value.label,
        object_candidates: value
            .object_candidates
            .into_iter()
            .map(|handle| handle.value)
            .collect(),
        player_candidates: value
            .player_candidates
            .into_iter()
            .map(decode_player)
            .collect(),
        banding_candidates: value
            .banding_candidates
            .into_iter()
            .map(|handle| handle.value)
            .collect(),
        auto_payment_sources: value
            .auto_payment_sources
            .into_iter()
            .map(|handle| handle.value)
            .collect(),
        priority_grant_id: required(value.priority_grant_id, "client.action.priority_grant_id")?
            .value,
        expiry_revision: StateRevision(
            required(value.expiry_revision, "action.expiry_revision")?.value,
        ),
    })
}

fn encode_action_kind(value: VisibleActionKind) -> wire::VisibleActionKind {
    match value {
        VisibleActionKind::PlayFirst => wire::VisibleActionKind::PlayFirst,
        VisibleActionKind::DrawFirst => wire::VisibleActionKind::DrawFirst,
        VisibleActionKind::KeepOpeningHand => wire::VisibleActionKind::KeepOpeningHand,
        VisibleActionKind::Mulligan => wire::VisibleActionKind::Mulligan,
        VisibleActionKind::PlayLand => wire::VisibleActionKind::PlayLand,
        VisibleActionKind::PlayBackFace => wire::VisibleActionKind::PlayBackFace,
        VisibleActionKind::ActivateManaAbility => wire::VisibleActionKind::ActivateManaAbility,
        VisibleActionKind::ActivateAbility => wire::VisibleActionKind::ActivateAbility,
        VisibleActionKind::TakeSpecialAction => wire::VisibleActionKind::TakeSpecialAction,
        VisibleActionKind::CastSpell => wire::VisibleActionKind::CastSpell,
        VisibleActionKind::PassPriority => wire::VisibleActionKind::PassPriority,
        VisibleActionKind::DeclareAttackers => wire::VisibleActionKind::DeclareAttackers,
        VisibleActionKind::DeclareBlockers => wire::VisibleActionKind::DeclareBlockers,
        VisibleActionKind::AssignCombatDamage => wire::VisibleActionKind::AssignCombatDamage,
        VisibleActionKind::Concede => wire::VisibleActionKind::Concede,
    }
}

fn decode_action_kind(value: i32) -> Result<VisibleActionKind, WireError> {
    match decode_wire_enum::<wire::VisibleActionKind>(value, "action.kind")? {
        wire::VisibleActionKind::PlayFirst => Ok(VisibleActionKind::PlayFirst),
        wire::VisibleActionKind::DrawFirst => Ok(VisibleActionKind::DrawFirst),
        wire::VisibleActionKind::KeepOpeningHand => Ok(VisibleActionKind::KeepOpeningHand),
        wire::VisibleActionKind::Mulligan => Ok(VisibleActionKind::Mulligan),
        wire::VisibleActionKind::PlayLand => Ok(VisibleActionKind::PlayLand),
        wire::VisibleActionKind::PlayBackFace => Ok(VisibleActionKind::PlayBackFace),
        wire::VisibleActionKind::ActivateManaAbility => Ok(VisibleActionKind::ActivateManaAbility),
        wire::VisibleActionKind::ActivateAbility => Ok(VisibleActionKind::ActivateAbility),
        wire::VisibleActionKind::TakeSpecialAction => Ok(VisibleActionKind::TakeSpecialAction),
        wire::VisibleActionKind::CastSpell => Ok(VisibleActionKind::CastSpell),
        wire::VisibleActionKind::PassPriority => Ok(VisibleActionKind::PassPriority),
        wire::VisibleActionKind::DeclareAttackers => Ok(VisibleActionKind::DeclareAttackers),
        wire::VisibleActionKind::DeclareBlockers => Ok(VisibleActionKind::DeclareBlockers),
        wire::VisibleActionKind::AssignCombatDamage => Ok(VisibleActionKind::AssignCombatDamage),
        wire::VisibleActionKind::Concede => Ok(VisibleActionKind::Concede),
        wire::VisibleActionKind::Unspecified => unreachable!("validated enum"),
    }
}
