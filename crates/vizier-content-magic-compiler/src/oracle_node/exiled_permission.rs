//! A permission that cards in exile gain: "it has 'You may cast this card
//! from exile as long as ...'" (rules 113.6 and 611.2b). A card in exile has
//! no controller, so "you" in that ability is its owner (rule 109.5). The
//! permission is a grant to that player, and the engine asks its condition
//! each time it reads the grant.
//!
//! Work: one visit of the ability.

#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::{move_results, play_grant, players, zone_groups};

const GAP: &str = "a gained permission for cards that another player may own";

/// Note an exile of cards from the top of the ability controller's library.
pub(super) fn note(scope: &mut Scope, result: u32, operation: &ir::Operation) {
    if let ir::Operation::Move {
        objects,
        destination: ir::MovementDestination::Exile { .. },
        ..
    } = operation
        && super::card_sets::own_library_top(objects)
    {
        scope.own_top_exiles.insert(result);
    }
}

/// The permission that the effect gives, and its condition.
fn read(effects: &[ir::Operand]) -> Option<(&ir::PlayerRule, &ir::Condition)> {
    let [
        ir::Operand::Term {
            family,
            form,
            operands,
        },
    ] = effects
    else {
        return None;
    };
    let [ir::Operand::Ability(ability)] = operands.as_slice() else {
        return None;
    };
    if family != "ExiledCardEffect" || form != "AddAbility" {
        return None;
    }
    let ir::Ability::Scoped {
        ability,
        condition: Some(condition),
        zones,
    } = ability.as_ref()
    else {
        return None;
    };
    if !matches!(zones.as_slice(), [ir::EventZone::Exile]) {
        return None;
    }
    let ir::Ability::Static {
        affected: ir::EffectSubjects::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
        changes,
        ..
    } = ability.as_ref()
    else {
        return None;
    };
    let [ir::Change::PlayerRule(rule)] = changes.as_slice() else {
        return None;
    };
    // "You may cast this card from exile", with no other term.
    let ir::PlayerRule::PlayPermission {
        cards: ir::ObjectSet::One(ir::ObjectRef::Source),
        origins,
        action: ir::CardPlayAction::CastSpell,
        filter: ir::ObjectFilter::Any,
        terms: None,
        cast_effects: None,
        counter_payment: None,
    } = rule
    else {
        return None;
    };
    matches!(origins.0.as_slice(), [ir::EventZone::Exile]).then_some((rule, condition))
}

/// Grant the permission to each card of the set. `None` is another effect.
pub(super) fn effect_on(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    subject: &ir::EffectSubject,
    effects: &[ir::Operand],
) -> Option<Lowered<()>> {
    let (rule, condition) = read(effects)?;
    let ir::EffectSubject::Objects(objects) = subject else {
        return None;
    };
    let moved = play_grant::narrowed(objects).map_or(objects, |(set, ..)| set);
    let own = play_grant::moved_by(moved)
        .or_else(|| move_results::arrival_source(moved).map(|(result, _)| result))
        .is_some_and(|result| scope.own_top_exiles.contains(&result));
    if !own {
        return Some(Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine(GAP),
        )));
    }
    Some(grant(lowering, scope, rule, condition, objects))
}

fn grant(
    lowering: &mut Lowering,
    scope: &mut Scope,
    rule: &ir::PlayerRule,
    condition: &ir::Condition,
    objects: &ir::ObjectSet,
) -> Lowered<()> {
    let (cards, _) = lowering
        .field("subject", |lowering| {
            zone_groups::lower_objects(lowering, scope, objects)
        })?
        .into_set(scope);
    let player = players::lower_player(lowering, scope, &ir::PlayerRef::AbilityController)?;
    play_grant::gained(lowering, scope, rule, condition, (cards, player))
}
