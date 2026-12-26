//! What a permanent becomes as it enters, by the rule of another one (rules
//! 614.1c and 614.12): "as a Mutant in addition to its other types", "it
//! becomes a 7/7 Dinosaur creature in addition to its other types".
//!
//! The counters of the same ability are a rule of their own.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir::mtg_types::CardType;
use oracle_ir_grammar::model::ir;
use vizier_rules::{
    CountChange, CountEvent, CountPlayers, CountRule, EntryForm, Operation, ValueType,
};

use super::{Stated, described, entry_rule, program, without};
use crate::oracle_node::bindings::Scope;
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability, Refused};
use crate::oracle_node::{NodeAbility, group, group::PartRole, vocabulary};

/// `None` is a body that states no form.
pub(super) fn rules(
    lowering: &mut Lowering,
    objects: &ir::ObjectFilter,
    body: &ir::Program,
) -> Option<Lowered<NodeAbility>> {
    let mut forms = Vec::new();
    let mut counters = Vec::new();
    for instruction in &body.instructions {
        match super::super::modification(instruction)? {
            ir::EventChange::Entry(ir::BattlefieldState::Changes(changes)) => forms.push(changes),
            ir::EventChange::AddCounters { kind, amount } => counters.push((kind, amount)),
            ir::EventChange::SetTapped(_)
            | ir::EventChange::SetController(_)
            | ir::EventChange::PreventDamage(_)
            | ir::EventChange::Cancel
            | ir::EventChange::SetAmount(_)
            | ir::EventChange::RedirectDamage { .. }
            | ir::EventChange::SetDestination(_)
            | ir::EventChange::Entry(_)
            | ir::EventChange::AddMana(_)
            | ir::EventChange::ReplaceMana { .. }
            | ir::EventChange::ReplaceTokens { .. }
            | ir::EventChange::RollExtraDie(_)
            | ir::EventChange::SearchTop(_)
            | ir::EventChange::Repeats(_)
            | ir::EventChange::AddCopy { .. }
            | ir::EventChange::FlipExtraCoin
            | ir::EventChange::DamageAsInfect
            | ir::EventChange::IgnoreCounters(_)
            | ir::EventChange::Then(_)
            | ir::EventChange::ExchangeDieResult { .. }
            | ir::EventChange::LeaveLoyalty(_)
            | ir::EventChange::ReplaceManaChoices(_)
            | ir::EventChange::SetShuffledLibraryDestination(_)
            | ir::EventChange::PhysicalEntry { .. } => return None,
        }
    }
    let [changes] = forms.as_slice() else {
        return None;
    };
    let form = lowering.field("body", |lowering| stated(lowering, body, changes));
    let mut scope = Scope::default();
    let described = lowering.field("event", |lowering| {
        let others = without(objects, |object| matches!(object, ir::ObjectRef::Source));
        described(lowering, &mut scope, &others)
    });
    let ((form, subtype), (predicate, inputs)) = match (form, described) {
        (Ok(form), Ok(described)) => (form, described),
        (Err(refusal), _) | (_, Err(refusal)) => return Some(Err(refusal)),
    };
    // The word is in the program so that the catalog registers the subtype.
    if let Some(word) = subtype {
        let out = scope.emitter.register(ValueType::Subtype);
        scope.emitter.push(Operation::ConstSubtype {
            out,
            value: word.to_owned(),
        });
    }
    let form = program(Stated {
        rule: CountRule {
            event: CountEvent::Entry,
            change: CountChange::Becomes(form),
            effect_only: false,
            by: CountPlayers::Any,
            players: None,
            permanents: true,
            counter: None,
        },
        scope,
        predicate,
        inputs,
        tokens: Vec::new(),
        number: None,
    });
    let mut parts = vec![group::part(form, PartRole::Printed)];
    for (kind, amount) in counters {
        match entry_rule(lowering, objects, kind, amount) {
            Ok(rule) => parts.push(group::part(rule, PartRole::Printed)),
            Err(refusal) => return Some(Err(refusal)),
        }
    }
    if parts.len() == 1 {
        return parts.pop().map(|part| Ok(part.ability));
    }
    Some(Ok(group::printed_parts(parts)))
}

/// The card types, the one creature type and the base numbers that the
/// changes add.
fn stated(
    lowering: &mut Lowering,
    body: &ir::Program,
    changes: &[ir::Change],
) -> Lowered<(EntryForm, Option<&'static str>)> {
    let mut form = EntryForm {
        card_types: 0,
        subtype: 0,
        base: None,
    };
    let mut subtype = None;
    for change in changes {
        if let ir::Change::AddCardType(card_type) = change
            && let Some(bit) = card_type_bit(card_type)
        {
            form.card_types |= bit;
        } else if let ir::Change::Subtypes(ir::SubtypeEdit::Add(types)) = change
            && let [kind] = types.as_slice()
            && subtype.is_none()
        {
            let word = vocabulary::creature_type(lowering, kind)?;
            let tag = vizier_content_magic::characteristic_subtype_tag(word)
                .and_then(|tag| u16::try_from(tag).ok());
            let Some(tag) = tag else {
                return Err(unsupported(lowering, body));
            };
            (subtype, form.subtype) = (Some(word), tag);
        } else if let ir::Change::SetBasePowerToughness {
            power: Some(ir::Expr::Constant(power)),
            toughness: Some(ir::Expr::Constant(toughness)),
        } = change
            && form.base.is_none()
            && let (Ok(power), Ok(toughness)) = (u8::try_from(*power), u8::try_from(*toughness))
        {
            form.base = Some((power, toughness));
        } else {
            return Err(unsupported(lowering, body));
        }
    }
    if form.is_valid() {
        Ok((form, subtype))
    } else {
        Err(unsupported(lowering, body))
    }
}

fn unsupported(lowering: &mut Lowering, body: &ir::Program) -> Refused {
    lowering.refuse(
        "Program",
        body,
        NodeCapability::Engine("no characteristics of an entry rule but added types"),
    )
}

fn card_type_bit(card_type: &CardType) -> Option<u8> {
    let name = match card_type {
        CardType::Artifact => "Artifact",
        CardType::Creature => "Creature",
        CardType::Enchantment => "Enchantment",
        CardType::Land => "Land",
        CardType::Battle
        | CardType::Conspiracy
        | CardType::Dungeon
        | CardType::Instant
        | CardType::Kindred
        | CardType::Phenomenon
        | CardType::Plane
        | CardType::Planeswalker
        | CardType::Scheme
        | CardType::Sorcery
        | CardType::Vanguard
        | CardType::Rank => return None,
    };
    vizier_rules::ENTRY_FORM_CARD_TYPES
        .iter()
        .position(|each| *each == name)
        .and_then(|bit| u8::try_from(bit).ok())
        .map(|bit| 1 << bit)
}
