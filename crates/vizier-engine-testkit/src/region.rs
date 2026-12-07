//! The region-configuration contract.

use std::fmt::Debug;

use vizier_core::DenseId;
use vizier_engine::region::{RegionConfiguration, RegionState, VisibilityPolicy};

/// Checks one declared region: a fresh region built from it is empty at
/// epoch zero and reads the same configuration back, a hidden or owner-only
/// visibility carries an identity epoch and a public one does not, and
/// rebinding the flow identity preserves the static rules.
///
/// # Panics
///
/// Panics with the first violated contract.
pub fn check_region_configuration<Z>(configuration: &RegionConfiguration<Z>)
where
    Z: Copy + PartialEq + Debug,
{
    let region: RegionState<Z, ()> = configuration.empty_region(DenseId::from_index(0));
    assert!(
        region.loose_objects.is_empty(),
        "a fresh region holds nothing"
    );
    assert!(
        region.containers.is_empty(),
        "a fresh region has no containers"
    );
    assert_eq!(
        region.identity_epoch, 0,
        "a fresh region starts at epoch zero"
    );
    assert_eq!(
        region.configuration(),
        *configuration,
        "the configuration reads back from the region"
    );
    assert_eq!(
        configuration.visibility.requires_identity_epoch(),
        configuration.visibility != VisibilityPolicy::Public,
        "only a public region can skip identity epochs: {:?}",
        configuration.visibility
    );
    let rebound = configuration
        .try_map_flow(|flow| Ok::<_, ()>(*flow))
        .expect("an identity rebinding never fails");
    assert_eq!(rebound, *configuration, "rebinding keeps the static rules");
}
