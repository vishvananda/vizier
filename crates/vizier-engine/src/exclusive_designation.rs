//! Transfer an exclusive designation without disturbing other stored records.

/// The game supplies recipients, records and their eligibility. The procedure
/// stages complete before/after rows; callers commit them with their reducer.
pub trait ExclusiveDesignation {
    type Recipient: Copy + Eq;
    type Record: Clone + PartialEq;
    type Error;

    fn recipients(&self) -> Vec<Self::Recipient>;
    fn eligible(&self, recipient: Self::Recipient) -> bool;
    fn records(&self, recipient: Self::Recipient) -> Vec<Self::Record>;
    fn is_designation(&self, record: &Self::Record) -> bool;
    /// # Errors
    /// Returns the game's failure to allocate or validate a new record.
    fn new_record(&self, recipient: Self::Recipient) -> Result<Self::Record, Self::Error>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesignationChange<P, R> {
    pub recipient: P,
    pub before: Vec<R>,
    pub after: Vec<R>,
}

pub type DesignationChanges<G> = Vec<
    DesignationChange<<G as ExclusiveDesignation>::Recipient, <G as ExclusiveDesignation>::Record>,
>;

/// Acquire a unique designation, removing it from every other recipient.
/// Reacquiring an already held designation is a no-op. An ineligible or absent
/// recipient leaves the designation untouched. Errors return no partial plan.
///
/// # Errors
/// Propagates failure to construct the game's designation record.
pub fn transfer<G: ExclusiveDesignation>(
    game: &G,
    recipient: G::Recipient,
) -> Result<DesignationChanges<G>, G::Error> {
    let recipients = game.recipients();
    if !recipients.contains(&recipient) || !game.eligible(recipient) {
        return Ok(Vec::new());
    }
    let mut changes = Vec::new();
    for player in recipients {
        let before = game.records(player);
        let held = before.iter().any(|record| game.is_designation(record));
        if player == recipient && held {
            continue;
        }
        let mut after: Vec<_> = before
            .iter()
            .filter(|record| !game.is_designation(record))
            .cloned()
            .collect();
        if player == recipient {
            after.push(game.new_record(player)?);
        }
        if before != after {
            changes.push(DesignationChange {
                recipient: player,
                before,
                after,
            });
        }
    }
    Ok(changes)
}

pub trait ExclusiveDesignationHooks {
    type Participant: Copy + Eq;
    type Error;

    /// Validate the recipient before proposing any change.
    ///
    /// # Errors
    /// Returns the game's eligibility failure.
    fn validate_recipient(&self, recipient: Self::Participant) -> Result<(), Self::Error>;

    /// Read and validate the current unique holder in the staged state.
    ///
    /// # Errors
    /// Rejects invalid storage, including multiple simultaneous holders.
    fn holder(&self) -> Result<Option<Self::Participant>, Self::Error>;

    /// Replace the holder, removing the previous holder when one exists.
    ///
    /// # Errors
    /// Returns the game's proposal failure.
    fn propose_holder(
        &mut self,
        before: Option<Self::Participant>,
        after: Self::Participant,
    ) -> Result<(), Self::Error>;

    /// Propose the consequences of taking the designation, even when retained.
    ///
    /// # Errors
    /// Returns the game's consequence-proposal failure.
    fn propose_taken(&mut self, recipient: Self::Participant) -> Result<(), Self::Error>;
}

/// Acquire or transfer a unique designation, then propose its consequences.
/// Taking it again preserves the holder and still proposes the consequences.
/// Returns whether its holder changed.
///
/// # Errors
/// Propagates validation or proposal failures. The caller must discard all
/// staged proposals on failure; this procedure never commits state itself.
pub fn take<H: ExclusiveDesignationHooks>(
    hooks: &mut H,
    recipient: H::Participant,
) -> Result<bool, H::Error> {
    hooks.validate_recipient(recipient)?;
    let before = hooks.holder()?;
    let changed = before != Some(recipient);
    let plan = match transfer(&HolderTransfer { before, recipient }, recipient) {
        Ok(plan) => plan,
        Err(impossible) => match impossible {},
    };
    if !plan.is_empty() {
        hooks.propose_holder(before, recipient)?;
    }
    hooks.propose_taken(recipient)?;
    Ok(changed)
}

struct HolderTransfer<P> {
    before: Option<P>,
    recipient: P,
}
impl<P: Copy + Eq> ExclusiveDesignation for HolderTransfer<P> {
    type Recipient = P;
    type Record = ();
    type Error = std::convert::Infallible;
    fn recipients(&self) -> Vec<P> {
        let mut recipients = vec![self.recipient];
        if let Some(before) = self.before
            && before != self.recipient
        {
            recipients.push(before);
        }
        recipients
    }
    fn eligible(&self, _: P) -> bool {
        true
    }
    fn records(&self, player: P) -> Vec<()> {
        if self.before == Some(player) {
            vec![()]
        } else {
            vec![]
        }
    }
    fn is_designation(&self, (): &()) -> bool {
        true
    }
    fn new_record(&self, _: P) -> Result<(), Self::Error> {
        Ok(())
    }
}
