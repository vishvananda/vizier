//! Game-owned payment properties around shared provenance rebinding.
use super::Payment;

impl<S, E> vizier_engine::payment_record::PaymentProvenance for Payment<S, E> {
    type Source = S;
    type Event = E;
    type Mapped<T, F> = Payment<T, F>;

    fn map_references<T, F, Error>(
        &self,
        source: &mut impl FnMut(&S) -> Result<T, Error>,
        event: &mut impl FnMut(&E) -> Result<F, Error>,
    ) -> Result<Payment<T, F>, Error> {
        Ok(Payment {
            requirement: self.requirement,
            source: source(&self.source)?,
            produced_by: event(&self.produced_by)?,
            amount: self.amount,
            riders: self.riders.clone(),
            kind: self.kind,
            snow: self.snow,
            restrictions: self.restrictions.clone(),
        })
    }
}
