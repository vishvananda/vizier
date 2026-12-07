//! Reserve distinct identities and plan an ordered creation batch atomically.
/// Games own identity storage, object characteristics and event vocabulary.
pub trait CreationBatchHooks {
    type Identity;
    type Event;
    type Error;
    /// Return the next `total` uncommitted identities, or fail without mutation.
    ///
    /// # Errors
    /// Returns the game's allocation/capacity error.
    fn identities(&self, total: usize) -> Result<Vec<Self::Identity>, Self::Error>;
    /// Construct one event without publishing it to authoritative state.
    ///
    /// # Errors
    /// Returns the game's creation validation error.
    fn create(&self, identity: Self::Identity) -> Result<Self::Event, Self::Error>;
    fn capacity_error(&self) -> Self::Error;
}
/// Plan all creations before the caller commits any. Earlier uncommitted
/// creations reserve a prefix of the same identity sequence.
///
/// # Errors
/// Refuses arithmetic overflow, inconsistent allocation or a failing game hook.
pub fn plan<H: CreationBatchHooks>(
    hooks: &H,
    reserved: usize,
    count: usize,
) -> Result<Vec<H::Event>, H::Error> {
    if count == 0 {
        return Ok(Vec::new());
    }
    let total = reserved
        .checked_add(count)
        .ok_or_else(|| hooks.capacity_error())?;
    let ids = hooks.identities(total)?;
    if ids.len() != total {
        return Err(hooks.capacity_error());
    }
    ids.into_iter()
        .skip(reserved)
        .map(|id| hooks.create(id))
        .collect()
}

/// A game's vocabulary for retaining a newly created batch in a later instruction.
pub trait CreationFollowupHooks {
    type Identity;
    type Event;
    type Error;
    fn created_identity(&self, event: &Self::Event) -> Option<Self::Identity>;
    /// Build the delayed instruction from the actual created incarnations.
    ///
    /// # Errors
    /// Refuses an invalid capture or delayed registration.
    fn followup(&mut self, identities: Vec<Self::Identity>) -> Result<Self::Event, Self::Error>;
}

/// Keep a creation batch and its delayed instruction in one uncommitted plan.
/// Only this batch supplies identities; earlier or later creations cannot join it.
///
/// # Errors
/// Returns the game's delayed registration error without publishing events.
pub fn with_followup<H: CreationFollowupHooks>(
    hooks: &mut H,
    mut events: Vec<H::Event>,
) -> Result<Vec<H::Event>, H::Error> {
    let identities = events
        .iter()
        .filter_map(|event| hooks.created_identity(event))
        .collect();
    events.push(hooks.followup(identities)?);
    Ok(events)
}
