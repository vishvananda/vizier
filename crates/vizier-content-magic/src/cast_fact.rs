//! One typed fact about how an object was cast (CR 400.7d, 601.2).
//!
//! The same value is an intervening condition of an entry trigger and the
//! operand of a resolving spell's Boolean query. A fact is fixed as the
//! spell is cast, so every check of it gives the same answer (CR 603.4).
#![forbid(clippy::wildcard_enum_match_arm)]

/// Whose private zone the spell was cast from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CastOriginOwner {
    Any,
    /// The controller of the ability that reads the fact.
    Controller,
    /// The player who cast the spell.
    Caster,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CastOrigin {
    Anywhere,
    Hand(CastOriginOwner),
    Graveyard(CastOriginOwner),
    Exile,
}

/// A zone that an object comes from on its way onto the battlefield, and
/// that a spell can be cast from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArrivalZone {
    Graveyard,
    Library,
}

/// Costs that have no older dedicated trigger condition on every reader.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CastCostKind {
    Surge,
    Sneak,
    Spectacle,
    Emerge,
    Madness,
    Mayhem,
    /// The optional additional cost that the card prints (CR 601.2b).
    Additional,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CastFact {
    /// The object was cast from `origin`. `by_controller` also requires the
    /// reading ability's controller to be the caster.
    Cast {
        origin: CastOrigin,
        by_controller: bool,
    },
    CostPaid(CastCostKind),
    Bargained,
    /// The spell was a foretold card cast for its foretell cost (CR 702.143).
    Foretold,
    /// The condition that the card reads "as you cast this spell" held when
    /// the casting was completed (CR 601.2i).
    HeldAsCast,
    /// The optional additional cost was paid, or the condition that the card
    /// keeps held as the spell was cast. A copy keeps only the payment.
    HeldOrPaid,
    /// The permanent entered from `zone`, or it was cast from `zone`. `own`
    /// requires a zone of the reading ability's controller. `by_controller`
    /// also requires that controller as the caster.
    Arrived {
        zone: ArrivalZone,
        own: bool,
        by_controller: bool,
    },
    /// Mana was spent to cast the spell that became the permanent (rule
    /// 601.2h). Only the observer of an entry knows it.
    ManaPaid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CastTest {
    pub fact: CastFact,
    pub negated: bool,
}

const ORIGINS: [CastOrigin; 8] = [
    CastOrigin::Anywhere,
    CastOrigin::Hand(CastOriginOwner::Any),
    CastOrigin::Hand(CastOriginOwner::Controller),
    CastOrigin::Hand(CastOriginOwner::Caster),
    CastOrigin::Graveyard(CastOriginOwner::Any),
    CastOrigin::Graveyard(CastOriginOwner::Controller),
    CastOrigin::Graveyard(CastOriginOwner::Caster),
    CastOrigin::Exile,
];

impl CastOrigin {
    fn number(self) -> u16 {
        match self {
            Self::Anywhere => 0,
            Self::Hand(CastOriginOwner::Any) => 1,
            Self::Hand(CastOriginOwner::Controller) => 2,
            Self::Hand(CastOriginOwner::Caster) => 3,
            Self::Graveyard(CastOriginOwner::Any) => 4,
            Self::Graveyard(CastOriginOwner::Controller) => 5,
            Self::Graveyard(CastOriginOwner::Caster) => 6,
            Self::Exile => 7,
        }
    }
}

impl CastTest {
    /// Stable catalog, hash and program operand code.
    #[must_use]
    pub fn code(self) -> u16 {
        let fact = match self.fact {
            CastFact::Cast {
                origin,
                by_controller,
            } => origin.number() * 2 + u16::from(by_controller),
            CastFact::CostPaid(CastCostKind::Surge) => 16,
            CastFact::CostPaid(CastCostKind::Sneak) => 17,
            CastFact::CostPaid(CastCostKind::Spectacle) => 18,
            CastFact::CostPaid(CastCostKind::Emerge) => 19,
            CastFact::CostPaid(CastCostKind::Madness) => 20,
            CastFact::Bargained => 21,
            CastFact::Foretold => 22,
            CastFact::CostPaid(CastCostKind::Mayhem) => 23,
            CastFact::CostPaid(CastCostKind::Additional) => 24,
            CastFact::HeldAsCast => 33,
            CastFact::HeldOrPaid => 34,
            CastFact::ManaPaid => 35,
            CastFact::Arrived {
                zone,
                own,
                by_controller,
            } => {
                let zone = match zone {
                    ArrivalZone::Graveyard => 0,
                    ArrivalZone::Library => 1,
                };
                25 + zone * 4 + u16::from(own) * 2 + u16::from(by_controller)
            }
        };
        fact * 2 + u16::from(self.negated)
    }

    /// Unknown codes are refused.
    #[must_use]
    pub fn from_code(code: u16) -> Option<Self> {
        let number = code / 2;
        let fact = match number {
            0..=15 => CastFact::Cast {
                origin: *ORIGINS.get(usize::from(number / 2))?,
                by_controller: number % 2 == 1,
            },
            16 => CastFact::CostPaid(CastCostKind::Surge),
            17 => CastFact::CostPaid(CastCostKind::Sneak),
            18 => CastFact::CostPaid(CastCostKind::Spectacle),
            19 => CastFact::CostPaid(CastCostKind::Emerge),
            20 => CastFact::CostPaid(CastCostKind::Madness),
            21 => CastFact::Bargained,
            22 => CastFact::Foretold,
            23 => CastFact::CostPaid(CastCostKind::Mayhem),
            24 => CastFact::CostPaid(CastCostKind::Additional),
            25..=32 => CastFact::Arrived {
                zone: if number < 29 {
                    ArrivalZone::Graveyard
                } else {
                    ArrivalZone::Library
                },
                own: (number - 25) % 4 >= 2,
                by_controller: (number - 25) % 2 == 1,
            },
            33 => CastFact::HeldAsCast,
            34 => CastFact::HeldOrPaid,
            35 => CastFact::ManaPaid,
            _ => return None,
        };
        Some(Self {
            fact,
            negated: code % 2 == 1,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_code_roundtrips_and_unknown_codes_are_refused() {
        for code in 0..72 {
            assert_eq!(CastTest::from_code(code).map(CastTest::code), Some(code));
        }
        assert_eq!(CastTest::from_code(72), None);
        assert_eq!(CastTest::from_code(u16::MAX), None);
    }
}
