//! Structural contract for frozen characteristics. Content membership is checked
//! separately against the pinned catalog; game membership belongs to the caller.
use super::{CurrentCharacteristics, StateValidationError};
use vizier_core::PlayerId;

pub(crate) fn validate_snapshot_characteristics(
    value: &CurrentCharacteristics,
    mut player_exists: impl FnMut(PlayerId) -> bool,
) -> Result<(), StateValidationError> {
    if value
        .controller
        .is_some_and(|player| !player_exists(player))
        // Ability grants use sorted instances. Printed keywords retain their
        // definition order, including repeated instances.
        || !value.abilities.windows(2).all(|pair| pair[0] <= pair[1])
    {
        return Err(StateValidationError::InvalidLastKnown);
    }
    Ok(())
}
