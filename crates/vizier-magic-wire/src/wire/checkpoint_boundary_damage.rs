use super::{
    MatchId, WireError, WireErrorKind, decode_damage_interception, decode_mana_activation,
    decode_object_id, decode_player, encode_damage_interception, encode_mana_activation,
    encode_object_id, encode_player, private, required, wire,
};
use crate::wire::object::decode_choices_for_execution as decode_choices;
use vizier_magic::{BoundaryDamageProgress, BoundaryDamageResume, BoundaryDamageSelection};

pub(super) fn encode(value: &BoundaryDamageProgress) -> private::InFlightBoundaryDamage {
    use private::in_flight_boundary_damage::Resume;
    private::InFlightBoundaryDamage {
        resume: Some(match &value.resume {
            BoundaryDamageResume::Command => Resume::Command(true),
            BoundaryDamageResume::Payment(choices) => {
                Resume::Payment(private::InFlightPaymentStage {
                    choices: Some(crate::wire::object::encode_choices_for_execution(choices)),
                })
            }
            BoundaryDamageResume::ForcedMana(lands) => {
                Resume::ForcedMana(private::InFlightManaAbilityStage {
                    lands: lands.iter().copied().map(encode_object_id).collect(),
                })
            }
        }),
        player: Some(encode_player(value.player)),
        activations: value
            .activations
            .iter()
            .copied()
            .map(encode_mana_activation)
            .collect(),
        selections: value
            .selections
            .iter()
            .map(|selection| private::InFlightBoundaryDamageSelection {
                proposal: Some(crate::wire::event::encode_damage_event(&selection.proposal)),
                choices: selection
                    .choices
                    .iter()
                    .copied()
                    .map(encode_damage_interception)
                    .collect(),
            })
            .collect(),
        prefix: value
            .prefix
            .iter()
            .map(crate::wire::event::encode_event_kind)
            .collect(),
    }
}

pub(super) fn decode(
    value: private::InFlightBoundaryDamage,
    match_id: MatchId,
) -> Result<BoundaryDamageProgress, WireError> {
    use private::in_flight_boundary_damage::Resume;
    crate::wire::bounded(value.activations.len(), "mana_damage.activations")?;
    crate::wire::bounded(value.selections.len(), "mana_damage.selections")?;
    crate::wire::bounded(value.prefix.len(), "mana_damage.prefix")?;
    let resume = match required(value.resume, "mana_damage.resume")? {
        Resume::Command(true) => BoundaryDamageResume::Command,
        Resume::Command(false) => {
            return Err(WireError::new(
                WireErrorKind::InvalidEnum,
                "mana_damage.command",
            ));
        }
        Resume::Payment(value) => BoundaryDamageResume::Payment(Box::new(decode_choices(
            required(value.choices, "mana_damage.payment")?,
        )?)),
        Resume::ForcedMana(value) => {
            crate::wire::bounded(value.lands.len(), "mana_damage.lands")?;
            BoundaryDamageResume::ForcedMana(
                value
                    .lands
                    .into_iter()
                    .map(decode_object_id)
                    .collect::<Result<_, _>>()?,
            )
        }
    };
    Ok(BoundaryDamageProgress {
        resume,
        player: decode_player(required(value.player, "mana_damage.player")?),
        activations: value
            .activations
            .into_iter()
            .map(|activation| decode_mana_activation(&activation))
            .collect::<Result<_, _>>()?,
        selections: value
            .selections
            .into_iter()
            .map(|value| {
                crate::wire::bounded(value.choices.len(), "mana_damage.choices")?;
                Ok(BoundaryDamageSelection {
                    proposal: crate::wire::event::decode_damage_event(required(
                        value.proposal,
                        "mana_damage.proposal",
                    )?)?,
                    choices: value
                        .choices
                        .into_iter()
                        .map(decode_damage_interception)
                        .collect::<Result<_, _>>()?,
                })
            })
            .collect::<Result<_, WireError>>()?,
        prefix: value
            .prefix
            .into_iter()
            .map(|value: wire::MagicEventKind| {
                crate::wire::event::decode_event_kind(value, match_id)
            })
            .collect::<Result<_, _>>()?,
    })
}
