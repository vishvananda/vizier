use vizier_core::{DenseId, PlayerId};

use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Zone {
    Deck,
    Table,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Container {
    Pile,
}

#[test]
fn a_configuration_builds_an_empty_region_and_reads_back() {
    let configuration = RegionConfiguration {
        kind: Zone::Deck,
        scope: RegionScope::Player(PlayerId(2)),
        order: RegionOrder::TopAtEnd,
        visibility: VisibilityPolicy::Hidden,
    };
    let region: RegionState<Zone, Container> = configuration.empty_region(DenseId::from_index(7));
    assert_eq!(region.id, DenseId::from_index(7));
    assert!(region.loose_objects.is_empty());
    assert_eq!(region.identity_epoch, 0);
    assert_eq!(region.configuration(), configuration);
}

#[test]
fn a_container_configuration_builds_an_empty_container() {
    let configuration = RegionContainerConfiguration {
        kind: Container::Pile,
        order: RegionOrder::TopAtStart,
        visibility: VisibilityPolicy::TopPublic,
    };
    let container = configuration.empty_container(vizier_core::EntityId::from_parts(3, 1));
    assert!(container.objects.is_empty());
    assert_eq!(container.configuration(), configuration);
}

#[test]
fn flow_scopes_rebind_and_other_scopes_pass_through() {
    let shared: RegionConfiguration<Zone, u8> = RegionConfiguration {
        kind: Zone::Table,
        scope: RegionScope::Shared,
        order: RegionOrder::Unordered,
        visibility: VisibilityPolicy::Public,
    };
    let mapped = shared
        .try_map_flow(|_: &u8| Err::<u16, &str>("unused"))
        .expect("a shared scope does not consult the flow binding");
    assert_eq!(mapped.scope, RegionScope::Shared);
    let flow: RegionConfiguration<Zone, u8> = RegionConfiguration {
        scope: RegionScope::Flow(4),
        ..shared
    };
    assert_eq!(
        flow.try_map_flow(|id: &u8| Ok::<u16, &str>(u16::from(*id) * 10))
            .map(|c| c.scope),
        Ok(RegionScope::Flow(40))
    );
    assert_eq!(
        flow.try_map_flow(|_: &u8| Err::<u16, &str>("missing")),
        Err("missing")
    );
}

#[test]
fn object_locations_map_both_references_and_stop_at_the_first_failure() {
    let location = ObjectLocation {
        region: 1u8,
        container: Some(5u8),
    };
    assert_eq!(
        location.try_map_references(
            |r| Ok::<_, ()>(u16::from(*r) + 1),
            |r, c| Ok(u16::from(*r) * 100 + u16::from(*c))
        ),
        Ok(ObjectLocation {
            region: 2,
            container: Some(105),
        })
    );
    assert_eq!(
        location.try_map_references(
            |_| Ok::<u16, &str>(0),
            |_, _| Err::<u16, &str>("no container binding")
        ),
        Err("no container binding")
    );
    let loose = ObjectLocation::<u8, u8> {
        region: 1,
        container: None,
    };
    assert_eq!(
        loose.try_map_references(|r| Ok::<_, ()>(*r), |_, _| Err::<u8, ()>(())),
        Ok(ObjectLocation {
            region: 1,
            container: None,
        })
    );
}

#[test]
fn only_public_locations_skip_identity_epochs() {
    assert!(!VisibilityPolicy::Public.requires_identity_epoch());
    assert!(VisibilityPolicy::OwnerOnly.requires_identity_epoch());
    assert!(VisibilityPolicy::Hidden.requires_identity_epoch());
    assert!(VisibilityPolicy::TopPublic.requires_identity_epoch());
}
