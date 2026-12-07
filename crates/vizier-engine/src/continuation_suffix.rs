//! Bound an unexecuted suffix without revisiting any completed iteration.
use super::SequenceCursor;

impl<S, I, G> SequenceCursor<S, I, G> {
    /// Sum the remaining root/frame tails and each remaining full iteration.
    /// The game proves block costs, iteration membership and path semantics.
    /// This calculation never executes an instruction or replays an effect.
    ///
    /// # Errors
    /// Refuses malformed positions, effect groups, completed cursors and overflow.
    pub fn suffix_work_bound<'a, O, E>(
        &self,
        root: &'a [O],
        mut resolve: impl FnMut(&[S]) -> Result<&'a [O], E>,
        mut cost: impl FnMut(&[O]) -> Result<u64, E>,
        mut remaining: impl FnMut(&I) -> Result<u64, E>,
        invalid: impl Fn() -> E,
    ) -> Result<u64, E> {
        if self.complete {
            return Err(invalid());
        }
        let mut total = cost(root.get(self.root_next as usize..).ok_or_else(&invalid)?)?;
        for frame in &self.frames {
            if frame.group.is_some() {
                return Err(invalid());
            }
            let block = resolve(&frame.path)?;
            total = total
                .checked_add(cost(
                    block.get(frame.next as usize..).ok_or_else(&invalid)?,
                )?)
                .ok_or_else(&invalid)?;
            if let Some(iteration) = &frame.iteration {
                let repeats = cost(block)?
                    .checked_mul(remaining(iteration)?)
                    .ok_or_else(&invalid)?;
                total = total.checked_add(repeats).ok_or_else(&invalid)?;
            }
        }
        Ok(total)
    }
}
