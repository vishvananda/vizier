//! Copy creation snapshots before allocation and leaves unavailable sources untouched.
/// Check snapshot failures and the immutable values used after storage mutation.
///
/// # Panics
/// Panics if allocation reads changed values or follows a failed snapshot.
pub fn check_snapshot_before_allocation() {
    struct Factory {
        value: Option<u32>,
        allocations: u32,
    }
    impl vizier_engine::object_copy::CopyFactory for Factory {
        type Source = ();
        type Values = u32;
        type Copy = u32;
        type Error = ();
        fn snapshot(&self, (): &()) -> Result<u32, ()> {
            self.value.ok_or(())
        }
        fn instantiate(&mut self, (): &(), values: u32) -> Result<u32, ()> {
            self.allocations += 1;
            self.value = Some(99);
            Ok(values)
        }
    }
    let mut factory = Factory {
        value: Some(7),
        allocations: 0,
    };
    assert_eq!(vizier_engine::object_copy::create(&mut factory, &()), Ok(7));
    assert_eq!(factory.allocations, 1);
    factory.value = None;
    assert_eq!(
        vizier_engine::object_copy::create(&mut factory, &()),
        Err(())
    );
    assert_eq!(factory.allocations, 1);
}
