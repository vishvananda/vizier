//! The optional costs that were paid for a spell, and for the permanent that
//! it becomes (rule 400.7d).
//!
//! For each kicker of the card the record says whether that one was paid
//! (rule 702.33f); `kicker_record` owns how many times the spell was kicked.
//!
//! A spell keeps its elections in its casting choices. The permanent that it
//! becomes keeps them in one designation of flags, which leaves with the
//! object. Every reader of these facts reads them here. The work is linear in
//! the designations of one object.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::EngineFault;
use crate::state::{
    CAST_COSTS_DESIGNATION, CastMethod, DesignationOccurrenceId, DesignationState, Duration,
    GameInt, ObjectRole, ObjectState, ProwlCost, RuleTag, RulesSource, SecondKickerPayment,
    SpectacleCost, SpellState, Timestamp, TypedValue, WarpCost,
};

pub(crate) const RULE: RuleTag = RuleTag(400_704);

/// One optional cost that the record keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PaidCost {
    Warp,
    Bargain,
    Spectacle,
    Teamwork,
    /// The first or only kicker that the card prints.
    FirstKicker,
    SecondKicker,
    Escape,
    Surge,
    Sneak,
    Emerge,
    Madness,
    Prowl,
    WebSlinging,
    /// The alternative cost that the card prints (rule 118.9). The election
    /// is the one of surge; a card prints one of the two.
    PrintedAlternative,
}

impl PaidCost {
    const ALL: [Self; 14] = [
        Self::Warp,
        Self::Bargain,
        Self::Spectacle,
        Self::Teamwork,
        Self::FirstKicker,
        Self::SecondKicker,
        Self::Escape,
        Self::Surge,
        Self::Sneak,
        Self::Emerge,
        Self::Madness,
        Self::Prowl,
        Self::WebSlinging,
        Self::PrintedAlternative,
    ];

    const fn flag(self) -> i64 {
        match self {
            Self::Warp => 1,
            Self::Bargain => 2,
            Self::Spectacle => 4,
            Self::Teamwork => 8,
            Self::FirstKicker => 16,
            Self::SecondKicker => 32,
            Self::Escape => 64,
            Self::Surge => 128,
            Self::Sneak => 256,
            Self::Emerge => 512,
            Self::Madness => 1024,
            Self::Prowl => 2048,
            Self::WebSlinging => 4096,
            Self::PrintedAlternative => 8192,
        }
    }

    fn elected(self, spell: &SpellState) -> bool {
        let choices = &spell.choices;
        match self {
            Self::Warp => choices.warped == WarpCost::Paid,
            Self::Bargain => choices.bargained.is_paid(),
            Self::Spectacle => choices.spectacle == SpectacleCost::Paid,
            Self::Teamwork => choices.teamwork_paid.is_paid(),
            Self::FirstKicker => choices.first_kicks() > 0,
            Self::SecondKicker => choices.second_kicker == SecondKickerPayment::Paid,
            Self::Escape => spell.cast_via == CastMethod::Alternative(super::escape::ESCAPE_CAST),
            // A copy of the spell copies the election (rule 707.10).
            Self::Surge | Self::PrintedAlternative => choices.surged.is_paid(),
            Self::Sneak => choices.sneak.is_some(),
            Self::Emerge => choices.emerged.is_paid(),
            Self::Madness => {
                spell.cast_via == CastMethod::Alternative(super::madness::MADNESS_CAST)
            }
            Self::Prowl => choices.prowl == ProwlCost::Paid,
            Self::WebSlinging => choices.web_slinging,
        }
    }
}

/// Whether `flags` is the value of a record that this module makes.
pub(crate) fn valid_record(flags: i64) -> bool {
    let all = PaidCost::ALL.iter().fold(0, |all, cost| all | cost.flag());
    flags > 0 && flags & !all == 0
}

fn flags(object: &ObjectState) -> i64 {
    if let ObjectRole::Spell(spell) = &object.role {
        return PaidCost::ALL
            .into_iter()
            .filter(|cost| cost.elected(spell))
            .fold(0, |flags, cost| flags | cost.flag());
    }
    object
        .designations
        .iter()
        .find_map(|designation| {
            if designation.kind == CAST_COSTS_DESIGNATION
                && let TypedValue::Integer(flags) = designation.value
            {
                Some(flags.get())
            } else {
                None
            }
        })
        .unwrap_or(0)
}

/// Whether `cost` was paid for the spell that `object` is or was. An object
/// that was no spell has no record.
pub(crate) fn paid(object: &ObjectState, cost: PaidCost) -> bool {
    flags(object) & cost.flag() != 0
}

/// The record that the permanent of `spell` enters with.
pub(super) fn entry(
    spell: &ObjectState,
    created_at: Timestamp,
    designations: &mut Vec<DesignationState>,
) -> Result<(), EngineFault> {
    let flags = flags(spell);
    if flags == 0
        || designations
            .iter()
            .any(|designation| designation.kind == CAST_COSTS_DESIGNATION)
    {
        return Ok(());
    }
    let id = designations
        .iter()
        .map(|designation| designation.id.0)
        .max()
        .unwrap_or(0)
        .checked_add(1)
        .ok_or(EngineFault::ProgramEvaluation)?;
    designations.push(DesignationState {
        id: DesignationOccurrenceId(id),
        kind: CAST_COSTS_DESIGNATION,
        slot: 0,
        value: TypedValue::Integer(GameInt::new(flags)),
        source: RulesSource::Rule(RULE),
        created_at,
        duration: Duration::Permanent,
    });
    Ok(())
}
