//! The condition of a permission that a resolution grants, as a term of its
//! window: "During any turn you attacked with a Rogue, you may cast that
//! card" and "you may play it if you control a Kavu". The engine asks it each
//! time the permission is read, so only the forms that it can ask then are
//! read here.
//!
//! Work: one visit of the condition and of its filter.

#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_rules::{
    HistoryEvent, HistoryMoveQuery, HistoryReduction, MAXIMUM_WINDOW_ATTACKERS, ObjectPredicate,
    PlayWindow,
};

use super::bindings::Scope;
use super::context::{Lowered, Lowering};
use super::filter;
use crate::gather::Gather as _;

pub(super) const GAP: &str = "condition of a permission";

/// The window, the predicate that its question reads and the subtype words
/// that the predicate names by position.
pub(super) struct GatedWindow {
    pub window: PlayWindow,
    pub predicate: Option<ObjectPredicate>,
    pub words: Vec<String>,
}

/// `None` is a condition that no window states.
pub(super) fn read(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
) -> Lowered<Option<GatedWindow>> {
    if attacked_with_source(condition) {
        return Ok(Some(GatedWindow {
            window: PlayWindow::AttackedWithSource,
            predicate: None,
            words: Vec::new(),
        }));
    }
    let ir::Condition::Compare { left, test } = condition else {
        return Ok(None);
    };
    // "You put a lore counter on this Saga" this turn.
    if super::counters_put::read(condition, |object| matches!(object, ir::ObjectRef::Source))
        .is_some_and(|puts| puts.own_lore())
    {
        return Ok(Some(GatedWindow {
            window: PlayWindow::LoreOnSource,
            predicate: None,
            words: Vec::new(),
        }));
    }
    if cast_a_spell(left, test) {
        return Ok(Some(GatedWindow {
            window: PlayWindow::CastSpell,
            predicate: None,
            words: Vec::new(),
        }));
    }
    let ir::NumberTest::Compare {
        comparison: ir::Comparison::GreaterOrEqual,
        value: ir::Expr::Constant(least),
    } = test
    else {
        return Ok(None);
    };
    if let ir::Expr::CountObjects(objects) = left
        && *least == 1
        && let Some(stated) = controlled(objects)
    {
        return Ok(
            predicate(lowering, scope, stated)?.map(|(predicate, words)| GatedWindow {
                window: PlayWindow::Controls,
                predicate: Some(predicate),
                words,
            }),
        );
    }
    let Some(count) = u8::try_from(*least)
        .ok()
        .filter(|count| (1..=MAXIMUM_WINDOW_ATTACKERS).contains(count))
    else {
        return Ok(None);
    };
    let Some(rest) = attackers(left) else {
        return Ok(None);
    };
    let window = PlayWindow::Attacked(count);
    if rest.is_empty() {
        return Ok(Some(GatedWindow {
            window,
            predicate: None,
            words: Vec::new(),
        }));
    }
    let stated = ir::ObjectFilter::AllOf(rest);
    let Some((predicate, words)) = predicate(lowering, scope, &stated)? else {
        return Ok(None);
    };
    let attacks = HistoryMoveQuery {
        event: HistoryEvent::Attack,
        reduction: HistoryReduction::Count,
    };
    Ok(attacks.answers(&predicate).then_some(GatedWindow {
        window,
        predicate: Some(predicate),
        words,
    }))
}

/// "You've cast another spell this turn." The card in exile is not cast, so
/// each spell that its owner cast is another one.
fn cast_a_spell(counted: &ir::Expr, test: &ir::NumberTest) -> bool {
    let ir::Expr::EventHistory {
        event,
        window: ir::HistoryWindow::ThisTurn,
        measure: ir::HistoryMeasure::Occurrences,
    } = counted
    else {
        return false;
    };
    let ir::EventSpec::Spell {
        event: ir::SpellEvent::Cast,
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        spells,
    } = event.as_ref()
    else {
        return false;
    };
    let another = matches!(
        spells,
        ir::ObjectFilter::Not(named)
            if matches!(named.as_ref(), ir::ObjectFilter::SameObject(ir::ObjectRef::Source))
    );
    another
        && matches!(
            test,
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(1),
            }
        )
}

/// "You attacked with this creature this turn."
fn attacked_with_source(condition: &ir::Condition) -> bool {
    let ir::Condition::PlayerDid {
        player: ir::PlayerRef::AbilityController,
        event,
        window: ir::ObjectWindow::ThisTurn,
    } = condition
    else {
        return false;
    };
    matches!(
        event,
        ir::PlayerHistory::AttackedWith(objects)
            if matches!(
                objects.as_ref(),
                ir::ObjectFilter::SameObject(ir::ObjectRef::Source)
            )
    )
}

/// The other words about the creatures that the ability controller attacked
/// with this turn. Each attacker is a creature, so those words are left out.
fn attackers(counted: &ir::Expr) -> Option<Vec<ir::ObjectFilter>> {
    let ir::Expr::EventHistory {
        event,
        window: ir::HistoryWindow::ThisTurn,
        measure: ir::HistoryMeasure::Occurrences,
    } = counted
    else {
        return None;
    };
    let ir::EventSpec::Object {
        event: ir::ObjectEvent::Attacks,
        objects: ir::ObjectFilter::AllOf(members),
    } = event.as_ref()
    else {
        return None;
    };
    let yours = |member: &ir::ObjectFilter| {
        matches!(
            member,
            ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        )
    };
    if !members.iter().any(yours) {
        return None;
    }
    Some(
        members
            .iter()
            .filter(|member| {
                !yours(member) && !matches!(member, ir::ObjectFilter::CardType(CardType::Creature))
            })
            .cloned()
            .gather(),
    )
}

/// The permanents that the ability controller controls: "a Kavu you control".
fn controlled(objects: &ir::ObjectSet) -> Option<&ir::ObjectFilter> {
    let ir::ObjectSet::Zone {
        scope,
        kind: ir::ObjectKind::Permanent,
        filter,
    } = objects
    else {
        return None;
    };
    let ir::ZoneScope::Players {
        zone: ir::EventZone::Battlefield,
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
    } = scope
    else {
        return None;
    };
    Some(filter)
}

/// A predicate that needs no operand but its subtype words, which the
/// permission keeps in the program.
fn predicate(
    lowering: &mut Lowering,
    scope: &mut Scope,
    stated: &ir::ObjectFilter,
) -> Lowered<Option<(ObjectPredicate, Vec<String>)>> {
    let lowered = lowering.field("condition", |lowering| {
        filter::lower_reading(lowering, scope, filter::Reads::default(), stated)
    })?;
    let words: Option<Vec<String>> = lowered
        .inputs
        .iter()
        .map(|input| {
            if let filter::Input::Subtype(word) = input {
                Some(word.clone())
            } else {
                None
            }
        })
        .collect();
    Ok(match (lowered.predicate, words, lowered.zone) {
        (Some(predicate), Some(words), None) => Some((predicate, words)),
        _ => None,
    })
}
