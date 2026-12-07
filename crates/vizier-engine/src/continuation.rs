//! Resumable traversal of nested instruction sequences.
//!
//! The game resolves paths and owns iteration and effect-group semantics. The
//! cursor owns instruction positions, frame entry and completion order. Fetching
//! an instruction does not advance it: a caller can stop for work or a choice,
//! then explicitly advance once it accepts that instruction.

#[path = "continuation_suffix.rs"]
mod suffix;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SequenceFrame<S, I, G> {
    pub path: Vec<S>,
    pub next: u32,
    pub iteration: Option<I>,
    pub group: Option<G>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SequenceCursor<S, I, G> {
    pub root_next: u32,
    pub frames: Vec<SequenceFrame<S, I, G>>,
    pub complete: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidCursor;

#[derive(Debug, PartialEq, Eq)]
pub enum SequenceNext<'a, O> {
    Instruction(u32, &'a O),
    Effect,
    End,
}

impl<S, I, G> Default for SequenceCursor<S, I, G> {
    fn default() -> Self {
        Self::new()
    }
}

impl<S, I, G> SequenceCursor<S, I, G> {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            root_next: 0,
            frames: Vec::new(),
            complete: false,
        }
    }

    /// Accept the current instruction without executing it.
    ///
    /// # Errors
    /// Refuses a position whose increment would overflow.
    pub fn advance(&mut self) -> Result<(), InvalidCursor> {
        let next = self
            .frames
            .last_mut()
            .map_or(&mut self.root_next, |frame| &mut frame.next);
        *next = next.checked_add(1).ok_or(InvalidCursor)?;
        Ok(())
    }

    pub fn push_frame(&mut self, step: S, iteration: Option<I>, group: Option<G>)
    where
        S: Clone,
    {
        let mut path = self
            .frames
            .last()
            .map(|frame| frame.path.clone())
            .unwrap_or_default();
        path.push(step);
        self.frames.push(SequenceFrame {
            path,
            next: 0,
            iteration,
            group,
        });
    }

    /// Resolve the current instruction, unwinding completed frames as needed.
    /// `repeat` may update game-owned iteration state and returns whether to
    /// restart the frame. `finish` receives a popped frame and returns whether
    /// it emitted an effect that the caller must process before continuing.
    /// Callers retain responsibility for validating restored game-owned data.
    /// `invalid` preserves the game's existing error for malformed positions.
    ///
    /// # Errors
    /// Refuses out-of-range positions and propagates path or completion errors.
    ///
    /// # Panics
    /// Panics if an internal frame completed without being present in the stack.
    pub fn next_with<'a, O, E>(
        &mut self,
        root: &'a [O],
        mut resolve: impl FnMut(&[S]) -> Result<&'a [O], E>,
        mut repeat: impl FnMut(&mut SequenceFrame<S, I, G>) -> Result<bool, E>,
        mut finish: impl FnMut(&mut Self, SequenceFrame<S, I, G>) -> Result<bool, E>,
        invalid: impl Fn() -> E,
    ) -> Result<SequenceNext<'a, O>, E> {
        if self.complete {
            return Ok(SequenceNext::End);
        }
        loop {
            let Some(frame) = self.frames.last_mut() else {
                let index = usize::try_from(self.root_next).map_err(|_| invalid())?;
                if let Some(operation) = root.get(index) {
                    return Ok(SequenceNext::Instruction(self.root_next, operation));
                }
                if index != root.len() {
                    return Err(invalid());
                }
                self.complete = true;
                return Ok(SequenceNext::End);
            };
            let block = resolve(&frame.path)?;
            let index = usize::try_from(frame.next).map_err(|_| invalid())?;
            if let Some(operation) = block.get(index) {
                return Ok(SequenceNext::Instruction(frame.next, operation));
            }
            if index != block.len() {
                return Err(invalid());
            }
            if repeat(frame)? {
                frame.next = 0;
                continue;
            }
            let frame = self.frames.pop().expect("completed frame");
            if finish(self, frame)? {
                return Ok(SequenceNext::Effect);
            }
        }
    }
}
