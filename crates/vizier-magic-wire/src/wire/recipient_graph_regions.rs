//! Region topology and container configuration in the recipient graph.

use vizier_magic::state::{RegionConfiguration, RegionContainerConfiguration, RegionScope};
use vizier_magic::{
    SemanticContainer, SemanticContainerHandle, SemanticRegion, SemanticRegionHandle,
};

use super::super::{
    decode_region_order, decode_region_scope, decode_visibility, decode_zone, encode_region_order,
    encode_region_scope, encode_visibility, encode_zone,
};
use super::{Wired, ids, invalid, nonzero, proto, required};

pub(super) fn region(value: &SemanticRegion) -> proto::Region {
    let configuration = &value.configuration;
    proto::Region {
        handle: value.handle.0,
        kind: encode_zone(configuration.kind),
        scope: Some(encode_region_scope(match configuration.scope {
            RegionScope::Shared => RegionScope::Shared,
            RegionScope::Player(player) => RegionScope::Player(player),
            RegionScope::Team(team) => RegionScope::Team(team),
            RegionScope::Flow(()) => RegionScope::Flow(ids::flow()),
        })),
        order: encode_region_order(configuration.order),
        visibility: encode_visibility(configuration.visibility),
        containers: value
            .containers
            .iter()
            .map(|container| proto::Container {
                handle: container.handle.0,
                kind: super::super::encode_container_kind(container.configuration.kind),
                order: encode_region_order(container.configuration.order),
                visibility: encode_visibility(container.configuration.visibility),
            })
            .collect(),
    }
}

pub(super) fn semantic_region(value: proto::Region) -> Wired<SemanticRegion> {
    let scope = match decode_region_scope(required(value.scope, "graph.region.scope")?)? {
        RegionScope::Shared => RegionScope::Shared,
        RegionScope::Player(player) => RegionScope::Player(player),
        RegionScope::Team(team) => RegionScope::Team(team),
        RegionScope::Flow(flow) if flow == ids::flow() => RegionScope::Flow(()),
        RegionScope::Flow(_) => return Err(invalid("graph.region.scope")),
    };
    Ok(SemanticRegion {
        handle: SemanticRegionHandle(nonzero(value.handle, "graph.region")?),
        configuration: RegionConfiguration {
            kind: decode_zone(value.kind)?,
            scope,
            order: decode_region_order(value.order)?,
            visibility: decode_visibility(value.visibility)?,
        },
        containers: value
            .containers
            .into_iter()
            .map(|container| {
                Ok(SemanticContainer {
                    handle: SemanticContainerHandle(nonzero(container.handle, "graph.container")?),
                    configuration: RegionContainerConfiguration {
                        kind: super::super::decode_container_kind(container.kind)?,
                        order: decode_region_order(container.order)?,
                        visibility: decode_visibility(container.visibility)?,
                    },
                })
            })
            .collect::<Wired<_>>()?,
    })
}
