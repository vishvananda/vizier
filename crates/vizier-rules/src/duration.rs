pub const MAXIMUM_DURATION_CONDITIONS: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DurationKind {
    UntilEndOfTurn,
    UntilEndOfCombat,
    WhileSource,
    WhileSourceRemainsTapped,
    WhileConditions(Vec<DurationCondition>),
    UntilNextTurn {
        player: DurationPlayer,
    },
    UntilNextStep {
        player: DurationPlayer,
        step: DurationStep,
    },
    Permanent,
    /// "During that player's next turn": the effect applies only in that
    /// turn and ends with it (rule 611.2a). The creation captures the player
    /// under this tag.
    DuringNextTurn {
        capture: u16,
    },
    /// Rule 611.2a: the effect ends the first time this happens after the
    /// effect starts.
    UntilOccurrence(DurationEvent),
}

/// What ends a duration that names a later act of any player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DurationEvent {
    /// A player planeswalks (rule 701.31b).
    Planeswalk,
    /// A player casts a creature spell (rule 601.2i).
    CreatureSpellCast,
    /// The card that is the source of the effect, or that the source became in
    /// exile, is cast from exile. An effect of an ability whose cost exiled
    /// its own card ends then (rules 400.7 and 611.2a).
    SourceCardCastFromExile,
    /// A player planeswalks away from a plane (rule 701.31b). A planeswalk
    /// away from a phenomenon alone does not count.
    PlaneswalkAwayFromPlane,
}

impl DurationEvent {
    /// Stable catalog and wire encoding.
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Planeswalk => 1,
            Self::CreatureSpellCast => 2,
            Self::SourceCardCastFromExile => 3,
            Self::PlaneswalkAwayFromPlane => 82,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::Planeswalk),
            2 => Some(Self::CreatureSpellCast),
            3 => Some(Self::SourceCardCastFromExile),
            82 => Some(Self::PlaneswalkAwayFromPlane),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DurationObject {
    Source,
    Affected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DurationPlayer {
    EffectController,
    /// The player whom a permission lets play the cards ("until the end of
    /// their next turn"). Only the creation of a permission resolves it.
    PermittedPlayer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DurationCharacteristic {
    Power,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DurationComparison {
    LessThanOrEqual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DurationCondition {
    ObjectHasCounter {
        object: DurationObject,
        counter: crate::CounterKind,
    },
    ObjectIsTapped {
        object: DurationObject,
    },
    ObjectControlledBy {
        object: DurationObject,
        player: DurationPlayer,
    },
    /// The object is in this state, for example enchanted or equipped.
    ObjectInState {
        object: DurationObject,
        fact: crate::ObjectStateFact,
    },
    CompareCharacteristics {
        left_object: DurationObject,
        left: DurationCharacteristic,
        comparison: DurationComparison,
        right_object: DurationObject,
        right: DurationCharacteristic,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DurationStep {
    Upkeep,
    Cleanup,
    /// The next end step, which can be the one of the current turn.
    End,
    /// The end of the player's next upkeep step.
    UpkeepEnd,
    /// The end of combat on the player's next turn (rule 511.3).
    CombatEnd,
}

impl DurationStep {
    /// Stable wire and semantic operand encoding for an effect deadline.
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Upkeep => 1,
            Self::Cleanup => 2,
            Self::End => 3,
            Self::UpkeepEnd => 4,
            Self::CombatEnd => 5,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::Upkeep),
            2 => Some(Self::Cleanup),
            3 => Some(Self::End),
            4 => Some(Self::UpkeepEnd),
            5 => Some(Self::CombatEnd),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ScheduleBoundaryKind {
    pub step: ScheduleStep,
    pub player: Option<DurationPlayer>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ScheduleStep {
    Upkeep,
    EndOfCombat,
    /// "At this turn's next end of combat": a combat phase belongs to one
    /// turn, so this schedule lapses when its turn ends without another.
    ThisTurnEndOfCombat,
    End,
    Draw,
    Cleanup,
    /// "At the beginning of that turn's end step": the extra turn that the
    /// creating resolution granted. The schedule waits until that turn begins
    /// and lapses with it (rules 500.7 and 603.7b).
    ThatTurnEnd,
    /// "At the beginning of the end step of your next turn": the schedule
    /// waits until a later turn of its controller begins and lapses with it.
    /// A skipped turn never begins (rules 603.7b and 614.10).
    NextTurnEnd,
    /// Wait until the captured player's next turn starts. The turn operand
    /// is separate from the controller and the delayed ability's inputs.
    CapturedPlayerNextTurnEnd,
    /// "At the beginning of your next main phase this turn": the precombat or
    /// a postcombat main phase, whichever begins first (rule 505.1a). The
    /// schedule lapses when its turn ends without another main phase.
    ThisTurnMainPhase,
}

impl ScheduleBoundaryKind {
    #[must_use]
    pub const fn any(step: ScheduleStep) -> Self {
        Self { step, player: None }
    }

    #[must_use]
    pub const fn controller(step: ScheduleStep) -> Self {
        Self {
            step,
            player: Some(DurationPlayer::EffectController),
        }
    }

    /// The next such step of the player that the creator captured for its
    /// schedule, as in "their next upkeep". The registration keeps the player
    /// beside the values of the payload.
    #[must_use]
    pub const fn captured_player(step: ScheduleStep) -> Self {
        Self {
            step,
            player: Some(DurationPlayer::PermittedPlayer),
        }
    }

    /// Stable encodings, independent of Rust layout. Tag 3 has always meant
    /// the effect controller's next draw step, not the next draw of any player.
    #[must_use]
    pub const fn tag(self) -> u8 {
        match (self.step, self.player) {
            (ScheduleStep::Upkeep, Some(DurationPlayer::EffectController)) => 7,
            (ScheduleStep::Upkeep, None) => 8,
            (ScheduleStep::Cleanup, None) => 11,
            (ScheduleStep::Cleanup, Some(DurationPlayer::EffectController)) => 12,
            (ScheduleStep::EndOfCombat, None) => 1,
            (ScheduleStep::End, None) => 2,
            (ScheduleStep::Draw, Some(DurationPlayer::EffectController)) => 3,
            (ScheduleStep::Draw, None) => 4,
            (ScheduleStep::EndOfCombat, Some(DurationPlayer::EffectController)) => 5,
            (ScheduleStep::End, Some(DurationPlayer::EffectController)) => 6,
            (ScheduleStep::ThisTurnEndOfCombat, None) => 9,
            (ScheduleStep::ThisTurnEndOfCombat, Some(DurationPlayer::EffectController)) => 10,
            (ScheduleStep::ThatTurnEnd, None) => 13,
            (ScheduleStep::NextTurnEnd, Some(DurationPlayer::EffectController)) => 33,
            (ScheduleStep::ThisTurnMainPhase, None) => 53,
            (ScheduleStep::ThisTurnMainPhase, Some(DurationPlayer::EffectController)) => 54,
            (ScheduleStep::CapturedPlayerNextTurnEnd, None) => 55,
            (ScheduleStep::Upkeep, Some(DurationPlayer::PermittedPlayer)) => 60,
            (ScheduleStep::End, Some(DurationPlayer::PermittedPlayer)) => 61,
            // No printed schedule waits for another step of one captured
            // player, and a granted turn names no player. No schedule has this
            // tag, so every decoder refuses it.
            (
                ScheduleStep::EndOfCombat
                | ScheduleStep::ThisTurnEndOfCombat
                | ScheduleStep::Draw
                | ScheduleStep::Cleanup
                | ScheduleStep::ThatTurnEnd
                | ScheduleStep::NextTurnEnd
                | ScheduleStep::CapturedPlayerNextTurnEnd
                | ScheduleStep::ThisTurnMainPhase,
                Some(DurationPlayer::PermittedPlayer),
            )
            | (
                ScheduleStep::CapturedPlayerNextTurnEnd | ScheduleStep::ThatTurnEnd,
                Some(DurationPlayer::EffectController),
            )
            | (ScheduleStep::NextTurnEnd, None) => 0,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        Some(match tag {
            7 => Self::controller(ScheduleStep::Upkeep),
            8 => Self::any(ScheduleStep::Upkeep),
            11 => Self::any(ScheduleStep::Cleanup),
            12 => Self::controller(ScheduleStep::Cleanup),
            1 => Self::any(ScheduleStep::EndOfCombat),
            2 => Self::any(ScheduleStep::End),
            3 => Self::controller(ScheduleStep::Draw),
            4 => Self::any(ScheduleStep::Draw),
            5 => Self::controller(ScheduleStep::EndOfCombat),
            6 => Self::controller(ScheduleStep::End),
            9 => Self::any(ScheduleStep::ThisTurnEndOfCombat),
            10 => Self::controller(ScheduleStep::ThisTurnEndOfCombat),
            13 => Self::any(ScheduleStep::ThatTurnEnd),
            33 => Self::controller(ScheduleStep::NextTurnEnd),
            53 => Self::any(ScheduleStep::ThisTurnMainPhase),
            54 => Self::controller(ScheduleStep::ThisTurnMainPhase),
            55 => Self::any(ScheduleStep::CapturedPlayerNextTurnEnd),
            60 => Self::captured_player(ScheduleStep::Upkeep),
            61 => Self::captured_player(ScheduleStep::End),
            _ => return None,
        })
    }
}

#[cfg(test)]
pub(crate) mod cleanup_tests {
    pub(crate) fn cleanup_boundary_tags_roundtrip_without_reusing_existing_tags() {
        use super::{ScheduleBoundaryKind, ScheduleStep};
        for (boundary, tag) in [
            (ScheduleBoundaryKind::any(ScheduleStep::Cleanup), 11),
            (ScheduleBoundaryKind::controller(ScheduleStep::Cleanup), 12),
        ] {
            assert_eq!(boundary.tag(), tag);
            assert_eq!(ScheduleBoundaryKind::from_tag(tag), Some(boundary));
        }
        assert_eq!(
            ScheduleBoundaryKind::from_tag(2),
            Some(ScheduleBoundaryKind::any(ScheduleStep::End))
        );
        assert_eq!(ScheduleBoundaryKind::from_tag(14), None);
    }
}

#[test]
fn the_step_of_a_captured_player_has_its_own_tag() {
    for (step, tag) in [(ScheduleStep::Upkeep, 60), (ScheduleStep::End, 61)] {
        let boundary = ScheduleBoundaryKind::captured_player(step);
        assert_eq!(boundary.tag(), tag);
        assert_eq!(ScheduleBoundaryKind::from_tag(tag), Some(boundary));
        assert_ne!(boundary, ScheduleBoundaryKind::any(step));
        assert_ne!(boundary, ScheduleBoundaryKind::controller(step));
    }
    for step in [ScheduleStep::Draw, ScheduleStep::Cleanup] {
        assert_eq!(ScheduleBoundaryKind::captured_player(step).tag(), 0);
    }
    assert_eq!(ScheduleBoundaryKind::from_tag(62), None);
}

#[test]
fn captured_turn_boundary_has_an_independent_stable_tag() {
    let boundary = ScheduleBoundaryKind::any(ScheduleStep::CapturedPlayerNextTurnEnd);
    assert_eq!(boundary.tag(), 55);
    assert_eq!(ScheduleBoundaryKind::from_tag(55), Some(boundary));
    assert_eq!(ScheduleBoundaryKind::from_tag(255), None);
    assert_eq!(
        ScheduleBoundaryKind::controller(ScheduleStep::CapturedPlayerNextTurnEnd).tag(),
        0
    );
}
