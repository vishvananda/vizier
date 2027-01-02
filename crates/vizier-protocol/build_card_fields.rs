//! Generates the table of player-view fields that can name a card, a face or
//! an ability. The table comes from the schema, so a new field cannot be
//! missed. A field that is listed without need only adds a card to the answer.
use std::collections::BTreeMap;
use std::fmt::Write as _;

use prost_types::field_descriptor_proto::{Label, Type};
use prost_types::{DescriptorProto, FieldDescriptorProto, FileDescriptorSet};

const VIEW: &str = ".vizier.recipient.v1.PlayerView";
/// The recipient facts of a view. Each family has its own encoding, and the
/// header names the families in order.
const FAMILIES: (&str, &str) = (".vizier.recipient.v1.RecipientCheckpoint", "families");
const FAMILY_MESSAGES: [&str; 3] = [
    ".vizier.recipient.v1.KnowledgeCheckpoint",
    ".vizier.recipient.v1.ReferenceGraph",
    ".vizier.recipient.v1.HiddenRights",
];
/// Fields that hold another encoded message.
const NESTED: [(&str, &str, &str); 4] = [
    (VIEW, "history", DELIVERY),
    (
        DELIVERY,
        "bootstrap",
        ".vizier.recipient.v1.HistoryCheckpoint",
    ),
    (DELIVERY, "committed", BATCH),
    (DELIVERY, "pending", BATCH),
];
const DELIVERY: &str = ".vizier.recipient.v1.HistoryViewDelivery";
const BATCH: &str = ".vizier.recipient.v1.HistoryBatchDelivery";

/// The source of `FAMILIES` and `MESSAGES`. Message 0 is the player view.
pub fn table(set: &FileDescriptorSet) -> String {
    let mut messages = BTreeMap::new();
    for file in &set.file {
        let scope = format!(".{}", file.package());
        for message in &file.message_type {
            collect(&scope, message, &mut messages);
        }
    }
    let mut order = vec![VIEW.to_owned()];
    order.extend(FAMILY_MESSAGES.map(str::to_owned));
    let mut rows = String::new();
    let mut next = 0;
    while let Some(name) = order.get(next).cloned() {
        next += 1;
        let message = messages
            .get(&name)
            .unwrap_or_else(|| panic!("the schema has no message {name}"));
        rows.push_str("    &[");
        for field in &message.field {
            if let Some(kind) = kind(&name, field, &mut order) {
                write!(rows, "({}, Field::{kind}), ", field.number()).expect("string");
            }
        }
        rows.push_str("],\n");
    }
    format!("const MESSAGES: &[&[(u32, Field)]] = &[\n{rows}];\n")
}

fn collect<'a>(
    scope: &str,
    message: &'a DescriptorProto,
    messages: &mut BTreeMap<String, &'a DescriptorProto>,
) {
    let name = format!("{scope}.{}", message.name());
    for nested in &message.nested_type {
        collect(&name, nested, messages);
    }
    messages.insert(name, message);
}

fn kind(message: &str, field: &FieldDescriptorProto, order: &mut Vec<String>) -> Option<String> {
    let name = field.name();
    if (message, name) == FAMILIES {
        return Some("Families".to_owned());
    }
    let nested = NESTED
        .iter()
        .find(|(parent, member, _)| (*parent, *member) == (message, name))
        .map(|(_, _, target)| *target);
    let message_type = (field.r#type() == Type::Message).then(|| field.type_name());
    if let Some(target) = nested.or(message_type) {
        let index = order.iter().position(|known| known == target);
        let index = index.unwrap_or_else(|| {
            order.push(target.to_owned());
            order.len() - 1
        });
        return Some(format!("Message({index})"));
    }
    if field.r#type() != Type::Uint32 {
        return None;
    }
    let row = match message {
        ".vizier.mtg.v2.CardDefinitionId" => "Card",
        ".vizier.mtg.v2.FaceDefinitionId" => "Face",
        ".vizier.mtg.v2.AbilityDefinitionId" => "Ability",
        _ if name.contains("token") || name.ends_with("_rule") || name.ends_with("_ordinal") => {
            return None;
        }
        _ if name.contains("ability") => "Ability",
        _ if name.contains("definition") => "Card",
        _ if name.contains("face") => "Face",
        _ => return None,
    };
    // A singular zero leaves no bytes, and zero is a valid ID.
    let unwritten =
        field.label() != Label::Repeated && !field.proto3_optional() && field.oneof_index.is_none();
    Some(format!("{row} {{ unwritten: {unwritten} }}"))
}
