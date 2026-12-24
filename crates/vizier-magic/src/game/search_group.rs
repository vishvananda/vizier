//! Interleave disposable search lines on one thread.
use super::{ExecutionMode, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome};

impl MagicEngine {
    /// Advance independent search engines one command per round in slice order.
    /// The slice length sets the group width. The callbacks receive the original
    /// index even after other lines finish. A policy can inspect the current
    /// engine to choose the next move or return `None` to finish that line.
    ///
    /// Every submission runs to a decision or completion just like [`Self::submit`].
    /// Suspended decisions can be answered on the next round. After reporting
    /// a rejection or fault this skips all further commands for that line.
    /// Discard a faulted search engine. As with a hypothetical fork, completed
    /// history is discarded after each submission. Pending receipts survive.
    ///
    /// # Errors
    /// Returns the first non-Search index before invoking either callback or
    /// changing any engine.
    pub fn run_search_group(
        engines: &mut [Self],
        mut next: impl FnMut(usize, &Self) -> Option<(MagicCommandMeta, MagicCommand)>,
        mut observe: impl FnMut(usize, MagicOutcome),
    ) -> Result<(), usize> {
        if let Some(index) = engines
            .iter()
            .position(|e| e.execution_mode != ExecutionMode::Search)
        {
            return Err(index);
        }
        let mut active: Vec<_> = (0..engines.len()).collect();
        while !active.is_empty() {
            active.retain(|&index| {
                let engine = &mut engines[index];
                let Some((meta, command)) = next(index, engine) else {
                    return false;
                };
                let outcome = engine.submit(meta, command);
                let keep = !outcome.refused();
                engine.discard_search_history();
                observe(index, outcome);
                keep
            });
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "search_group_tests.rs"]
mod tests;
