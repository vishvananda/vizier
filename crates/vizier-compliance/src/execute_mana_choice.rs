use vizier_magic::state::{ManaCombination, ManaKind, ManaPick};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use crate::ComplianceError;

pub(super) fn first_mana_kind(
    choices: Option<&proto::ChoiceSet>,
) -> Result<Option<vizier_magic::state::ManaKind>, ComplianceError> {
    let Some(choice) = choices.and_then(|choices| choices.choices.first()) else {
        return Ok(None);
    };
    let Some(proto::value::Kind::ManaKind(value)) =
        choice.value.as_ref().and_then(|value| value.kind.as_ref())
    else {
        return Err(ComplianceError::invalid(
            "activation choice must be a mana kind",
        ));
    };
    let value = proto::ManaKind::try_from(*value)
        .map_err(|_| ComplianceError::invalid("activation has an unknown mana kind"))?;
    let value = match value {
        proto::ManaKind::White => vizier_magic::state::ManaKind::White,
        proto::ManaKind::Blue => vizier_magic::state::ManaKind::Blue,
        proto::ManaKind::Black => vizier_magic::state::ManaKind::Black,
        proto::ManaKind::Red => vizier_magic::state::ManaKind::Red,
        proto::ManaKind::Green => vizier_magic::state::ManaKind::Green,
        proto::ManaKind::Colorless => vizier_magic::state::ManaKind::Colorless,
        proto::ManaKind::Unspecified
        | proto::ManaKind::Generic
        | proto::ManaKind::Snow
        | proto::ManaKind::Variable => {
            return Err(ComplianceError::invalid(
                "activation must produce a producible mana kind",
            ));
        }
    };
    Ok(Some(value))
}

/// The pick that "producing" names. Several colors are one combination of
/// them, with each color as often as the case writes it.
pub(super) fn named_mana_pick(
    choices: Option<&proto::ChoiceSet>,
) -> Result<Option<ManaPick>, ComplianceError> {
    let Some(first) = first_mana_kind(choices)? else {
        return Ok(None);
    };
    let named = choices
        .into_iter()
        .flat_map(|choices| &choices.choices)
        .filter(|choice| {
            matches!(
                choice.value.as_ref().and_then(|value| value.kind.as_ref()),
                Some(proto::value::Kind::ManaKind(_))
            )
        })
        .collect::<Vec<_>>();
    if named.len() == 1 {
        return Ok(Some(first.into()));
    }
    let mut counts = [0_u32; 5];
    for choice in &named {
        let single = proto::ChoiceSet {
            choices: vec![(*choice).clone()],
            ..proto::ChoiceSet::default()
        };
        let slot = match first_mana_kind(Some(&single))? {
            Some(ManaKind::White) => 0,
            Some(ManaKind::Blue) => 1,
            Some(ManaKind::Black) => 2,
            Some(ManaKind::Red) => 3,
            Some(ManaKind::Green) => 4,
            Some(ManaKind::Colorless) | None => {
                return Err(ComplianceError::invalid(
                    "a combination of mana has colors only",
                ));
            }
        };
        counts[slot] += 1;
    }
    if counts.iter().filter(|count| **count != 0).count() == 1 {
        return Ok(Some(first.into()));
    }
    ManaCombination::new(counts)
        .map(|combination| Some(ManaPick::Combination(combination)))
        .ok_or_else(|| ComplianceError::invalid("activation names too much mana of one color"))
}
