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
