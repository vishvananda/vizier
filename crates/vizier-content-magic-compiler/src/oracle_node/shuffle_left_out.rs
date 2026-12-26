//! "Then shuffle and put that card on top", "shuffle the chosen cards": a
//! shuffle that leaves cards of a search where they are, so that a later
//! instruction moves them (rules 701.24a and 701.24c).
//!
//! Work: a constant number of operations.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::ActionKind;

use super::bindings::Scope;
use super::context::{Lowered, Lowering};
use super::{card_sets, objects, operation, players};

/// `None` when no search of one library of this program holds the cards
/// that stay out.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    players: &ir::PlayerSet,
    excluding: Option<&ir::ObjectSet>,
) -> Option<Lowered<()>> {
    let excluding = excluding?;
    let chosen = matches!(
        excluding,
        ir::ObjectSet::Selected(_) | ir::ObjectSet::Unselected(_)
    );
    if !chosen || !card_sets::searched_one_library(scope) {
        return None;
    }
    Some(shuffle(lowering, scope, players, excluding))
}

fn shuffle(
    lowering: &mut Lowering,
    scope: &mut Scope,
    players: &ir::PlayerSet,
    excluding: &ir::ObjectSet,
) -> Lowered<()> {
    let owner = lowering.field("players", |lowering| {
        players::lower_single_player(lowering, scope, players)
    })?;
    let (cards, maximum) = lowering
        .field("excluding", |lowering| {
            objects::lower_objects(lowering, scope, excluding)
        })?
        .into_set(scope);
    operation::apply(
        scope,
        ActionKind::ShuffleLibrary,
        vec![owner, cards],
        maximum,
    );
    Ok(())
}
