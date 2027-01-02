//! The role that a stored event value has for a resolving program (CR 603.2).
//!
//! An event stores players, objects and numbers with its triggered ability. A
//! program names each one that it reads by role: it captures that parameter
//! with a reserved tag. The engine binds such a parameter to the first stored
//! value of its type. It binds every other parameter of such a program to a
//! fact of the ability itself: "you", its source, or a resolution choice. So
//! no untagged parameter can take a value of the event.
//!
//! The tags only direct the binding. The evaluator does not export them.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::{
    AbilityDefinition, DefinitionCatalog, TargetPredicate, TriggerCapture, TriggerDefinition,
    TriggerEventKind, TriggerSubject,
};
use vizier_rules::{
    CaptureKind, CaptureSpec, Operation, Program, ProgramKind, Register, ValueType,
};

/// Capture tags from 65500 name instruction results. These precede them.
pub const EVENT_PLAYER_CAPTURE: u16 = 65_490;
pub const EVENT_OBJECT_CAPTURE: u16 = 65_491;
pub const EVENT_AMOUNT_CAPTURE: u16 = 65_492;
pub const EVENT_DEALER_CAPTURE: u16 = 65_493;
/// The values that a created ability keeps of its creator (rule 603.7c).
const KEPT_OBJECT_ROLE: u16 = 65_210;
const KEPT_PLAYER_ROLE: u16 = 65_211;
const KEPT_NUMBER_ROLE: u16 = 65_212;

const _: () = assert!(
    EVENT_PLAYER_CAPTURE >= vizier_rules::FIRST_RESERVED_CAPTURE
        && EVENT_OBJECT_CAPTURE >= vizier_rules::FIRST_RESERVED_CAPTURE
        && EVENT_AMOUNT_CAPTURE >= vizier_rules::FIRST_RESERVED_CAPTURE
        && EVENT_DEALER_CAPTURE >= vizier_rules::FIRST_RESERVED_CAPTURE
        && KEPT_OBJECT_ROLE >= vizier_rules::FIRST_RESERVED_CAPTURE
        && KEPT_PLAYER_ROLE >= vizier_rules::FIRST_RESERVED_CAPTURE
        && KEPT_NUMBER_ROLE >= vizier_rules::FIRST_RESERVED_CAPTURE
);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventRole {
    Player,
    /// The object of the event. For watched damage, the damaged permanent.
    Object,
    Amount,
    /// The source of watched damage. It is the first stored object of an
    /// event that stores it for this role (rule 609.7).
    Dealer,
    /// The object that the creator of this created ability kept. It is no
    /// value of the event, and no event supplies it (rule 603.7c).
    KeptObject,
    KeptPlayer,
    KeptNumber,
}

impl EventRole {
    pub const ALL: [Self; 7] = [
        Self::Player,
        Self::Object,
        Self::Amount,
        Self::Dealer,
        Self::KeptObject,
        Self::KeptPlayer,
        Self::KeptNumber,
    ];
    /// The values of the creator, in the order in which a record keeps them.
    pub const KEPT: [Self; 3] = [Self::KeptObject, Self::KeptPlayer, Self::KeptNumber];

    #[must_use]
    pub const fn capture_tag(self) -> u16 {
        match self {
            Self::Player => EVENT_PLAYER_CAPTURE,
            Self::Object => EVENT_OBJECT_CAPTURE,
            Self::Amount => EVENT_AMOUNT_CAPTURE,
            Self::Dealer => EVENT_DEALER_CAPTURE,
            Self::KeptObject => KEPT_OBJECT_ROLE,
            Self::KeptPlayer => KEPT_PLAYER_ROLE,
            Self::KeptNumber => KEPT_NUMBER_ROLE,
        }
    }

    #[must_use]
    pub const fn value_type(self) -> ValueType {
        match self {
            Self::Player | Self::KeptPlayer => ValueType::Player,
            Self::Object | Self::Dealer | Self::KeptObject => ValueType::Object,
            Self::Amount | Self::KeptNumber => ValueType::Int,
        }
    }

    /// Whether `tag` names an event role.
    #[must_use]
    pub fn is_capture_tag(tag: u16) -> bool {
        Self::ALL.iter().any(|role| role.capture_tag() == tag)
    }
}

/// Whether a program of this ability names the value with `role`. The values
/// are stored before the modes are chosen.
#[must_use]
pub fn names_role(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    role: EventRole,
) -> bool {
    ability
        .programs
        .resolution
        .into_iter()
        .chain(
            ability
                .mode_choice
                .iter()
                .flat_map(|choice| choice.modes.iter().map(|mode| mode.program)),
        )
        .filter_map(|id| catalog.program(id))
        .any(|program| event_parameter(program, role).is_some())
}

/// Whether a creator can hand values to this ability with its registration.
fn is_created(ability: &AbilityDefinition) -> bool {
    ability.link.is_some_and(|link| {
        [
            crate::CREATED_WATCH_LINK_ROLE,
            crate::CREATED_NEXT_LINK_ROLE,
            crate::SECOND_CREATED_WATCH_LINK_ROLE,
            crate::SECOND_CREATED_NEXT_LINK_ROLE,
        ]
        .contains(&link.role)
    })
}

/// The parameter of `program` that reads the event value with `role`.
#[must_use]
pub fn event_parameter(program: &Program, role: EventRole) -> Option<Register> {
    let tag = role.capture_tag();
    program
        .captures
        .iter()
        .find(|capture| capture.tag == tag && capture.value_type == role.value_type())?;
    program.operations.iter().find_map(|operation| {
        let Operation::Capture { capture_tag, value } = operation else {
            return None;
        };
        (*capture_tag == tag
            && value.value_type == role.value_type()
            && program.parameters.contains(value))
        .then_some(*value)
    })
}

/// Whether the one value of an event that the program reads is its object,
/// beside no other object. The other parameters are the controller.
#[must_use]
pub fn reads_damaged_only(program: &Program) -> bool {
    let object = event_parameter(program, EventRole::Object);
    object.is_some()
        && program.parameters.iter().all(|parameter| {
            Some(*parameter) == object || parameter.value_type == ValueType::Player
        })
        && program
            .captures
            .iter()
            .all(|capture| capture.tag == EventRole::Object.capture_tag())
}

/// Whether a condition asks only about the one player that the event keeps:
/// "if that player controls a Swamp". The source and the controller of the
/// ability can come before that player, in this order.
#[must_use]
pub fn reads_event_player_only(program: &Program) -> bool {
    let Some(observed) = event_parameter(program, EventRole::Player) else {
        return false;
    };
    let [before @ .., last] = program.parameters.as_slice() else {
        return false;
    };
    *last == observed
        && match before {
            [] => true,
            [controller] => controller.value_type == ValueType::Player,
            [source, controller] => {
                source.value_type == ValueType::Object && controller.value_type == ValueType::Player
            }
            [_, _, _, ..] => false,
        }
        && program
            .captures
            .iter()
            .all(|capture| capture.tag == EventRole::Player.capture_tag())
}

/// Whether `program` binds its event values by role.
#[must_use]
pub fn reads_event_values(program: &Program) -> bool {
    program
        .captures
        .iter()
        .any(|capture| EventRole::is_capture_tag(capture.tag))
}

/// Name `parameter` as the input that reads the event value with `role`.
pub fn tag_event_parameter(program: &mut Program, role: EventRole, parameter: Register) {
    if event_parameter(program, role).is_some() {
        return;
    }
    program.captures.push(CaptureSpec {
        tag: role.capture_tag(),
        kind: CaptureKind::LastKnownReference,
        value_type: role.value_type(),
    });
    program.operations.insert(
        0,
        Operation::Capture {
            capture_tag: role.capture_tag(),
            value: parameter,
        },
    );
}

/// The roles for which the first stored value of the type is that event value.
/// A role is absent when the event stores no such value, or stores another
/// value of the type before it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "an event stores each role on its own"
)]
pub struct StoredEventValues {
    pub player: bool,
    pub object: bool,
    pub amount: bool,
    pub dealer: bool,
}

impl StoredEventValues {
    #[must_use]
    pub const fn holds(self, role: EventRole) -> bool {
        match role {
            EventRole::Player => self.player,
            EventRole::Object => self.object,
            EventRole::Amount => self.amount,
            EventRole::Dealer => self.dealer,
            EventRole::KeptObject | EventRole::KeptPlayer | EventRole::KeptNumber => false,
        }
    }
}

const PLAYER: StoredEventValues = StoredEventValues {
    player: true,
    object: false,
    amount: false,
    dealer: false,
};
const OBJECT: StoredEventValues = StoredEventValues {
    player: false,
    object: true,
    amount: false,
    dealer: false,
};
const AMOUNT: StoredEventValues = StoredEventValues {
    player: false,
    object: false,
    amount: true,
    dealer: false,
};
const PLAYER_AMOUNT: StoredEventValues = StoredEventValues {
    player: true,
    object: false,
    amount: true,
    dealer: false,
};
const PLAYER_OBJECT: StoredEventValues = StoredEventValues {
    player: true,
    object: true,
    amount: false,
    dealer: false,
};
const NONE: StoredEventValues = StoredEventValues {
    player: false,
    object: false,
    amount: false,
    dealer: false,
};

/// Whether the observer of `event` stores the player of the event before its
/// other values, for an ability that names that player (CR 603.2, 603.7c).
/// The player casts or copies the spell, draws, performs the action, gains or
/// loses the life, or controls the object that moves. A card that leaves a
/// place with no controller gives its owner (CR 109.4).
#[must_use]
pub fn stores_player_on_request(
    event: TriggerEventKind,
    subject: TriggerSubject,
    captures: &[TriggerCapture],
) -> bool {
    let any = subject == TriggerSubject::Any;
    match event {
        // A cast keeps the mana spent for an "if" beside its caster.
        TriggerEventKind::SpellCast => {
            any && match captures {
                [] => true,
                [capture] => capture.is_spell_payment(),
                [_, _, ..] => false,
            }
        }
        TriggerEventKind::SpellCopied
        | TriggerEventKind::DrawCard
        | TriggerEventKind::PlayerAction(_) => any && captures.is_empty(),
        TriggerEventKind::ZoneChange => {
            any && matches!(
                captures,
                [] | [TriggerCapture::ZoneChangeSuccessor | TriggerCapture::ZoneChangePredecessor]
            )
        }
        TriggerEventKind::LifeChange => matches!(captures, [] | [TriggerCapture::LifeLost]),
        TriggerEventKind::LifeGain => matches!(captures, [] | [TriggerCapture::LifeGained]),
        // The controller of the source that damages the ability's controller.
        TriggerEventKind::Damage => {
            captures.is_empty()
                && matches!(subject, TriggerSubject::MatchingDamage(watch)
                    if watch.names_dealer_controller())
        }
        TriggerEventKind::ObjectAct(_)
        | TriggerEventKind::DayNightChanged
        | TriggerEventKind::FinishVoting
        | TriggerEventKind::EvidenceCollected
        | TriggerEventKind::Reflexive
        | TriggerEventKind::LastCounterRemoved(_)
        | TriggerEventKind::CounterRemoved(_)
        | TriggerEventKind::CountersRemoved(_)
        | TriggerEventKind::AnyCountersRemoved
        | TriggerEventKind::CountersPlaced(_)
        | TriggerEventKind::AnyCountersPlaced
        | TriggerEventKind::CounterPlaced(_)
        | TriggerEventKind::MiracleRevealed
        | TriggerEventKind::RoomFullyUnlocked
        | TriggerEventKind::RoomDoorUnlocked
        | TriggerEventKind::TurnsFaceUp
        | TriggerEventKind::Transforms
        | TriggerEventKind::PhasesIn
        | TriggerEventKind::PhasesOut
        | TriggerEventKind::Mutates
        | TriggerEventKind::Specializes
        | TriggerEventKind::AttractionVisited
        | TriggerEventKind::BecomesMonstrous
        | TriggerEventKind::AbilityActivated
        | TriggerEventKind::StepOrPhase
        | TriggerEventKind::StateTrigger
        | TriggerEventKind::CombatBlock
        | TriggerEventKind::PermanentTapped
        | TriggerEventKind::LandPlayed
        | TriggerEventKind::AttackersDeclared
        | TriggerEventKind::AttackerUnblocked
        | TriggerEventKind::BecomesBlocking
        | TriggerEventKind::BecomesBlocked
        | TriggerEventKind::BecomesUntapped
        | TriggerEventKind::ControllerChanged
        | TriggerEventKind::BecomesPlotted
        | TriggerEventKind::ClassLevel(_)
        | TriggerEventKind::EnlistedAsAttacker
        | TriggerEventKind::ExertedAsAttacker
        | TriggerEventKind::CreatureBlocks
        | TriggerEventKind::SagaChapter(_)
        | TriggerEventKind::FinalChapterTriggered
        | TriggerEventKind::DungeonRoomEntered(_) => false,
        // The player who controls the spell or ability that chose the target.
        TriggerEventKind::BecomesTarget => {
            matches!(captures, [] | [TriggerCapture::ActivatedStackAbility])
        }
    }
}

/// What a printed triggered ability stores for one of its events.
/// `damaged_players` says that the trigger's filter names damaged players, and
/// `described` that its observer keeps each permanent the filter describes.
#[must_use]
pub fn stored_event_values(
    event: TriggerEventKind,
    subject: TriggerSubject,
    captures: &[TriggerCapture],
    damaged_players: bool,
    described: bool,
) -> StoredEventValues {
    let mut values = listed_event_values(event, subject, captures, damaged_players, described);
    values.player |= stores_player_on_request(event, subject, captures);
    values
}

/// The values that every observation of one event stores.
fn listed_event_values(
    event: TriggerEventKind,
    subject: TriggerSubject,
    captures: &[TriggerCapture],
    damaged_players: bool,
    described: bool,
) -> StoredEventValues {
    match event {
        TriggerEventKind::Damage => damage_values(subject, captures, damaged_players),
        // An entry or a discard can store its player instead of the object.
        // Numbers of a zone change are flags.
        TriggerEventKind::ZoneChange => match captures {
            [
                TriggerCapture::BattlefieldEntryController
                | TriggerCapture::BattlefieldEntryActor
                | TriggerCapture::DiscardCauseController
                | TriggerCapture::DiscardingPlayer,
            ] => PLAYER,
            [] | [TriggerCapture::ZoneChangeSuccessor | TriggerCapture::ZoneChangePredecessor] => {
                OBJECT
            }
            _ => NONE,
        },
        // Numbers of a cast are counts, or a number of its payment.
        TriggerEventKind::SpellCast => match captures {
            [TriggerCapture::SpellCaster] => PLAYER,
            [] | [TriggerCapture::ActivatedStackAbility] => OBJECT,
            [capture] if capture.is_spell_payment() => StoredEventValues {
                amount: true,
                ..OBJECT
            },
            _ => NONE,
        },
        // The active player, then counts, then an attached permanent.
        TriggerEventKind::StepOrPhase => match captures {
            [] | [TriggerCapture::ActivePlayerUntappedLandsAtTurnStart] => PLAYER,
            [TriggerCapture::StepAttachedObject] => StoredEventValues {
                player: true,
                object: true,
                amount: false,
                dealer: false,
            },
            _ => NONE,
        },
        // The stored player of a watched tap can be the watcher.
        TriggerEventKind::PermanentTapped => match subject {
            TriggerSubject::Any
            | TriggerSubject::AttachedObject
            | TriggerSubject::DamageRecipientAttachedObject => OBJECT,
            TriggerSubject::MatchingDamage(_)
            | TriggerSubject::ControlledCreatureCombatDamage
            | TriggerSubject::ControlledCreatureTokensCombatDamage
            | TriggerSubject::ControlledEnchantedCreatureCombatDamage
            | TriggerSubject::ControlledCreatureSubtypeCombatDamage(_)
            | TriggerSubject::SimultaneousMatching
            | TriggerSubject::EnteredTappedPermanent
            | TriggerSubject::Source
            | TriggerSubject::SourceOrMatching
            | TriggerSubject::SourceCombatDamage
            | TriggerSubject::TokenCreatedBySource
            | TriggerSubject::AttachedObjectMatching
            | TriggerSubject::AttachedObjectCombatDamage
            | TriggerSubject::AttachedCreatureCombatDamage
            | TriggerSubject::AttachedCreatureDamage
            | TriggerSubject::AttachedCombatDamageRecipient
            | TriggerSubject::DamagedAttachedObject
            | TriggerSubject::AttachedDamageRecipientObject
            | TriggerSubject::DamagedBySourceThisTurn
            | TriggerSubject::DamagedByAttachedSourceThisTurn
            | TriggerSubject::EnchantedCreatureCombatDamage
            | TriggerSubject::DamageRecipientSource
            | TriggerSubject::DamageRecipientController
            | TriggerSubject::LoneAttacker
            | TriggerSubject::SourceWithTwoOtherAttackers
            | TriggerSubject::SourceWithGreaterPowerAttacker
            | TriggerSubject::SourceAttackingMostLifePlayer
            | TriggerSubject::SourceAttackingAlone
            | TriggerSubject::AttackerAgainstController
            | TriggerSubject::AttacksAttachedPlayer
            | TriggerSubject::AttacksAttachedOrSourcePlayer
            | TriggerSubject::PlayerAttacksSourceController
            | TriggerSubject::CombatAttacker
            | TriggerSubject::CombatBlocker
            | TriggerSubject::EachBlockedAttacker { .. }
            | TriggerSubject::EachBlockingCreature { .. }
            | TriggerSubject::AttachedAttacker
            | TriggerSubject::OtherPlayerStep
            | TriggerSubject::TargetedPlayer => NONE,
        },
        TriggerEventKind::LandPlayed => PLAYER,
        // The observer keeps the other object of the act, or the first one
        // when the source is the second, for a program that reads it.
        TriggerEventKind::ObjectAct(_) => {
            if captures.is_empty() {
                OBJECT
            } else {
                NONE
            }
        }
        // The targeting observer keeps each permanent that it describes.
        TriggerEventKind::BecomesTarget
            if subject == TriggerSubject::Any && captures.is_empty() =>
        {
            OBJECT
        }
        TriggerEventKind::AbilityActivated => match captures {
            [] => PLAYER,
            [TriggerCapture::ActivatedObject | TriggerCapture::ActivatedStackAbility] => {
                StoredEventValues {
                    player: true,
                    object: true,
                    amount: false,
                    dealer: false,
                }
            }
            _ => NONE,
        },
        TriggerEventKind::DrawCard => match captures {
            [TriggerCapture::DrawingPlayer] => PLAYER,
            _ => NONE,
        },
        // The player of a life change and an opponent who activates are
        // stored for a program that names them.
        TriggerEventKind::LifeChange => match captures {
            [TriggerCapture::LifeLost] => PLAYER_AMOUNT,
            [] => PLAYER,
            _ => NONE,
        },
        TriggerEventKind::LifeGain => match captures {
            [TriggerCapture::LifeGained] => PLAYER_AMOUNT,
            [] => PLAYER,
            _ => NONE,
        },
        // The defending player of the attacking creature is fixed (CR 508.5).
        TriggerEventKind::AttackersDeclared
        | TriggerEventKind::AttackerUnblocked
        | TriggerEventKind::BecomesBlocked
        | TriggerEventKind::BecomesBlocking
        | TriggerEventKind::ExertedAsAttacker => match captures {
            // A described attacker is kept beside its defending player.
            [TriggerCapture::DefendingPlayer] if described && subject == TriggerSubject::Any => {
                PLAYER_OBJECT
            }
            [TriggerCapture::DefendingPlayer | TriggerCapture::AttackingPlayer] => PLAYER,
            // The player who attacks, for a declaration against the
            // controller.
            // The attached combatant of the declaration.
            [] if subject == TriggerSubject::AttachedObject => OBJECT,
            // The described creature of a declaration, one trigger each.
            [] if described && subject == TriggerSubject::Any => OBJECT,
            // The one attacker that the declaration names.
            [] if event == TriggerEventKind::AttackersDeclared
                && matches!(
                    subject,
                    TriggerSubject::LoneAttacker | TriggerSubject::AttackerAgainstController
                ) =>
            {
                OBJECT
            }
            _ => NONE,
        },
        // The face-up collector keeps the actual described permanent.
        TriggerEventKind::TurnsFaceUp => {
            if described && subject == TriggerSubject::Any && captures.is_empty() {
                OBJECT
            } else {
                NONE
            }
        }
        TriggerEventKind::DayNightChanged
        | TriggerEventKind::FinishVoting
        | TriggerEventKind::EvidenceCollected
        | TriggerEventKind::Reflexive
        | TriggerEventKind::LastCounterRemoved(_)
        | TriggerEventKind::CounterRemoved(_)
        | TriggerEventKind::CountersRemoved(_)
        | TriggerEventKind::AnyCountersRemoved
        | TriggerEventKind::CountersPlaced(_)
        | TriggerEventKind::AnyCountersPlaced
        | TriggerEventKind::CounterPlaced(_)
        | TriggerEventKind::MiracleRevealed
        | TriggerEventKind::RoomFullyUnlocked
        | TriggerEventKind::RoomDoorUnlocked
        | TriggerEventKind::Transforms
        | TriggerEventKind::PhasesIn
        | TriggerEventKind::PhasesOut
        | TriggerEventKind::Mutates
        | TriggerEventKind::Specializes
        | TriggerEventKind::AttractionVisited
        | TriggerEventKind::StateTrigger
        | TriggerEventKind::CombatBlock
        | TriggerEventKind::BecomesUntapped
        | TriggerEventKind::ControllerChanged
        | TriggerEventKind::BecomesPlotted
        | TriggerEventKind::ClassLevel(_)
        | TriggerEventKind::EnlistedAsAttacker
        | TriggerEventKind::CreatureBlocks
        | TriggerEventKind::SpellCopied
        | TriggerEventKind::SagaChapter(_)
        | TriggerEventKind::FinalChapterTriggered
        | TriggerEventKind::DungeonRoomEntered(_) => NONE,
        // The spell or ability that chose the target, for an ability that
        // reads it.
        TriggerEventKind::BecomesTarget => match captures {
            [TriggerCapture::ActivatedStackAbility] => OBJECT,
            _ => NONE,
        },
        // The X of the monstrosity (rule 701.37c).
        TriggerEventKind::BecomesMonstrous => {
            if captures.is_empty() {
                AMOUNT
            } else {
                NONE
            }
        }
        TriggerEventKind::PlayerAction(action) => {
            if captures.is_empty()
                && (action.has_amount()
                    || action == crate::PlayerAction::Clash && subject == TriggerSubject::Any)
            {
                AMOUNT
            } else if captures.is_empty()
                && action == crate::PlayerAction::TurnFaceUp
                && described
                && subject == TriggerSubject::Any
            {
                // The observer keeps the permanent after the player who acted.
                OBJECT
            } else {
                NONE
            }
        }
    }
}

/// Damage observations store different lists for each subject. A subject
/// whose list depends on the program has no role here.
fn damage_values(
    subject: TriggerSubject,
    captures: &[TriggerCapture],
    damaged_players: bool,
) -> StoredEventValues {
    // The controller, the amount and the damaged object.
    if captures == [TriggerCapture::DamageRecipientObject] {
        return StoredEventValues {
            player: false,
            object: true,
            amount: true,
            dealer: false,
        };
    }
    match subject {
        TriggerSubject::Source | TriggerSubject::SourceCombatDamage => {
            if damaged_players {
                PLAYER_AMOUNT
            } else {
                NONE
            }
        }
        // A watch stores a player or a permanent only when each observation
        // has one. It stores the object that the program names.
        TriggerSubject::MatchingDamage(watch) => StoredEventValues {
            player: watch.stores_player(),
            object: watch.stores_damaged(),
            amount: true,
            dealer: watch.stores_dealer(),
        },
        TriggerSubject::AttachedCreatureDamage => PLAYER_AMOUNT,
        TriggerSubject::AttachedCombatDamageRecipient
        | TriggerSubject::AttachedCreatureCombatDamage => PLAYER,
        TriggerSubject::AttachedDamageRecipientObject => OBJECT,
        // A hit on a player stores the dealer for a program that names it,
        // else the damaged player, and then the damage.
        TriggerSubject::ControlledCreatureCombatDamage
        | TriggerSubject::ControlledCreatureSubtypeCombatDamage(_) => StoredEventValues {
            player: false,
            object: true,
            amount: true,
            dealer: false,
        },
        TriggerSubject::DamageRecipientAttachedObject
        | TriggerSubject::DamagedAttachedObject
        | TriggerSubject::DamageRecipientSource
        | TriggerSubject::DamageRecipientController => AMOUNT,
        TriggerSubject::ControlledCreatureTokensCombatDamage
        | TriggerSubject::ControlledEnchantedCreatureCombatDamage
        | TriggerSubject::Any
        | TriggerSubject::SimultaneousMatching
        | TriggerSubject::EnteredTappedPermanent
        | TriggerSubject::SourceOrMatching
        | TriggerSubject::TokenCreatedBySource
        | TriggerSubject::AttachedObject
        | TriggerSubject::AttachedObjectMatching
        | TriggerSubject::AttachedObjectCombatDamage
        | TriggerSubject::DamagedBySourceThisTurn
        | TriggerSubject::DamagedByAttachedSourceThisTurn
        | TriggerSubject::EnchantedCreatureCombatDamage
        | TriggerSubject::LoneAttacker
        | TriggerSubject::SourceWithTwoOtherAttackers
        | TriggerSubject::SourceWithGreaterPowerAttacker
        | TriggerSubject::SourceAttackingMostLifePlayer
        | TriggerSubject::SourceAttackingAlone
        | TriggerSubject::AttackerAgainstController
        | TriggerSubject::AttacksAttachedPlayer
        | TriggerSubject::AttacksAttachedOrSourcePlayer
        | TriggerSubject::PlayerAttacksSourceController
        | TriggerSubject::CombatAttacker
        | TriggerSubject::CombatBlocker
        | TriggerSubject::EachBlockedAttacker { .. }
        | TriggerSubject::EachBlockingCreature { .. }
        | TriggerSubject::AttachedAttacker
        | TriggerSubject::OtherPlayerStep
        | TriggerSubject::TargetedPlayer => NONE,
    }
}

/// Whether a stored entry or discard player comes from that zone change.
fn observes_player_change(trigger: &TriggerDefinition) -> bool {
    match trigger.captures.as_slice() {
        [TriggerCapture::DiscardCauseController] => trigger.captures_discard_cause(),
        [TriggerCapture::DiscardingPlayer] => trigger.captures_discarding_player(),
        [TriggerCapture::BattlefieldEntryController | TriggerCapture::BattlefieldEntryActor] => {
            trigger.to_zone == Some(crate::AbilityZone::Battlefield)
        }
        _ => true,
    }
}

/// Whether the engine binds each event input of this ability to one role.
pub(crate) fn valid_capture(
    ability: &AbilityDefinition,
    catalog: &DefinitionCatalog,
    trigger: &TriggerDefinition,
) -> bool {
    let Some(program) = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
    else {
        return false;
    };
    if program.kind != ProgramKind::TriggerResolution {
        return false;
    }
    let damaged_players = matches!(
        trigger.object_filter,
        Some(
            TargetPredicate::Player
                | TargetPredicate::PlayerOrPlaneswalker
                | TargetPredicate::OpponentPlayer
        )
    );
    let holds = |role| {
        std::iter::once(&trigger.event)
            .chain(&trigger.additional_events)
            .all(|event| {
                stored_event_values(
                    *event,
                    trigger.subject,
                    &trigger.captures,
                    damaged_players,
                    trigger.described_subject().is_some(),
                )
                .holds(role)
            })
            || (role == EventRole::Amount && crate::event_members::counts_members(ability))
    };
    if !observes_player_change(trigger) {
        return false;
    }
    if reads_event_values(program) {
        return EventRole::ALL.into_iter().all(|role| {
            let declared = program
                .captures
                .iter()
                .any(|capture| capture.tag == role.capture_tag());
            let supplied = || {
                if EventRole::KEPT.contains(&role) {
                    is_created(ability)
                } else {
                    holds(role)
                }
            };
            !declared || (event_parameter(program, role).is_some() && supplied())
        });
    }
    let objects = program
        .parameters
        .iter()
        .filter(|parameter| parameter.value_type == ValueType::Object)
        .count();
    // The payment of a trigger names its own payer, which has its own check.
    if ability.resolution_payment.is_some() {
        return false;
    }
    // Without tags the engine reads the stored values in order by type.
    match trigger.captures.as_slice() {
        // The attack keeps the defending player beside the attacker.
        [TriggerCapture::DefendingPlayer]
            if trigger.event.names_attackers()
                && (trigger.subject == TriggerSubject::Source
                    || trigger.described_subject().is_some()) =>
        {
            holds(EventRole::Player)
        }
        [
            TriggerCapture::SpellCaster
            | TriggerCapture::DrawingPlayer
            | TriggerCapture::DefendingPlayer
            | TriggerCapture::AttackingPlayer
            | TriggerCapture::BattlefieldEntryController
            | TriggerCapture::DiscardCauseController
            | TriggerCapture::DiscardingPlayer,
        ] => objects == 0 && holds(EventRole::Player),
        [TriggerCapture::ZoneChangeSuccessor | TriggerCapture::ZoneChangePredecessor] => {
            objects == 1 && holds(EventRole::Object)
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_role_has_its_own_tag_below_the_result_tags() {
        for role in EventRole::ALL {
            assert!(role.capture_tag() < vizier_rules::FIRST_RESULT_CAPTURE);
            assert_eq!(
                EventRole::ALL
                    .into_iter()
                    .filter(|other| other.capture_tag() == role.capture_tag())
                    .count(),
                1
            );
        }
    }

    #[test]
    fn a_controller_and_total_pair_has_no_event_player() {
        // Damage by the source with no player filter stores "you" first.
        let values = stored_event_values(
            TriggerEventKind::Damage,
            TriggerSubject::Source,
            &[],
            false,
            false,
        );
        assert!(!values.holds(EventRole::Player));
        let values = stored_event_values(
            TriggerEventKind::Damage,
            TriggerSubject::Source,
            &[],
            true,
            false,
        );
        assert!(values.holds(EventRole::Player));
        assert!(values.holds(EventRole::Amount));
        assert!(!values.holds(EventRole::Object));
    }

    #[test]
    fn face_up_described_permanent_has_an_object_role() {
        let event = TriggerEventKind::TurnsFaceUp;
        let roles = stored_event_values(event, TriggerSubject::Any, &[], false, true);
        assert!(roles.holds(EventRole::Object));
        assert!(!roles.holds(EventRole::Player));
        assert!(!roles.holds(EventRole::Amount));
        assert!(!roles.holds(EventRole::Dealer));
        for (subject, described, captures) in [
            (TriggerSubject::Any, false, vec![]),
            (TriggerSubject::Source, true, vec![]),
            (
                TriggerSubject::Any,
                true,
                vec![TriggerCapture::DefendingPlayer],
            ),
        ] {
            assert!(
                !stored_event_values(event, subject, &captures, false, described)
                    .holds(EventRole::Object)
            );
        }
    }

    #[test]
    fn mixed_entry_and_face_up_have_only_the_object_role_in_common() {
        let arms = [TriggerEventKind::ZoneChange, TriggerEventKind::TurnsFaceUp];
        let holds = |role| {
            arms.iter().all(|event| {
                stored_event_values(*event, TriggerSubject::Any, &[], false, true).holds(role)
            })
        };
        assert!(holds(EventRole::Object));
        assert!(!holds(EventRole::Player));
        assert!(!holds(EventRole::Amount));
        assert!(!holds(EventRole::Dealer));
        // An entry-player recipe cannot be interpreted as the face-up object.
        assert!(!arms.iter().all(|event| {
            stored_event_values(
                *event,
                TriggerSubject::Any,
                &[TriggerCapture::BattlefieldEntryController],
                false,
                true,
            )
            .holds(EventRole::Object)
        }));
    }

    #[test]
    fn counts_and_flags_are_not_event_amounts() {
        for event in [TriggerEventKind::ZoneChange, TriggerEventKind::SpellCast] {
            assert!(
                !stored_event_values(event, TriggerSubject::Any, &[], false, false)
                    .holds(EventRole::Amount)
            );
        }
    }
}

#[cfg(test)]
mod clash_event_amount_tests {
    use super::*;

    #[test]
    fn clash_alone_supplies_the_outcome_amount() {
        let values = |action, captures: &[TriggerCapture]| {
            stored_event_values(
                TriggerEventKind::PlayerAction(action),
                TriggerSubject::Any,
                captures,
                false,
                false,
            )
        };
        assert!(values(crate::PlayerAction::Clash, &[]).holds(EventRole::Amount));
        assert!(!values(crate::PlayerAction::WinClash, &[]).holds(EventRole::Amount));
        assert!(
            !stored_event_values(
                TriggerEventKind::PlayerAction(crate::PlayerAction::Clash),
                TriggerSubject::Source,
                &[],
                false,
                false,
            )
            .holds(EventRole::Amount)
        );
        assert!(
            !values(crate::PlayerAction::Clash, &[TriggerCapture::LifeGained])
                .holds(EventRole::Amount)
        );
    }
}
