//! Plan creation followed by an optional relationship, without an intervening
//! state-based boundary. Failure to establish the relationship preserves creation.

/// A game supplies creation, identity allocation and relationship legality.
pub trait CreationAttachmentHooks {
    type Event;
    type Error;

    /// Plan creation without applying it to authoritative state.
    ///
    /// # Errors
    /// Returns the game hook's creation planning error.
    fn create(&self) -> Result<Vec<Self::Event>, Self::Error>;

    /// Observe the created objects when deciding and planning the relationship.
    ///
    /// # Errors
    /// Returns the game hook's relationship planning error.
    fn attach(&self, created: &[Self::Event]) -> Result<Vec<Self::Event>, Self::Error>;
}

/// Returns creation before relationship events as one transaction. No state-based
/// processing or priority boundary occurs between the two instructions.
///
/// # Errors
/// Returns the hook's error when planning creation or attachment fails.
pub fn plan<H: CreationAttachmentHooks>(hooks: &H) -> Result<Vec<H::Event>, H::Error> {
    let mut events = hooks.create()?;
    events.extend(hooks.attach(&events)?);
    Ok(events)
}
