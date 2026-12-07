//! Contract for the once-only counter/status procedure, independent of game vocabulary.
use vizier_engine::counter_designation::{CounterDesignationHooks, counter_then_designate};
#[derive(Default)]
struct Hooks {
    designated: bool,
    prevented: bool,
    fail: bool,
    events: Vec<&'static str>,
}
impl CounterDesignationHooks for Hooks {
    type Error = ();
    fn is_designated(&self) -> bool {
        self.designated
    }
    fn change_counters(&mut self) -> Result<(), ()> {
        if self.fail {
            return Err(());
        }
        if !self.prevented {
            self.events.push("counters");
        }
        Ok(())
    }
    fn designate(&mut self) -> Result<(), ()> {
        self.events.push("designation");
        self.designated = true;
        Ok(())
    }
}

pub(crate) fn once_only_status_is_independent_of_counters_and_failed_proposals() {
    for prevented in [false, true] {
        let mut hooks = Hooks {
            prevented,
            ..Hooks::default()
        };
        assert_eq!(counter_then_designate(&mut hooks), Ok(true));
        assert_eq!(
            hooks.events,
            if prevented {
                vec!["designation"]
            } else {
                vec!["counters", "designation"]
            }
        );
        assert_eq!(counter_then_designate(&mut hooks), Ok(false));
        assert!(hooks.designated);
    }
    let mut hooks = Hooks {
        fail: true,
        ..Hooks::default()
    };
    assert_eq!(counter_then_designate(&mut hooks), Err(()));
    assert!(!hooks.designated);
    assert!(hooks.events.is_empty());
}
