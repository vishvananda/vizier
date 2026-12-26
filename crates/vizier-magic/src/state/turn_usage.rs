//! Shared count operations over Magic's unchanged player usage fields.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{PlayerTurnUsage, TurnId};
use vizier_core::{CheckedI64, NumericOverflow};
use vizier_engine::usage::UsageAccess;

#[derive(Clone, Copy)]
pub(crate) enum TurnUsageKind {
    LandPlay,
    Draw,
    SpellCast,
    NonhandSpellCast,
    AttackDeclaration,
}
impl PlayerTurnUsage {
    pub(crate) fn record(
        &mut self,
        kind: TurnUsageKind,
        amount: CheckedI64,
    ) -> Result<(), NumericOverflow> {
        vizier_engine::usage::record(self, kind, amount)
    }
    pub(crate) fn reset(&mut self, turn: TurnId) {
        self.turn = turn;
        self.qualified_spells_cast.fill(CheckedI64::ZERO);
        self.drew_in_draw_step = false;
        self.would_draw = false;
        vizier_engine::usage::reset(
            self,
            [
                TurnUsageKind::LandPlay,
                TurnUsageKind::Draw,
                TurnUsageKind::SpellCast,
                TurnUsageKind::NonhandSpellCast,
                TurnUsageKind::AttackDeclaration,
            ],
        );
    }
    fn count_mut(&mut self, kind: TurnUsageKind) -> &mut CheckedI64 {
        match kind {
            TurnUsageKind::LandPlay => &mut self.lands_played,
            TurnUsageKind::Draw => &mut self.cards_drawn,
            TurnUsageKind::SpellCast => &mut self.spells_cast,
            TurnUsageKind::NonhandSpellCast => &mut self.nonhand_spells_cast,
            TurnUsageKind::AttackDeclaration => &mut self.attacks_declared,
        }
    }
}
impl UsageAccess<TurnUsageKind> for PlayerTurnUsage {
    type Error = NumericOverflow;
    fn count(&self, kind: TurnUsageKind) -> CheckedI64 {
        match kind {
            TurnUsageKind::LandPlay => self.lands_played,
            TurnUsageKind::Draw => self.cards_drawn,
            TurnUsageKind::SpellCast => self.spells_cast,
            TurnUsageKind::NonhandSpellCast => self.nonhand_spells_cast,
            TurnUsageKind::AttackDeclaration => self.attacks_declared,
        }
    }
    fn set_count(&mut self, kind: TurnUsageKind, count: CheckedI64) -> Result<(), NumericOverflow> {
        *self.count_mut(kind) = count;
        Ok(())
    }
    fn clear_count(&mut self, kind: TurnUsageKind) {
        *self.count_mut(kind) = CheckedI64::ZERO;
    }
    fn overflow() -> NumericOverflow {
        NumericOverflow
    }
}

pub(super) fn hash_qualified_casts(
    hash: &mut impl super::hash_key::StateHasher,
    counts: &[CheckedI64; vizier_content_magic::SpellCastQualifier::ALL.len()],
) {
    for qualifier in vizier_content_magic::SpellCastQualifier::ALL {
        let count = counts[qualifier.index()];
        if count != CheckedI64::ZERO {
            hash.bytes(b"vizier.player.qualified-spell-casts.v1");
            hash.tag(qualifier.tag());
            hash.i64(count.get());
        }
    }
}

/// A state without the fact hashes as before.
pub(super) fn hash_draw_step(hash: &mut impl super::hash_key::StateHasher, drew: bool) {
    if drew {
        hash.bytes(b"vizier.player.drew-in-draw-step.v1");
    }
}

/// A state without the fact hashes as before.
pub(super) fn hash_would_draw(hash: &mut impl super::hash_key::StateHasher, would: bool) {
    if would {
        hash.bytes(b"vizier.player.would-draw.v1");
    }
}
