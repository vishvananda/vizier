//! Source-bound relocation: move first, then retain the successor identities.

/// Storage and vocabulary supplied by a game. All methods plan, never commit.
pub trait TemporaryMoveHooks {
    type Movement;
    type Event;
    type Error;

    fn source_present(&self) -> bool;

    /// Independent continuations retain their subjects after the source departs.
    fn retain_without_source(&self) -> bool {
        false
    }

    /// # Errors
    /// Propagates relocation proposal failures.
    fn relocate(&self) -> Result<Option<Self::Movement>, Self::Error>;

    /// # Errors
    /// Propagates identity allocation or tracking failures.
    fn retain(&mut self, movement: &Self::Movement) -> Result<Vec<Self::Event>, Self::Error>;

    fn movement_event(&self, movement: Self::Movement) -> Self::Event;
}

/// A duration that has already ended cannot start a move. Otherwise the move
/// precedes its tracking marker in the same transaction. The source incarnation,
/// not a similarly named successor, determines whether the duration remains live.
/// Legacy delayed-return procedures may relocate after their source has gone;
/// they create no marker in that case.
///
/// # Errors
/// Propagates the game's planning errors without committing partial work.
pub fn plan<H: TemporaryMoveHooks>(
    hooks: &mut H,
    require_source: bool,
) -> Result<Vec<H::Event>, H::Error> {
    let present = hooks.source_present();
    if require_source && !present {
        return Ok(Vec::new());
    }
    let Some(movement) = hooks.relocate()? else {
        return Ok(Vec::new());
    };
    let tracking = if present || hooks.retain_without_source() {
        hooks.retain(&movement)?
    } else {
        Vec::new()
    };
    let mut events = vec![hooks.movement_event(movement)];
    events.extend(tracking);
    Ok(events)
}
