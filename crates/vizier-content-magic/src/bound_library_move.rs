//! Encode and decode simultaneous movement of an exact selected set.

use vizier_rules::{
    IterationAuthority, Operation, ProposalKind, QueryKind, RegionKind, Register, ValueType,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Destination {
    OwnersHand,
    OwnersGraveyard,
    Exile,
    Battlefield { tapped: bool },
}

impl Destination {
    #[must_use]
    pub const fn owned_region(self) -> Option<RegionKind> {
        match self {
            Self::OwnersHand => Some(RegionKind::Hand),
            Self::OwnersGraveyard => Some(RegionKind::Graveyard),
            Self::Exile | Self::Battlefield { .. } => None,
        }
    }
}

pub(crate) fn decode(
    operation: &Operation,
    owner: Register,
    objects: Register,
    bound: u16,
) -> Option<Destination> {
    let Operation::Simultaneous {
        maximum,
        operations,
    } = operation
    else {
        return None;
    };
    if *maximum != bound {
        return None;
    }
    let (last, prefix) = operations.split_last()?;
    let Operation::ForEach {
        collection,
        item,
        maximum,
        authority: IterationAuthority::FiniteCollection,
        operations,
    } = last
    else {
        return None;
    };
    if *collection != objects || *maximum != bound {
        return None;
    }
    let [
        Operation::AsTarget { out: target, input },
        body @ ..,
        Operation::ProposeEvent {
            kind: ProposalKind::ZoneMove,
            inputs,
        },
    ] = operations.as_slice()
    else {
        return None;
    };
    if input != item {
        return None;
    }
    match (prefix, body) {
        (
            [],
            [
                Operation::Query {
                    out: card_owner,
                    kind: QueryKind::ObjectOwner,
                    inputs: queried,
                },
                Operation::ResolveRegion {
                    out: region,
                    kind,
                    owner: Some(region_owner),
                },
            ],
        ) if queried.as_slice() == [*item]
            && card_owner == region_owner
            && inputs.as_slice() == [*target, *region, *card_owner] =>
        {
            match kind {
                RegionKind::Hand => Some(Destination::OwnersHand),
                RegionKind::Graveyard => Some(Destination::OwnersGraveyard),
                _ => None,
            }
        }
        (
            [
                Operation::ResolveRegion {
                    out: exile,
                    kind: RegionKind::Exile,
                    owner: None,
                },
            ],
            [],
        ) if inputs.as_slice() == [*target, *exile, owner] => Some(Destination::Exile),
        (
            [
                Operation::ResolveRegion {
                    out: battlefield,
                    kind: RegionKind::Battlefield,
                    owner: None,
                },
                tapped @ ..,
            ],
            [],
        ) => match tapped {
            [] if inputs.as_slice() == [*target, *battlefield, owner] => {
                Some(Destination::Battlefield { tapped: false })
            }
            [Operation::ConstBool { out, value: true }]
                if inputs.as_slice() == [*target, *battlefield, owner, *out] =>
            {
                Some(Destination::Battlefield { tapped: true })
            }
            _ => None,
        },
        _ => None,
    }
}

#[must_use]
pub fn encode(
    destination: Destination,
    owner: Register,
    objects: Register,
    maximum: u16,
    mut next: impl FnMut(ValueType) -> Register,
) -> Operation {
    let region = next(ValueType::Region);
    let item = next(ValueType::Object);
    let target = next(ValueType::Target);
    let mut operations = Vec::new();
    let mut body = vec![Operation::AsTarget {
        out: target,
        input: item,
    }];
    let inputs = match destination {
        Destination::OwnersHand | Destination::OwnersGraveyard => {
            let kind = if destination == Destination::OwnersHand {
                RegionKind::Hand
            } else {
                RegionKind::Graveyard
            };
            let card_owner = next(ValueType::Player);
            body.extend([
                Operation::Query {
                    out: card_owner,
                    kind: QueryKind::ObjectOwner,
                    inputs: vec![item],
                },
                Operation::ResolveRegion {
                    out: region,
                    kind,
                    owner: Some(card_owner),
                },
            ]);
            vec![target, region, card_owner]
        }
        Destination::Exile => {
            operations.push(Operation::ResolveRegion {
                out: region,
                kind: RegionKind::Exile,
                owner: None,
            });
            vec![target, region, owner]
        }
        Destination::Battlefield { tapped } => {
            operations.push(Operation::ResolveRegion {
                out: region,
                kind: RegionKind::Battlefield,
                owner: None,
            });
            let mut inputs = vec![target, region, owner];
            if tapped {
                let arrival = next(ValueType::Bool);
                operations.push(Operation::ConstBool {
                    out: arrival,
                    value: true,
                });
                inputs.push(arrival);
            }
            inputs
        }
    };
    body.push(Operation::ProposeEvent {
        kind: ProposalKind::ZoneMove,
        inputs,
    });
    operations.push(Operation::ForEach {
        collection: objects,
        item,
        maximum,
        authority: IterationAuthority::FiniteCollection,
        operations: body,
    });
    Operation::Simultaneous {
        maximum,
        operations,
    }
}
