//! Payment records over game-owned resource properties and reference domains.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaymentRecord<P> {
    pub payments: Vec<P>,
}

/// Rebind provenance without interpreting or discarding resource properties.
pub trait PaymentProvenance {
    type Source;
    type Event;
    type Mapped<S, E>: PaymentProvenance<Source = S, Event = E>;
    /// # Errors
    /// Propagates source/event binding errors without returning a partial payment.
    fn map_references<S, E, Error>(
        &self,
        source: &mut impl FnMut(&Self::Source) -> Result<S, Error>,
        event: &mut impl FnMut(&Self::Event) -> Result<E, Error>,
    ) -> Result<Self::Mapped<S, E>, Error>;
}

impl<P: PaymentProvenance> PaymentRecord<P> {
    /// Preserve the complete record while rebinding game-owned provenance.
    /// # Errors
    /// Propagates binding errors without returning a partial record.
    pub fn try_map_references<S, E, Error>(
        &self,
        mut source: impl FnMut(&P::Source) -> Result<S, Error>,
        mut event: impl FnMut(&P::Event) -> Result<E, Error>,
    ) -> Result<PaymentRecord<P::Mapped<S, E>>, Error> {
        Ok(PaymentRecord {
            payments: self
                .payments
                .iter()
                .map(|payment| payment.map_references(&mut source, &mut event))
                .collect::<Result<_, Error>>()?,
        })
    }
}
