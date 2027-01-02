//! Nontargeting choices from finite, already evaluated domains.
use crate::{
    ActionContract, ActionSuspension, ActionVisibility, Capability, CaptureKind, CaptureSpec,
    ProgramKind, RegionKind, ValueType,
};
pub const SELECTED_OBJECTS_CAPTURE: u16 = 65_523;
/// An instruction of the program writes its result under a tag from here on.
pub const FIRST_RESULT_CAPTURE: u16 = 65_500;
/// The number of times that a resolution went back to repeat its process.
pub const REPEAT_COUNT_CAPTURE: u16 = 65_509;
/// The computed multiplicity of a proliferate instruction, including replacements.
pub const PROLIFERATE_TOTAL_CAPTURE: u16 = 65_350;

/// How many cards a private search must find and whether its answer carries order.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct LibrarySelectionPolicy {
    pub require_count: bool,
    pub ordered: bool,
}
/// The number of committed sacrifice transitions from a batch.
pub const PERFORMED_SACRIFICES_CAPTURE: u16 = 65_522;
/// The permanents that the latest batch sacrificed, as they last existed
/// (rule 608.2h).
pub const SACRIFICED_OBJECTS_CAPTURE: u16 = 65_515;
/// The number of cards that effects of this resolution discarded.
pub const DISCARDED_COUNT_CAPTURE: u16 = 65_518;
/// The discarded cards that are now in a public zone (rule 701.9c).
pub const DISCARDED_CARDS_CAPTURE: u16 = 65_517;
/// The numbers a reflexive trigger takes from its creator, one tag each in the
/// order of its number parameters (rule 608.2h).
pub const REFLEXIVE_VALUE_CAPTURE_BASE: u16 = 65_510;
pub const REFLEXIVE_VALUE_CAPTURES: u16 = 4;
/// The object of the creator's event that a reflexive trigger reads, which its
/// first object parameter takes (rules 603.12 and 608.2h).
pub const REFLEXIVE_OBJECT_CAPTURE: u16 = 65_485;
/// The player of the creator's event that a reflexive trigger reads (rules
/// 603.12 and 608.2h).
pub const REFLEXIVE_PLAYER_CAPTURE: u16 = 65_474;
/// The players that the visits of a loop named, in the order of the visits.
/// A capture of one player adds that player.
pub const GATHERED_PLAYERS_CAPTURE: u16 = 65_470;
/// Public creature type answers in visit order (rules 101.4 and 608.2d).
/// Each visit appends a subtype. A subtype predicate reads their union.
pub const GATHERED_CREATURE_TYPES_CAPTURE: u16 = 65_439;
/// One public color per player in visit order, including duplicate colors.
pub const GATHERED_COLORS_CAPTURE: u16 = 65_456;
/// The objects that the visits of a loop named, in the order of the visits.
/// A capture of a set adds its objects.
pub const GATHERED_OBJECTS_CAPTURE: u16 = 65_471;
/// The cards in hands that the visits of a loop named for one discard.
pub const GATHERED_DISCARDS_CAPTURE: u16 = 65_472;
/// The mana that the payments of any amount have spent, over all visits of a
/// loop. The settlement of such a payment adds to it.
pub const GATHERED_AMOUNT_CAPTURE: u16 = 65_473;
/// The sets of the later steps and loops of one program, which each gather
/// into their own set. A tag holds a set of players or a set of objects.
pub const GATHERED_STEP_CAPTURE: u16 = 65_505;
pub const GATHERED_STEP_CAPTURES: u16 = 4;
/// An amount that a loop keeps for each player: the player, once for each 1
/// of the amount. The visits add to it, and it stays when the process repeats.
pub const TALLIED_PLAYERS_CAPTURE: u16 = 65_436;

/// The pile that the chooser took, and the other one (rule 700.3). The third
/// capture says which pile the chooser saw face down: 1 for the first, 2 for
/// the second.
pub const PILE_CHOSEN_CAPTURE: u16 = 65_450;
pub const PILE_OTHER_CAPTURE: u16 = 65_451;
pub const PILE_FACES_CAPTURE: u16 = 65_452;

/// Running totals of what the committed events of this resolution did, after
/// replacement and prevention (rules 614.1a and 615.1). A program reads a
/// total before and after one instruction; the difference is what that
/// instruction did (rule 608.2c).
pub const PERFORMED_DAMAGE_CAPTURE: u16 = 65_440;
pub const PERFORMED_LIFE_LOSS_CAPTURE: u16 = 65_441;
pub const PERFORMED_LIFE_GAIN_CAPTURE: u16 = 65_442;
pub const PERFORMED_DRAWS_CAPTURE: u16 = 65_443;
/// The objects that entered the battlefield during this resolution.
pub const PERFORMED_ENTRIES_CAPTURE: u16 = 65_444;

/// The permanents that were dealt damage during this resolution.
pub const PERFORMED_DAMAGED_CAPTURE: u16 = 65_445;

/// The objects that one instruction put a counter on.
pub const PERFORMED_COUNTERED_CAPTURE: u16 = 65_460;

/// The number of counters that were put on permanents during this resolution.
pub const PERFORMED_COUNTERS_PUT_CAPTURE: u16 = 65_461;
/// The number of counters that were removed from permanents, which is the
/// number that a move of counters took with it (rule 122.5).
pub const PERFORMED_COUNTERS_TAKEN_CAPTURE: u16 = 65_462;

/// The players who were dealt damage, and the players who gained life,
/// during this resolution. Each set names a player once.
pub const PERFORMED_DAMAGED_PLAYERS_CAPTURE: u16 = 65_437;
pub const PERFORMED_GAINERS_CAPTURE: u16 = 65_438;

/// The objects that were put into a library, and into a hand.
pub const PERFORMED_LIBRARY_ARRIVALS_CAPTURE: u16 = 65_446;
pub const PERFORMED_HAND_ARRIVALS_CAPTURE: u16 = 65_447;

/// The objects that a zone change of this resolution put into a zone other
/// than a library, as they are there (rule 400.7), and the objects that left
/// their zone, as they last existed there (rule 608.2h).
pub const PERFORMED_ARRIVALS_CAPTURE: u16 = 65_448;
pub const PERFORMED_DEPARTURES_CAPTURE: u16 = 65_449;

/// The same two sets for the zone changes from one zone: the tag of the set
/// is the base plus the position of that zone in `MOVE_ORIGINS`.
pub const PERFORMED_ARRIVALS_FROM_CAPTURE: u16 = 65_420;
pub const PERFORMED_DEPARTURES_FROM_CAPTURE: u16 = 65_425;
/// The departures to one zone, as "exiled this way": what left its zone, as
/// it last existed there, and was put into that zone. The object can have
/// left it again (rule 400.7). The tag is the base plus the position of the
/// zone in `MOVE_ORIGINS`.
pub const PERFORMED_DEPARTURES_TO_CAPTURE: u16 = 65_465;
pub const MOVE_ORIGINS: [RegionKind; 5] = [
    RegionKind::Battlefield,
    RegionKind::Graveyard,
    RegionKind::Exile,
    RegionKind::Hand,
    RegionKind::Library,
];

/// The cards that a zone change of this resolution put into a hand, as they
/// are there: "returned to your hand this way". A move that a replacement
/// sent elsewhere put no card there (rule 614.6).
pub const PERFORMED_HAND_CARDS_CAPTURE: u16 = 65_501;

/// The arrivals that an offered exile keeps for a later instruction. The set
/// is empty until the program's own capture writes it.
pub const OFFERED_ARRIVALS_CAPTURE: u16 = 65_453;

/// Whether a capture is one of the sets of objects that the zone changes of a
/// resolution moved.
#[must_use]
pub const fn performed_move_capture(tag: u16) -> bool {
    matches!(
        tag,
        PERFORMED_ARRIVALS_CAPTURE
            | PERFORMED_DEPARTURES_CAPTURE
            | PERFORMED_HAND_CARDS_CAPTURE
            | 65_420..=65_429
            | 65_465..=65_469
    )
}

/// Whether a capture is one of the running totals of a resolution.
#[must_use]
pub const fn performed_total_capture(tag: u16) -> bool {
    performed_move_capture(tag)
        || matches!(
            tag,
            PERFORMED_DAMAGE_CAPTURE
                | PERFORMED_LIFE_LOSS_CAPTURE
                | PERFORMED_LIFE_GAIN_CAPTURE
                | PERFORMED_DRAWS_CAPTURE
                | PERFORMED_ENTRIES_CAPTURE
                | PERFORMED_DAMAGED_CAPTURE
                | PERFORMED_COUNTERED_CAPTURE
                | PERFORMED_COUNTERS_PUT_CAPTURE
                | PERFORMED_COUNTERS_TAKEN_CAPTURE
                | PERFORMED_DAMAGED_PLAYERS_CAPTURE
                | PERFORMED_GAINERS_CAPTURE
                | PERFORMED_LIBRARY_ARRIVALS_CAPTURE
                | PERFORMED_HAND_ARRIVALS_CAPTURE
        )
}

/// The one object that a delayed trigger takes from its creator, when the
/// program also captures values for other effects. A scheduled program then
/// receives this object and no other capture (rule 603.7c).
pub const SCHEDULED_REFERENCE_CAPTURE: u16 = 65_480;

/// What a created triggered ability keeps of its creator for its body: one
/// object, one player and one number. Its registration takes them by these
/// tags, and the body names each one by role (rule 603.7c).
pub const KEPT_OBJECT_CAPTURE: u16 = 65_213;
pub const KEPT_PLAYER_CAPTURE: u16 = 65_214;
pub const KEPT_NUMBER_CAPTURE: u16 = 65_215;

/// Whether a capture belongs to the creation of a triggered ability alone, so
/// that no other action of the same program receives it (rule 603.7c).
#[must_use]
pub const fn kept_by_created_ability(tag: u16) -> bool {
    matches!(
        tag,
        KEPT_OBJECT_CAPTURE | KEPT_PLAYER_CAPTURE | KEPT_NUMBER_CAPTURE
    )
}

/// The set of objects that a delayed trigger takes from its creator, such as
/// the cards that an earlier move put into exile. The scheduled program
/// receives these objects and no other capture (rule 603.7c).
pub const SCHEDULED_SET_CAPTURE: u16 = 65_479;

/// The player whose next turn opens a schedule. This value travels only
/// until the turn begins, never into the triggered program (rule 603.7e).
pub const SCHEDULED_TURN_PLAYER_CAPTURE: u16 = 65_478;

/// The first tag of the captures that have a meaning of their own. A capture
/// that a program only counts up to take stays below it.
pub const FIRST_RESERVED_CAPTURE: u16 = 65_210;

/// Every named capture of this crate is in the reserved range, and no two of
/// them have the same number.
const _: () = {
    let named = [
        SELECTED_OBJECTS_CAPTURE,
        FIRST_RESULT_CAPTURE,
        REPEAT_COUNT_CAPTURE,
        PROLIFERATE_TOTAL_CAPTURE,
        PERFORMED_SACRIFICES_CAPTURE,
        SACRIFICED_OBJECTS_CAPTURE,
        DISCARDED_COUNT_CAPTURE,
        DISCARDED_CARDS_CAPTURE,
        REFLEXIVE_VALUE_CAPTURE_BASE,
        REFLEXIVE_OBJECT_CAPTURE,
        REFLEXIVE_PLAYER_CAPTURE,
        GATHERED_PLAYERS_CAPTURE,
        GATHERED_CREATURE_TYPES_CAPTURE,
        GATHERED_COLORS_CAPTURE,
        GATHERED_OBJECTS_CAPTURE,
        GATHERED_DISCARDS_CAPTURE,
        GATHERED_AMOUNT_CAPTURE,
        GATHERED_STEP_CAPTURE,
        TALLIED_PLAYERS_CAPTURE,
        PILE_CHOSEN_CAPTURE,
        PILE_OTHER_CAPTURE,
        PILE_FACES_CAPTURE,
        OFFERED_ARRIVALS_CAPTURE,
        PERFORMED_DAMAGE_CAPTURE,
        PERFORMED_LIFE_LOSS_CAPTURE,
        PERFORMED_LIFE_GAIN_CAPTURE,
        PERFORMED_DRAWS_CAPTURE,
        PERFORMED_ENTRIES_CAPTURE,
        PERFORMED_HAND_CARDS_CAPTURE,
        PERFORMED_DAMAGED_CAPTURE,
        PERFORMED_COUNTERED_CAPTURE,
        PERFORMED_COUNTERS_PUT_CAPTURE,
        PERFORMED_COUNTERS_TAKEN_CAPTURE,
        PERFORMED_DAMAGED_PLAYERS_CAPTURE,
        PERFORMED_GAINERS_CAPTURE,
        PERFORMED_LIBRARY_ARRIVALS_CAPTURE,
        PERFORMED_HAND_ARRIVALS_CAPTURE,
        PERFORMED_ARRIVALS_CAPTURE,
        PERFORMED_DEPARTURES_CAPTURE,
        PERFORMED_ARRIVALS_FROM_CAPTURE,
        PERFORMED_DEPARTURES_FROM_CAPTURE,
        PERFORMED_DEPARTURES_TO_CAPTURE,
        SCHEDULED_REFERENCE_CAPTURE,
        SCHEDULED_SET_CAPTURE,
        SCHEDULED_TURN_PLAYER_CAPTURE,
        KEPT_OBJECT_CAPTURE,
        KEPT_PLAYER_CAPTURE,
        KEPT_NUMBER_CAPTURE,
        crate::CLASH_WIN_CAPTURE,
        crate::DISCOVERED_CARD_CAPTURE,
        crate::DISCOVERED_MANA_VALUE_CAPTURE,
        crate::ENTRY_OFFER_CAPTURE,
        crate::CHOSEN_DAMAGE_SOURCE_CAPTURE,
        crate::UNSELECTED_OBJECTS_CAPTURE,
        crate::VOTE_OBJECTS_CAPTURE,
        crate::VOTE_OPTIONS_CAPTURE,
        crate::VOTE_FIRST_VOTERS_CAPTURE,
        crate::VOTE_SECOND_VOTERS_CAPTURE,
        crate::WINNING_BID_CAPTURE,
        crate::WINNING_BIDDER_CAPTURE,
        crate::VOTE_FIRST_COUNT_CAPTURE,
        crate::VOTE_SECOND_COUNT_CAPTURE,
        crate::DAMAGE_SOURCE_CAPTURE,
        crate::CREATED_OBJECTS_CAPTURE,
        crate::DIE_RESULT_CAPTURE,
        crate::DIE_LOW_CAPTURE,
        crate::DIE_ODD_CAPTURE,
        crate::DIE_DIFFERENT_CAPTURE,
        crate::CHOSEN_DIRECTION_CAPTURE,
        crate::DIE_FACE_CAPTURES[0],
        crate::DIE_FACE_CAPTURES[1],
        crate::DIE_FACE_CAPTURES[2],
        crate::DIE_FACE_CAPTURES[3],
        crate::DIE_FACE_CAPTURES[4],
        crate::DIE_FACE_CAPTURES[5],
    ];
    let mut index = 0;
    while index < named.len() {
        assert!(named[index] >= FIRST_RESERVED_CAPTURE);
        let mut other = index + 1;
        while other < named.len() {
            assert!(named[index] != named[other]);
            other += 1;
        }
        index += 1;
    }
};

/// A tag for one more capture of a program that holds `captures`: the one
/// after the greatest, or the lowest free one when that number is in the range
/// of the named captures. Tag 0 stays for
/// the source.
///
/// Work: one visit of each capture for the greatest, then at most one more
/// for each tag that is taken.
#[must_use]
pub fn next_capture_tag(captures: &[crate::CaptureSpec]) -> u16 {
    let next = captures
        .iter()
        .map(|capture| capture.tag)
        .max()
        .map_or(0, |tag| tag.saturating_add(1));
    if next < FIRST_RESERVED_CAPTURE {
        return next;
    }
    (1..FIRST_RESERVED_CAPTURE)
        .find(|tag| captures.iter().all(|capture| capture.tag != *tag))
        .unwrap_or(next)
}
pub(crate) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Player, ValueType::ObjectSet, ValueType::Int],
        required_capabilities: &[Capability::CandidateSelection, Capability::PlayerDecision],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuationWithCaptures(&[CaptureSpec {
            tag: SELECTED_OBJECTS_CAPTURE,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::ObjectSet,
        }]),
        base_work: 1,
        per_item_work: 1,
    }
}

pub(crate) const fn library_search() -> ActionContract {
    ActionContract {
        visibility: ActionVisibility::ControllerPrivate,
        required_capabilities: &[
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::RegionQuery,
        ],
        ..contract()
    }
}

pub(crate) const fn sacrifice() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::ObjectSet],
        required_capabilities: &[Capability::ZoneMoveProposal],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 1,
        per_item_work: 1,
    }
}

pub(crate) const fn simultaneous_sacrifice() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::Player,
            ValueType::Int,
            ValueType::Int,
            ValueType::Int,
        ],
        required_capabilities: &[
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::ZoneMoveProposal,
        ],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 2,
        per_item_work: 4,
    }
}

/// A condition over the whole answer of an object selection (rule 608.2d). A
/// program states it after the required count: the code, a number bound and
/// the groups.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionSetTest {
    /// Each object has a name, and no two share one (rule 201.2b).
    DifferentNames,
    /// No two objects have the same number.
    DifferentNumber(crate::ObjectNumber),
    /// The numbers of the objects add up to the bound at most.
    TotalAtMost(crate::ObjectNumber),
    /// The answer is empty, or its numbers add up to the bound at least.
    EmptyOrTotalAtLeast(crate::ObjectNumber),
    /// Each object stands for its own group. A required selection has an
    /// object of every group that offers one.
    OneForEach,
    /// No two objects have the same controller.
    DifferentControllers,
    /// No two objects have the same owner.
    DifferentOwners,
    /// The answer holds the bound at least, or all candidates if there are
    /// fewer (rule 609.3).
    AtLeast,
}

impl SelectionSetTest {
    #[must_use]
    pub const fn code(self) -> i64 {
        match self {
            Self::DifferentNames => 1,
            Self::DifferentControllers => 2,
            Self::DifferentOwners => 3,
            Self::AtLeast => 4,
            Self::DifferentNumber(number) => 10 + number.tag() as i64,
            Self::TotalAtMost(number) => 20 + number.tag() as i64,
            Self::EmptyOrTotalAtLeast(number) => 40 + number.tag() as i64,
            Self::OneForEach => 30,
        }
    }

    #[must_use]
    pub fn from_code(code: i64) -> Option<Self> {
        let number = |base: i64| {
            u8::try_from(code - base)
                .ok()
                .and_then(crate::ObjectNumber::from_tag)
        };
        match code {
            1 => Some(Self::DifferentNames),
            2 => Some(Self::DifferentControllers),
            3 => Some(Self::DifferentOwners),
            4 => Some(Self::AtLeast),
            11..=19 => number(10).map(Self::DifferentNumber),
            21..=29 => number(20).map(Self::TotalAtMost),
            30 => Some(Self::OneForEach),
            41..=49 => number(40).map(Self::EmptyOrTotalAtLeast),
            _ => None,
        }
    }
}
