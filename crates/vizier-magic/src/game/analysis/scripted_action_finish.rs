//! Final binding checks the current offer and the reconstructed command.
use super::{
    Context, Kind, MagicCommand, PlayerId, SimulationAction, SimulationError, context_command,
    validate_offer,
};
pub(super) fn bind(
    context: &Context,
    player: PlayerId,
    command: &MagicCommand,
    kind: Kind,
) -> Result<SimulationAction, SimulationError> {
    validate_offer(context, &kind)?;
    let action = SimulationAction { player, kind };
    if context_command(context, &action)? != *command {
        return Err(SimulationError::InvalidAction);
    }
    Ok(action)
}
