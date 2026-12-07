//! Shared pass accumulation for a priority window. Games choose the next seat,
//! resolve the top stack object, and handle an empty stack at the completed boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PassProgress<P> {
    pub passed: Vec<P>,
    pub complete: bool,
}
/// Record a pass exactly once, preserving priority order and multiplayer semantics.
/// A command from a seat other than the holder is refused.
#[must_use]
pub fn record_pass<P: Copy + Eq>(
    holder: P,
    actor: P,
    passed: &[P],
    participants: usize,
) -> Option<PassProgress<P>> {
    let plan = PassPlan::new(holder, actor, passed, participants)?;
    Some(PassProgress {
        passed: plan.materialize(holder, passed),
        complete: plan.complete,
    })
}

// A completed window needs no new pass list. Keep admission and completion
// shared with record_pass, but materialize history only for its consumers.
struct PassPlan {
    append_holder: bool,
    complete: bool,
}

impl PassPlan {
    fn new<P: Copy + Eq>(holder: P, actor: P, passed: &[P], participants: usize) -> Option<Self> {
        if holder != actor || participants == 0 {
            return None;
        }
        let append_holder = !passed.contains(&holder);
        let complete =
            passed.len() >= participants || (append_holder && passed.len() == participants - 1);
        Some(Self {
            append_holder,
            complete,
        })
    }

    fn materialize<P: Copy>(&self, holder: P, passed: &[P]) -> Vec<P> {
        passed
            .iter()
            .copied()
            .chain(self.append_holder.then_some(holder))
            .collect()
    }
}

/// Read the already-admitted window without changing game-owned storage.
pub trait StateAccess {
    type Player: Copy + Eq;
    type StackObject;

    fn holder(&self) -> Self::Player;
    fn passed(&self) -> &[Self::Player];
    fn participants(&self) -> usize;
    fn stack_top(&self) -> Option<Self::StackObject>;
}

/// Games supply their participant ring, including departure and turn direction.
pub trait Rules: StateAccess {
    fn next_player(&self, current: Self::Player) -> Self::Player;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AfterPass<P, O> {
    Handoff { holder: P, passed: Vec<P> },
    Resolve(O),
    EmptyStack,
}

/// Plan the consequence of a pass against one game-owned window. Only a full
/// round of passes can inspect and resolve the stack top or advance an empty
/// stack. Games own the resulting events, resolution and turn-based actions.
/// An unavailable window must be refused before invoking this procedure.
#[must_use]
pub fn after_pass<R: Rules>(
    state: &R,
    actor: R::Player,
) -> Option<AfterPass<R::Player, R::StackObject>> {
    let plan = PassPlan::new(state.holder(), actor, state.passed(), state.participants())?;
    if !plan.complete {
        return Some(AfterPass::Handoff {
            holder: state.next_player(state.holder()),
            passed: plan.materialize(state.holder(), state.passed()),
        });
    }
    Some(match state.stack_top() {
        Some(top) => AfterPass::Resolve(top),
        None => AfterPass::EmptyStack,
    })
}

#[cfg(test)]
#[path = "priority_tests.rs"]
mod tests;
