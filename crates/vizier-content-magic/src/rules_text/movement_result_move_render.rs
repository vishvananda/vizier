//! Decode zone-change proposals and their independently selected inputs.

use vizier_rules::{
    MAXIMUM_BOUNDED_ITEMS, Operation, ProposalKind, RegionKind, Register, SelectorKind, ValueType,
};

use super::{Receipt, TokenBuilder};
use crate::rules_text::{
    RulesTextErrorKind, object_set_decode::card_region_members,
    ordered_object_effects_render::group_phrase,
};
use crate::{AbilityDefinition, DefinitionCatalog, RegionCardType};

pub(super) struct Movement {
    pub(super) result: Register,
    objects: Objects,
    region: RegionKind,
    owner: bool,
    tapped: bool,
}

pub(super) enum Objects {
    Announced,
    Before(usize),
    Graveyard(Vec<RegionCardType>),
    After {
        instruction: usize,
        latest: bool,
        region: Option<RegionKind>,
    },
}

pub(super) fn decode_announced_objects(
    operations: &mut &[Operation],
    ability: Register,
    maximum: u16,
) -> Option<Register> {
    let [
        Operation::Select {
            out: targets,
            selector: SelectorKind::LegalTargets,
            inputs: announced,
            maximum: a,
        },
        Operation::Select {
            out: objects,
            selector: SelectorKind::ObjectsFromTargets,
            inputs,
            maximum: b,
        },
        rest @ ..,
    ] = *operations
    else {
        return None;
    };
    if *a != maximum
        || *b != maximum
        || announced.as_slice() != [ability]
        || inputs.as_slice() != [*targets]
    {
        return None;
    }
    *operations = rest;
    Some(*objects)
}

pub(super) fn decode(
    operations: &mut &[Operation],
    controller: Register,
    targets: Option<Register>,
    receipts: &[Receipt],
) -> Option<Movement> {
    let mut input = *operations;
    let selected = decode_after(&mut input, receipts).or_else(|| {
        let mut region = input;
        let (types, selected) =
            card_region_members(&mut region, RegionKind::Graveyard, Some(controller))?;
        input = region;
        Some((selected, Objects::Graveyard(types)))
    });
    let [
        Operation::ResolveRegion {
            out: region,
            kind: destination,
            owner: None,
        },
        Operation::ConstBool {
            out: owner,
            value: owner_control,
        },
        Operation::ConstBool {
            out: tapped,
            value: tapped_entry,
        },
        Operation::ProposeEventWithResult {
            out,
            kind: ProposalKind::ZoneMove,
            inputs,
        },
        rest @ ..,
    ] = input
    else {
        return None;
    };
    let [objects, to_region, player, by_owner, entry] = inputs.as_slice() else {
        return None;
    };
    if [*to_region, *player, *by_owner, *entry] != [*region, controller, *owner, *tapped]
        || out.value_type != ValueType::ObjectSet
    {
        return None;
    }
    let objects = if let Some((selected, operand)) = selected {
        (*objects == selected).then_some(operand)?
    } else if Some(*objects) == targets {
        Objects::Announced
    } else {
        Objects::Before(
            receipts
                .iter()
                .position(|receipt| receipt.register == *objects)?
                + 1,
        )
    };
    if !matches!(
        (destination, owner_control, tapped_entry),
        (RegionKind::Exile, false, false) | (RegionKind::Battlefield, _, _)
    ) {
        return None;
    }
    *operations = rest;
    Some(Movement {
        result: *out,
        objects,
        region: *destination,
        owner: *owner_control,
        tapped: *tapped_entry,
    })
}

pub(super) fn decode_after(
    operations: &mut &[Operation],
    receipts: &[Receipt],
) -> Option<(Register, Objects)> {
    let [Operation::LoadCapture { out, capture_tag }, rest @ ..] = *operations else {
        return None;
    };
    let instruction = receipts.iter().position(|receipt| {
        receipt.verb == "moved"
            && vizier_rules::zone_move_arrivals_capture(receipt.register)
                .is_some_and(|capture| capture.tag == *capture_tag)
    })? + 1;
    let mut selected = *out;
    let mut region = None;
    *operations = rest;
    if let [
        Operation::ResolveRegion {
            out: location,
            kind,
            owner: None,
        },
        Operation::Select {
            out: filtered,
            selector: SelectorKind::ObjectsInSetInRegion,
            inputs,
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        rest @ ..,
    ] = rest
        && inputs.as_slice() == [selected, *location]
    {
        selected = *filtered;
        region = Some(*kind);
        *operations = rest;
    }
    Some((
        selected,
        Objects::After {
            instruction,
            latest: instruction == receipts.len(),
            region,
        },
    ))
}

impl Movement {
    pub(super) fn append(
        &self,
        output: &mut TokenBuilder,
        catalog: &DefinitionCatalog,
        ability: &AbilityDefinition,
    ) -> Result<(), RulesTextErrorKind> {
        output.text(if self.region == RegionKind::Exile {
            "Exile "
        } else {
            "Return "
        });
        match &self.objects {
            Objects::Announced => output.extend(group_phrase(catalog, &ability.targets[0], false)?),
            Objects::Graveyard(types) => {
                output.text("all ");
                if !types.is_empty() {
                    let names = types
                        .iter()
                        .map(|kind| kind.oracle_name().to_lowercase())
                        .collect::<Vec<_>>();
                    output.text(names.join(" and "));
                    output.text(" ");
                }
                output.text("cards from your graveyard");
            }
            Objects::Before(instruction) => output.text(format!(
                "the original objects from movement instruction {instruction}"
            )),
            Objects::After {
                instruction,
                latest,
                region,
            } => {
                if *latest {
                    output.text("those cards");
                } else {
                    output.text(format!(
                        "the cards moved by movement instruction {instruction}"
                    ));
                }
                match region {
                    Some(RegionKind::Exile) => output.text(" still in exile"),
                    Some(RegionKind::Battlefield) => output.text(" still on the battlefield"),
                    Some(_) => {
                        return Err(RulesTextErrorKind::InvalidProgramShape(
                            "movement result region",
                        ));
                    }
                    None => {}
                }
            }
        }
        if self.region == RegionKind::Battlefield {
            output.text(" to the battlefield");
            if self.tapped {
                output.text(" tapped");
            }
            output.text(if self.owner {
                " under their owners' control"
            } else if matches!(&self.objects, Objects::Graveyard(_)) {
                ""
            } else {
                " under your control"
            });
        }
        output.text(".");
        Ok(())
    }
}
