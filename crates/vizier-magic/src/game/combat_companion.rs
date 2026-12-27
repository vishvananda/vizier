//! "This creature can't attack unless a black or green creature also attacks"
//! and "can't block unless ... also blocks" (rules 508.1c and 509.1b): what
//! one creature needs of the other creatures of a declaration.
//!
//! Work: the battlefield is read once for each description that a restricted
//! creature has. A creature without such a restriction costs no read.

#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeSet;

use vizier_content_magic::StaticRestriction;
use vizier_core::ObjectId;
use vizier_rules::ProhibitedAct;

use super::MagicEngine;
use crate::state::ZoneKind;

/// The act of a declaration that the creature is restricted in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Declared {
    Attack,
    Block,
}

/// One restriction of one creature: at least `minimum` of the other creatures
/// of the declaration, taken from `among` if the rule describes them.
#[derive(Debug, Clone)]
pub(super) struct Need {
    minimum: usize,
    among: Option<BTreeSet<ObjectId>>,
}

/// The restrictions of `object`; none for most creatures.
pub(super) fn needs(engine: &MagicEngine, object: ObjectId, declared: Declared) -> Vec<Need> {
    let restrictions = engine.static_restrictions(object).unwrap_or_default();
    restrictions
        .iter()
        .filter_map(|restriction| need(engine, object, declared, restriction))
        .collect()
}

/// The need that one restriction of `object` states, if it states one.
pub(super) fn need(
    engine: &MagicEngine,
    object: ObjectId,
    declared: Declared,
    restriction: &StaticRestriction,
) -> Option<Need> {
    let count = |minimum: u16| {
        Some(Need {
            minimum: usize::from(minimum),
            among: None,
        })
    };
    if let StaticRestriction::CantAttackUnlessOtherCreaturesAttack { minimum } = restriction {
        return (declared == Declared::Attack).then(|| count(*minimum))?;
    }
    if let StaticRestriction::CantBlockUnlessOtherCreaturesBlock { minimum } = restriction {
        return (declared == Declared::Block).then(|| count(*minimum))?;
    }
    let StaticRestriction::DescribedBlock {
        act,
        predicate,
        operands,
    } = restriction
    else {
        return None;
    };
    let wanted = match declared {
        Declared::Attack => ProhibitedAct::AttackNeedsCompanion,
        Declared::Block => ProhibitedAct::BlockNeedsCompanion,
    };
    (*act == wanted).then(|| Need {
        minimum: 1,
        among: Some(
            engine
                .objects_in(engine.location(ZoneKind::Battlefield, None))
                .iter()
                .copied()
                .filter(|other| {
                    *other != object
                        && !super::unblockable::allows_other(
                            engine.rules_query(),
                            predicate,
                            operands,
                            *other,
                        )
                })
                .collect(),
        ),
    })
}

/// Whether `others`, the other creatures of the declaration, meet each need.
pub(super) fn met<'a>(needs: &[Need], others: impl Iterator<Item = &'a ObjectId>) -> bool {
    if needs.is_empty() {
        return true;
    }
    let others: Vec<&ObjectId> = others.collect();
    needs.iter().all(|need| {
        others
            .iter()
            .filter(|other| {
                need.among
                    .as_ref()
                    .is_none_or(|among| among.contains(**other))
            })
            .count()
            >= need.minimum
    })
}
