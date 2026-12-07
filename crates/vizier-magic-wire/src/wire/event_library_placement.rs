//! Private replay codec for a rule-declared public library insertion group.
use super::{
    LibraryEdge, LibraryPlacementEvidence, LibraryPlacementOrder, WireError, decode_player,
    encode_player, required, wire,
};

pub(crate) fn encode(value: LibraryPlacementEvidence) -> wire::LibraryPlacementEvidence {
    use wire::library_placement_evidence::{Edge, Order};
    wire::LibraryPlacementEvidence {
        edge: match value.edge {
            LibraryEdge::Top => Edge::Top,
            LibraryEdge::Bottom => Edge::Bottom,
        } as i32,
        order: Some(match value.order {
            LibraryPlacementOrder::Public => Order::Public(wire::Empty {}),
            LibraryPlacementOrder::ChosenBy(player) => Order::ChosenBy(encode_player(player)),
        }),
    }
}

pub(crate) fn decode(
    value: wire::LibraryPlacementEvidence,
) -> Result<LibraryPlacementEvidence, WireError> {
    use wire::library_placement_evidence::{Edge, Order};
    let edge = match Edge::try_from(value.edge) {
        Ok(Edge::Top) => LibraryEdge::Top,
        Ok(Edge::Bottom) => LibraryEdge::Bottom,
        _ => {
            return Err(WireError::new(
                super::super::WireErrorKind::InvalidEnum,
                "library_placement.edge",
            ));
        }
    };
    let order = match required(value.order, "library_placement.order")? {
        Order::Public(_) => LibraryPlacementOrder::Public,
        Order::ChosenBy(player) => LibraryPlacementOrder::ChosenBy(decode_player(player)),
    };
    Ok(LibraryPlacementEvidence { edge, order })
}
