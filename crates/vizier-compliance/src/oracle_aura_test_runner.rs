//! These generic Oracle aura fixtures name only basic lands. Share their
//! focused production compiler, while each fixture gets fresh execution state.
use crate::ExecutionPath;
use crate::adapter::AdapterResult;
use std::cell::RefCell;

type Runner = Box<dyn FnMut(&[u8], &str, ExecutionPath) -> AdapterResult>;

thread_local! {
    static RUNNER: RefCell<Runner> = RefCell::new(Box::new(
        crate::adapter::fixture_session_for_sources(&[include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-coven-exile-cost.mtg"
        ).as_bytes()]).expect("canonical basic-land sources for generic Oracle aura fixtures")
    ));
}

pub(super) fn execute(source: &str) -> AdapterResult {
    RUNNER.with(|runner| {
        runner.borrow_mut()(source.as_bytes(), "generic-aura.mtg", ExecutionPath::Native)
    })
}
