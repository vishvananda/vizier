use crate::usage::{UsageAccess, UsageBag, UsageError, record, reset};
use vizier_core::CheckedI64;

#[test]
fn recording_and_partial_reset_preserve_other_intervals() {
    let mut usage = UsageBag::default();
    record(&mut usage, 'a', CheckedI64::new(1)).unwrap();
    record(&mut usage, 'b', CheckedI64::new(3)).unwrap();
    record(&mut usage, 'b', CheckedI64::new(2)).unwrap();
    reset(&mut usage, ['b']);
    assert_eq!(usage.count('a').get(), 1);
    assert_eq!(usage.count('b'), CheckedI64::ZERO);
    reset(&mut usage, ['a', 'a', 'b']);
    assert_eq!(usage, UsageBag::default());
}
#[test]
fn overflow_and_negative_storage_refuse_without_changing_counts() {
    let mut usage = UsageBag::default();
    record(&mut usage, 'a', CheckedI64::new(i64::MAX)).unwrap();
    let before = usage.clone();
    assert_eq!(
        record(&mut usage, 'a', CheckedI64::new(1)),
        Err(UsageError::Overflow)
    );
    assert_eq!(usage, before);
    assert_eq!(
        usage.set_count('a', CheckedI64::new(-1)),
        Err(UsageError::NegativeCount)
    );
    assert_eq!(usage, before);
    assert_eq!(
        record(&mut usage, 'b', CheckedI64::new(-1)),
        Err(UsageError::NegativeCount)
    );
    assert_eq!(usage, before);
}
#[test]
fn zero_is_canonical_absence() {
    let mut usage = UsageBag::default();
    usage.set_count(4, CheckedI64::ZERO).unwrap();
    assert_eq!(usage, UsageBag::default());
    usage.set_count(4, CheckedI64::new(9)).unwrap();
    usage.set_count(4, CheckedI64::ZERO).unwrap();
    assert_eq!(usage, UsageBag::default());
}

#[derive(Debug, PartialEq, Eq)]
struct Bounded(u8);
impl UsageAccess<()> for Bounded {
    type Error = &'static str;
    fn count(&self, (): ()) -> CheckedI64 {
        CheckedI64::new(i64::from(self.0))
    }
    fn set_count(&mut self, (): (), count: CheckedI64) -> Result<(), Self::Error> {
        let value = u8::try_from(count.get()).map_err(|_| "game bound")?;
        self.0 = value;
        Ok(())
    }
    fn clear_count(&mut self, (): ()) {
        self.0 = 0;
    }
    fn overflow() -> Self::Error {
        "arithmetic overflow"
    }
}
#[test]
fn game_storage_keeps_its_own_bounds_and_error_domain() {
    let mut usage = Bounded(u8::MAX);
    assert_eq!(
        record(&mut usage, (), CheckedI64::new(1)),
        Err("game bound")
    );
    assert_eq!(usage, Bounded(u8::MAX));
    reset(&mut usage, [()]);
    record(&mut usage, (), CheckedI64::new(2)).unwrap();
    assert_eq!(usage, Bounded(2));
}
