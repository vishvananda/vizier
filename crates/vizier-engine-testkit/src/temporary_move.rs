//! A second storage implementation proves the source-bound relocation contract.
use vizier_engine::temporary_move::{TemporaryMoveHooks, plan};
struct Hooks {
    present: bool,
    moved: bool,
    tracking: Result<(), ()>,
    independent: bool,
}
impl TemporaryMoveHooks for Hooks {
    type Movement = u8;
    type Event = u8;
    type Error = ();
    fn source_present(&self) -> bool {
        self.present
    }
    fn retain_without_source(&self) -> bool {
        self.independent
    }
    fn relocate(&self) -> Result<Option<u8>, ()> {
        Ok(self.moved.then_some(1))
    }
    fn retain(&mut self, moved: &u8) -> Result<Vec<u8>, ()> {
        assert_eq!(*moved, 1);
        self.tracking?;
        Ok(vec![2])
    }
    fn movement_event(&self, moved: u8) -> u8 {
        moved
    }
}
pub(crate) fn source_bound_move_is_atomic_and_incarnation_gated() {
    let mut hooks = Hooks {
        present: true,
        moved: true,
        tracking: Ok(()),
        independent: false,
    };
    assert_eq!(plan(&mut hooks, true), Ok(vec![1, 2]));
    hooks.present = false;
    assert_eq!(plan(&mut hooks, true), Ok(vec![]));
    assert_eq!(plan(&mut hooks, false), Ok(vec![1]));
    hooks.independent = true;
    assert_eq!(plan(&mut hooks, false), Ok(vec![1, 2]));
    // Independent retention does not bypass a duration that requires a source.
    assert_eq!(plan(&mut hooks, true), Ok(vec![]));
    hooks.present = true;
    hooks.moved = false;
    assert_eq!(plan(&mut hooks, true), Ok(vec![]));
    hooks.moved = true;
    hooks.tracking = Err(());
    assert_eq!(plan(&mut hooks, true), Err(()));
}
