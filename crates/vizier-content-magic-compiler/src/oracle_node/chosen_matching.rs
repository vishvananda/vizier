//! A filter over the chosen, found or noted objects that the registers of a
//! resolution hold ("the creature cards chosen this way"). No zone is read
//! again. Work: one test for each held object.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::objects::{self, Objects};
use super::{card_choice, filter};
use oracle_ir_grammar::model::ir;

/// What the registers of a chosen pool hold.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Held {
    /// Every part was chosen on the battlefield or among created tokens.
    Permanents,
    /// Some part can hold a card outside the battlefield.
    Cards,
}

/// What `pool` holds when every object of it comes from a chosen set.
fn held(scope: &Scope, pool: &ir::ObjectSet) -> Option<Held> {
    let of = |result: u32| {
        scope.selections.contains_key(&result).then(|| {
            if scope.chosen_results.contains(&result) {
                Held::Permanents
            } else {
                Held::Cards
            }
        })
    };
    if let ir::ObjectSet::Selected(result) | ir::ObjectSet::Recorded(result) = pool {
        return of(result.0);
    }
    if let ir::ObjectSet::Unselected(result) = pool {
        let offered =
            scope.offered.contains_key(&result.0) || scope.searched_domains.contains_key(&result.0);
        return offered.then(|| of(result.0)).flatten();
    }
    if let ir::ObjectSet::Matching { objects, .. } = pool {
        return held(scope, objects);
    }
    if let ir::ObjectSet::Union(parts) = pool {
        let mut all = Held::Permanents;
        for part in parts {
            if held(scope, part)? == Held::Cards {
                all = Held::Cards;
            }
        }
        return (!parts.is_empty()).then_some(all);
    }
    None
}

/// The members of a chosen pool that the filter describes, or `None` when
/// the pool does not come from chosen sets.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
) -> Option<Lowered<Objects>> {
    let ir::ObjectSet::Matching {
        objects: pool,
        filter: printed,
    } = objects
    else {
        return None;
    };
    let held = held(scope, pool)?;
    Some(narrow(lowering, scope, pool, printed, held))
}

fn narrow(
    lowering: &mut Lowering,
    scope: &mut Scope,
    pool: &ir::ObjectSet,
    printed: &ir::ObjectFilter,
    held: Held,
) -> Lowered<Objects> {
    let (set, maximum) = match lowering.field("objects", |lowering| {
        objects::lower_objects(lowering, scope, pool)
    })? {
        Objects::Set(set, maximum) => (set, maximum),
        Objects::One(_) => {
            return Err(lowering.refuse(
                "ObjectSet",
                pool,
                NodeCapability::Engine("filter over one chosen object"),
            ));
        }
    };
    let test = lowering.field("filter", |lowering| match held {
        Held::Permanents => filter::lower_performed(lowering, scope, printed),
        // Only the facts that a card has in every zone.
        Held::Cards => card_choice::card_filter(lowering, scope, printed),
    })?;
    if test.zone.is_some() {
        return Err(lowering.refuse(
            "ObjectFilter",
            printed,
            NodeCapability::Engine("zone test on a chosen set"),
        ));
    }
    let out = objects::select_matching(lowering, scope, set, maximum, test)?;
    Ok(Objects::Set(out, maximum))
}
