#![forbid(clippy::wildcard_enum_match_arm)]
//! Typed chooser entry values in a recipient graph continuation.

use vizier_magic::state::TypedValue;
use vizier_magic::{AnalysisHandle, SemanticEntryValue, SemanticPendingEntryValues};

use super::super::{decode_typed, encode_typed};
use super::{WireError, WireErrorKind, Wired, nonzero, proto};

pub(super) fn encode(values: &SemanticPendingEntryValues) -> proto::PendingEntryValues {
    proto::PendingEntryValues {
        effect_entry: values.effect_entry,
        entry_integers: values
            .entry_integers
            .iter()
            .map(|value| value.get())
            .collect(),
        land_play: values.land_play,
        land_face: values.land_face.map(super::super::encode_face_id),
        land_copy: values.land_copy.map(|handle| handle.0),
        spell: values.spell.0,
        command_player: values.command_player.0,
        decision_player: values.decision_player.0,
        chosen: encode_choices(&values.chosen),
        prior_choices: encode_choices(&values.prior_choices),
    }
}

pub(super) fn decode(values: proto::PendingEntryValues) -> Wired<SemanticPendingEntryValues> {
    Ok(SemanticPendingEntryValues {
        effect_entry: values.effect_entry,
        entry_integers: values
            .entry_integers
            .into_iter()
            .map(vizier_core::CheckedI64::new)
            .collect(),
        land_play: values.land_play,
        land_face: values
            .land_face
            .map(|face| {
                super::super::decode_face_id(Some(face), "graph.pending_entry_values.land_face")
            })
            .transpose()?,
        land_copy: values
            .land_copy
            .map(|handle| nonzero(handle, "graph.pending_entry_values.land_copy"))
            .transpose()?
            .map(AnalysisHandle),
        spell: AnalysisHandle(nonzero(values.spell, "graph.pending_entry_values.spell")?),
        command_player: vizier_core::PlayerId(values.command_player),
        decision_player: vizier_core::PlayerId(values.decision_player),
        chosen: decode_choices(values.chosen)?,
        prior_choices: decode_choices_with_field(
            values.prior_choices,
            "graph.pending_entry_values.prior_choices",
        )?,
    })
}

pub(super) fn encode_choices(
    values: &[Option<SemanticEntryValue>],
) -> Vec<proto::EntryValueChoice> {
    values
        .iter()
        .map(|value| proto::EntryValueChoice {
            selected: value.map(|value| {
                encode_typed(&match value {
                    SemanticEntryValue::Player(player) => TypedValue::Player(player),
                    SemanticEntryValue::Color(color) => TypedValue::Color(color),
                    SemanticEntryValue::CreatureType(value) => TypedValue::CreatureType(value),
                    SemanticEntryValue::CardType(value) => TypedValue::CardType(value),
                    SemanticEntryValue::CardName(value) => TypedValue::CardName(value),
                    SemanticEntryValue::BasicLandType(land_type) => {
                        TypedValue::BasicLandType(land_type)
                    }
                    SemanticEntryValue::Payment(ordinal) => {
                        TypedValue::Integer(vizier_core::CheckedI64::new(i64::from(ordinal)))
                    }
                })
            }),
        })
        .collect()
}

pub(super) fn decode_choices(
    chosen: Vec<proto::EntryValueChoice>,
) -> Wired<Vec<Option<SemanticEntryValue>>> {
    decode_choices_with_field(chosen, "graph.pending_entry_values.chosen")
}

fn decode_choices_with_field(
    chosen: Vec<proto::EntryValueChoice>,
    field: &'static str,
) -> Wired<Vec<Option<SemanticEntryValue>>> {
    chosen
        .into_iter()
        .map(|value| {
            value
                .selected
                .map(|selected| match decode_typed(selected)? {
                    TypedValue::Player(player) => Ok(SemanticEntryValue::Player(player)),
                    TypedValue::Color(color) => Ok(SemanticEntryValue::Color(color)),
                    TypedValue::CreatureType(value) => Ok(SemanticEntryValue::CreatureType(value)),
                    TypedValue::CardType(value) => Ok(SemanticEntryValue::CardType(value)),
                    TypedValue::CardName(value) => Ok(SemanticEntryValue::CardName(value)),
                    TypedValue::BasicLandType(land_type) => {
                        Ok(SemanticEntryValue::BasicLandType(land_type))
                    }
                    TypedValue::Integer(ordinal) => u32::try_from(ordinal.get())
                        .map(SemanticEntryValue::Payment)
                        .map_err(|_| WireError::new(WireErrorKind::InvalidDomain, field)),
                    TypedValue::Bool(_)
                    | TypedValue::Object(_)
                    | TypedValue::Component(_)
                    | TypedValue::AbilityDefinition(_)
                    | TypedValue::CardDefinition(_)
                    | TypedValue::KeywordAbility(_)
                    | TypedValue::Rule(_) => {
                        Err(WireError::new(WireErrorKind::InvalidDomain, field))
                    }
                })
                .transpose()
        })
        .collect::<Wired<_>>()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_type_entry_values_keep_their_typed_wire_domain() {
        let value = SemanticEntryValue::CardType(vizier_content_magic::CardTypeId::from_index(2));
        let encoded = encode_choices(&[Some(value)]);
        assert_eq!(decode_choices(encoded).unwrap(), vec![Some(value)]);
    }
}
