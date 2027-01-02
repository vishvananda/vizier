//! Names the card content that one encoded player view uses. A client that
//! loads content on demand reads this before it can decode the view.
use std::collections::BTreeSet;

use prost::Message;
use prost::bytes::Buf;
use prost::encoding::{DecodeContext, WireType, decode_key, decode_varint, skip_field};

use crate::vizier::recipient::v1 as wire;

include!(concat!(env!("OUT_DIR"), "/view_card_fields.rs"));

#[derive(Clone, Copy)]
enum Field {
    Message(usize),
    Families,
    Card { unwritten: bool },
    Face { unwritten: bool },
    Ability { unwritten: bool },
}

/// Row IDs of a release. A list can hold IDs that the view does not use, so
/// an ID without a row is not an error.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ViewCards {
    pub cards: BTreeSet<u32>,
    pub faces: BTreeSet<u32>,
    pub abilities: BTreeSet<u32>,
}

/// Lists the cards, faces and abilities that an encoded player view names,
/// with those in its history and in its recipient facts. There is no list for
/// bytes that are malformed or exceed the size of a player view.
#[must_use]
pub fn view_cards(view: &[u8]) -> Option<ViewCards> {
    let mut found = ViewCards::default();
    (view.len() <= crate::MAXIMUM_PLAYER_VIEW_BYTES).then_some(())?;
    found.message(view, 0, DEPTH)?;
    Some(found)
}

/// Deeper than each schema here, as in `prost`.
const DEPTH: u32 = 100;

impl ViewCards {
    fn message(&mut self, mut bytes: &[u8], index: usize, depth: u32) -> Option<()> {
        let (whole, fields) = (bytes, MESSAGES[index]);
        let mut written = BTreeSet::new();
        while bytes.has_remaining() {
            let (tag, wire_type) = decode_key(&mut bytes).ok()?;
            let field = fields.iter().find(|(number, _)| *number == tag);
            match (field.map(|(_, field)| *field), wire_type) {
                (Some(Field::Message(child)), WireType::LengthDelimited) if depth > 0 => {
                    self.message(section(&mut bytes)?, child, depth - 1)?;
                }
                (
                    Some(field @ (Field::Card { .. } | Field::Face { .. } | Field::Ability { .. })),
                    WireType::Varint,
                ) => {
                    written.insert(tag);
                    self.row(field, decode_varint(&mut bytes).ok()?);
                }
                (
                    Some(field @ (Field::Card { .. } | Field::Face { .. } | Field::Ability { .. })),
                    WireType::LengthDelimited,
                ) => {
                    written.insert(tag);
                    let mut packed = section(&mut bytes)?;
                    while packed.has_remaining() {
                        self.row(field, decode_varint(&mut packed).ok()?);
                    }
                }
                _ => skip_field(wire_type, tag, &mut bytes, DecodeContext::default()).ok()?,
            }
        }
        for (tag, field) in fields {
            match field {
                Field::Card { unwritten: true }
                | Field::Face { unwritten: true }
                | Field::Ability { unwritten: true }
                    if !written.contains(tag) =>
                {
                    self.row(*field, 0);
                }
                Field::Families if depth > 0 => self.families(whole, depth - 1)?,
                Field::Card { .. }
                | Field::Face { .. }
                | Field::Ability { .. }
                | Field::Families
                | Field::Message(_) => {}
            }
        }
        Some(())
    }

    fn families(&mut self, bytes: &[u8], depth: u32) -> Option<()> {
        let checkpoint = wire::RecipientCheckpoint::decode(bytes).ok()?;
        let header = checkpoint.header.unwrap_or_default();
        for (capability, family) in header.capabilities.iter().zip(&checkpoint.families) {
            // Messages 1, 2 and 3 are the families in the order of the enum.
            let index = match capability.family() {
                wire::Family::Unspecified => continue,
                wire::Family::Knowledge => 1,
                wire::Family::ReferenceGraph => 2,
                wire::Family::HiddenRights => 3,
            };
            self.message(family, index, depth)?;
        }
        Some(())
    }

    fn row(&mut self, field: Field, id: u64) {
        let Ok(id) = u32::try_from(id) else { return };
        match field {
            Field::Card { .. } => self.cards.insert(id),
            Field::Face { .. } => self.faces.insert(id),
            Field::Ability { .. } => self.abilities.insert(id),
            Field::Message(_) | Field::Families => false,
        };
    }
}

fn section<'a>(bytes: &mut &'a [u8]) -> Option<&'a [u8]> {
    let length = usize::try_from(decode_varint(bytes).ok()?).ok()?;
    let (section, rest) = bytes.split_at_checked(length)?;
    *bytes = rest;
    Some(section)
}
