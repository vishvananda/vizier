//! Owner of the player events that one engine commit point supplies: the
//! `PlayerAction` observers, "tap a permanent for mana", the land play, the
//! card play and the life observers of players other than you.

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::mtg_types::CardType;

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::trigger::{NodeTrigger, scope_of, spec};
use super::{filter, targets, vocabulary};
use crate::{
    PermanentType, PlayerAction, TargetSpecPredicate, TriggerActivationCostFilter,
    TriggerActivationKindFilter, TriggerControllerScope, TriggerEventKind,
    TriggerObservationCondition, TriggerSpec, TriggerSubject,
};
use vizier_rules::{ObjectPredicate, Program};

const TYPE: &str = "EventSpec";

/// The trigger for a player event that this owner lowers or refuses, and
/// `None` for an event that another arm owns.
pub(super) fn lower(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    player_event: ir::PlayerEvent,
    players: &ir::PlayerSet,
    objects: Option<&ir::ObjectFilter>,
) -> Lowered<Option<NodeTrigger>> {
    let action = match player_event {
        ir::PlayerEvent::Scries => PlayerAction::Scry,
        // Rules 701.23, 701.62, 701.30, 719.3, 702.24 and 701.22.
        ir::PlayerEvent::SearchesLibrary => PlayerAction::SearchLibrary,
        ir::PlayerEvent::FacesDilemma => PlayerAction::FaceDilemma,
        ir::PlayerEvent::ManifestsDread => PlayerAction::ManifestDread,
        ir::PlayerEvent::Clashes => PlayerAction::Clash,
        ir::PlayerEvent::WinsClash => PlayerAction::WinClash,
        ir::PlayerEvent::SolvesCase => PlayerAction::SolveCase,
        ir::PlayerEvent::PaysCumulativeUpkeep => PlayerAction::PayCumulativeUpkeep,
        ir::PlayerEvent::DeclinesCumulativeUpkeep => PlayerAction::DeclineCumulativeUpkeep,
        ir::PlayerEvent::BottomsWhileScrying => PlayerAction::BottomWhileScrying,
        ir::PlayerEvent::Surveils => PlayerAction::Surveil,
        ir::PlayerEvent::Proliferates => PlayerAction::Proliferate,
        ir::PlayerEvent::CommitsCrime => PlayerAction::CommitCrime,
        ir::PlayerEvent::CompletesDungeon => PlayerAction::CompleteDungeon,
        ir::PlayerEvent::GetsEnergy => PlayerAction::GetEnergy,
        ir::PlayerEvent::CreatesToken => PlayerAction::CreateToken,
        ir::PlayerEvent::Shuffles => PlayerAction::ShuffleLibrary,
        ir::PlayerEvent::Exerts => PlayerAction::Exert,
        // Several dice in one roll refuse, so each roll is one die.
        ir::PlayerEvent::RollsDice | ir::PlayerEvent::RollsADie => PlayerAction::RollDie,
        ir::PlayerEvent::RollsNatural20 => PlayerAction::RollNatural20,
        ir::PlayerEvent::RollsHighestNatural => PlayerAction::RollHighestNatural,
        ir::PlayerEvent::TapsForMana => {
            return tapped_for_mana(lowering, event, players, objects).map(Some);
        }
        ir::PlayerEvent::TapsPermanent => {
            return tapped(lowering, event, players, objects).map(Some);
        }
        ir::PlayerEvent::PlaysLand => {
            return land_play(lowering, event, players, objects).map(Some);
        }
        ir::PlayerEvent::PlaysCard => {
            return card_play(lowering, event, players, objects).map(Some);
        }
        ir::PlayerEvent::PlaysCardFromExile => {
            return play_from(
                lowering,
                event,
                players,
                objects,
                (TriggerObservationCondition::CardPlayedFromExile, true),
            )
            .map(Some);
        }
        ir::PlayerEvent::PlaysLandFromExile => {
            return play_from(
                lowering,
                event,
                players,
                objects,
                (TriggerObservationCondition::CardPlayedFromExile, false),
            )
            .map(Some);
        }
        ir::PlayerEvent::PlaysLandNotFromHand => {
            return play_from(
                lowering,
                event,
                players,
                objects,
                (TriggerObservationCondition::CardPlayedOutsideHand, false),
            )
            .map(Some);
        }
        ir::PlayerEvent::GainsLife => {
            return other_life(
                lowering,
                event,
                TriggerEventKind::LifeGain,
                players,
                objects,
            );
        }
        // Rule 701.54d.
        ir::PlayerEvent::RingTempts => PlayerAction::RingTempts,
        // Rule 607.2: the event object is the revealed card.
        ir::PlayerEvent::RevealsFirstCardDrawn => PlayerAction::RevealFirstDraw,
        // Rule 701.32: the event object is the scheme.
        ir::PlayerEvent::SetsSchemeInMotion => PlayerAction::SetSchemeInMotion,
        // Rule 701.31d: the event object is the plane. To encounter a
        // phenomenon is to turn it face up off a planar deck (rule 312.5),
        // which is the same act.
        ir::PlayerEvent::Planeswalks | ir::PlayerEvent::EncountersPhenomenon => {
            PlayerAction::Planeswalk
        }
        ir::PlayerEvent::PlaneswalksAway => PlayerAction::PlaneswalkAway,
        // Rule 311.7.
        ir::PlayerEvent::ChaosEnsues => PlayerAction::ChaosEnsues,
        // Rules 901.3a and 901.9: a roll of the planar die, or of a blank.
        ir::PlayerEvent::RollsPlanarDie => PlayerAction::RollPlanarDie,
        ir::PlayerEvent::RollsPlanarBlank => PlayerAction::RollPlanarBlank,
        ir::PlayerEvent::GivesGift => PlayerAction::GiveGift,
        // Rule 708: the event object is the permanent.
        ir::PlayerEvent::TurnsFaceUp => PlayerAction::TurnFaceUp,
        // Rule 701.57: the event amount is the number of the discover.
        ir::PlayerEvent::Discovers => PlayerAction::Discover,
        // Rule 701.54a: the event object is the chosen creature.
        ir::PlayerEvent::ChoosesRingBearer => PlayerAction::ChooseRingBearer,
        ir::PlayerEvent::BecomesMonarch => PlayerAction::BecomeMonarch,
        ir::PlayerEvent::LosesGame => PlayerAction::LoseGame,
        // Only a called flip is won or lost (rule 705.2).
        ir::PlayerEvent::WinsCoinFlip => PlayerAction::WinCoinFlip,
        ir::PlayerEvent::LosesCoinFlip => PlayerAction::LoseCoinFlip,
        ir::PlayerEvent::LosesLife => {
            return other_life(
                lowering,
                event,
                TriggerEventKind::LifeChange,
                players,
                objects,
            );
        }
        ir::PlayerEvent::Draws
        | ir::PlayerEvent::Attacks
        | ir::PlayerEvent::Sacrifices
        | ir::PlayerEvent::UnlocksDoor
        | ir::PlayerEvent::FullyUnlocksRoom
        | ir::PlayerEvent::Expends
        | ir::PlayerEvent::EntersUnderControl
        | ir::PlayerEvent::EntersUnplayed
        | ir::PlayerEvent::DayNightChanges
        | ir::PlayerEvent::FinishVoting
        | ir::PlayerEvent::GameBegins
        | ir::PlayerEvent::LosesControl
        | ir::PlayerEvent::PutsOntoBattlefield
        | ir::PlayerEvent::DrawsRevealedCard
        | ir::PlayerEvent::DrawsCard
        | ir::PlayerEvent::Seeks
        | ir::PlayerEvent::VisitsAttraction
        | ir::PlayerEvent::Conjures
        | ir::PlayerEvent::ConjuresOther
        | ir::PlayerEvent::Investigates
        | ir::PlayerEvent::CollectsEvidence
        | ir::PlayerEvent::PutsSticker
        | ir::PlayerEvent::PutsNameSticker
        | ir::PlayerEvent::PutsAbilitySticker
        | ir::PlayerEvent::PutsArtSticker
        | ir::PlayerEvent::PlacesSticker
        | ir::PlayerEvent::RollsToVisit
        | ir::PlayerEvent::Bends
        | ir::PlayerEvent::SelectsTargetsAtRandom
        | ir::PlayerEvent::SelectsModeAtRandom
        | ir::PlayerEvent::FlipsCoins
        | ir::PlayerEvent::Forages
        | ir::PlayerEvent::Foretells
        | ir::PlayerEvent::PaysLife
        | ir::PlayerEvent::SacrificesForEmerge
        | ir::PlayerEvent::MillsCard
        | ir::PlayerEvent::Mills
        | ir::PlayerEvent::OpensAttraction
        | ir::PlayerEvent::ClaimsPrize
        | ir::PlayerEvent::DiscardsAtRandom
        | ir::PlayerEvent::BecomesTarget
        | ir::PlayerEvent::UntapsDuringUntapStep
        | ir::PlayerEvent::Guesses
        | ir::PlayerEvent::GroupsIntoPiles
        | ir::PlayerEvent::UntapsPermanent => return Ok(None),
    };
    // "Enchanted player" is the player the source is attached to (rule
    // 303.4).
    let scope = if lowering.battlefield_only()
        && lowering.enchanted_controller.is_some()
        && matches!(players, ir::PlayerSet::One(ir::PlayerRef::EnchantedBy(source))
            if matches!(source.as_ref(), ir::ObjectRef::Source))
    {
        TriggerControllerScope::AttachedController
    } else {
        observer_scope(lowering, event, players)?
    };
    // The cumulative upkeep of this permanent is an act about the source.
    let about_source = matches!(
        action,
        PlayerAction::PayCumulativeUpkeep | PlayerAction::DeclineCumulativeUpkeep
    ) && matches!(
        objects,
        Some(ir::ObjectFilter::SameObject(ir::ObjectRef::Source))
    ) && lowering.battlefield_only();
    // "When you set this scheme in motion" and "when you planeswalk here" are
    // acts on the source.
    let about_source = about_source
        || matches!(
            action,
            PlayerAction::SetSchemeInMotion
                | PlayerAction::Planeswalk
                | PlayerAction::PlaneswalkAway
        ) && matches!(
            objects,
            Some(ir::ObjectFilter::SameObject(ir::ObjectRef::Source))
        );
    if matches!(player_event, ir::PlayerEvent::EncountersPhenomenon) && !about_source {
        return Err(lowering.refuse(
            TYPE,
            event,
            NodeCapability::Engine("encounter of another phenomenon"),
        ));
    }
    // Only the plane that leaves is read after its departure.
    if action == PlayerAction::PlaneswalkAway && !about_source {
        return Err(lowering.refuse(
            TYPE,
            event,
            NodeCapability::Engine("planeswalk away from another plane"),
        ));
    }
    let (subject, filter) = if about_source {
        (TriggerSubject::Source, None)
    } else {
        (
            TriggerSubject::Any,
            action_object(lowering, event, action, objects)?,
        )
    };
    let mut trigger = spec(TriggerEventKind::PlayerAction(action), subject);
    trigger.controller_scope = scope;
    trigger.object_filter = filter;
    Ok(Some(NodeTrigger::single(trigger, true)))
}

/// The collectors read observers on the battlefield and in graveyards (rules
/// 113.6k and 603.2).
fn observer_scope(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    players: &ir::PlayerSet,
) -> Lowered<TriggerControllerScope> {
    if !lowering.battlefield_only() && !lowering.graveyard_only() {
        return Err(lowering.refuse(
            TYPE,
            event,
            NodeCapability::Engine("player event observer zone"),
        ));
    }
    lowering.field("players", |lowering| {
        scope_of(players).ok_or_else(|| {
            lowering.refuse(
                "PlayerSet",
                players,
                NodeCapability::Engine("this player relation at the observer of an act"),
            )
        })
    })
}

/// The scope of an observer that only the battlefield collectors read. The
/// graveyard collectors read no land play and no activation, so such a trigger
/// of a card in a graveyard would never fire (rule 603.2).
fn battlefield_observer_scope(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    players: &ir::PlayerSet,
) -> Lowered<TriggerControllerScope> {
    if !lowering.battlefield_only() {
        return Err(lowering.refuse(
            TYPE,
            event,
            NodeCapability::Engine("player event observer zone"),
        ));
    }
    observer_scope(lowering, event, players)
}

/// The test on the event object. Exert names a creature and token creation
/// names a token, which the action already guarantees. Other actions have no
/// object.
fn action_object(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    action: PlayerAction,
    objects: Option<&ir::ObjectFilter>,
) -> Lowered<Option<TargetSpecPredicate>> {
    let predicate = match (action, objects) {
        // "Creature tokens": the action already names a token.
        (
            PlayerAction::Exert | PlayerAction::CreateToken,
            Some(ir::ObjectFilter::CardType(CardType::Creature)),
        ) => Some(Some(TargetSpecPredicate::PermanentTypes(vec![
            PermanentType::Creature,
        ]))),
        // A Ring-bearer is a creature.
        (PlayerAction::ChooseRingBearer, Some(ir::ObjectFilter::CardType(CardType::Creature))) => {
            Some(None)
        }
        // The observer keeps each permanent that the filter describes.
        (PlayerAction::TurnFaceUp, objects) => {
            let objects = objects.unwrap_or(&ir::ObjectFilter::Any);
            let reads = filter::Reads {
                source: true,
                ..filter::Reads::default()
            };
            let filter = filter::lower_reading(lowering, &mut Scope::default(), reads, objects)?;
            Some(Some(super::group_trigger::permanents(
                lowering, objects, filter,
            )?))
        }
        // "A Blood token": a test of the new token.
        (PlayerAction::CreateToken, Some(tokens))
            if !matches!(tokens, ir::ObjectFilter::Token) =>
        {
            Some(Some(super::trigger::object_act::described(lowering, tokens)?))
        }
        (PlayerAction::CreateToken, Some(ir::ObjectFilter::Token)) |
(PlayerAction::RingTempts | PlayerAction::ChooseRingBearer |
PlayerAction::Scry | PlayerAction::Surveil | PlayerAction::Proliferate |
PlayerAction::CommitCrime | PlayerAction::CompleteDungeon |
PlayerAction::GetEnergy | PlayerAction::ShuffleLibrary | PlayerAction::RollDie
| PlayerAction::BecomeMonarch | PlayerAction::LoseGame |
PlayerAction::WinCoinFlip | PlayerAction::LoseCoinFlip |
PlayerAction::SearchLibrary | PlayerAction::FaceDilemma |
PlayerAction::ManifestDread | PlayerAction::Clash | PlayerAction::WinClash |
PlayerAction::SolveCase | PlayerAction::PayCumulativeUpkeep |
PlayerAction::DeclineCumulativeUpkeep | PlayerAction::BottomWhileScrying |
PlayerAction::RollNatural20 | PlayerAction::RollHighestNatural |
PlayerAction::Planeswalk | PlayerAction::ChaosEnsues | PlayerAction::CounterSpell |
PlayerAction::GiveGift | PlayerAction::Discover | PlayerAction::RollPlanarDie |
PlayerAction::RollPlanarBlank | PlayerAction::RevealFirstDraw, None) => Some(None),
        // "Whenever you reveal a land card this way": a test of the card.
        (PlayerAction::RevealFirstDraw, Some(cards)) => {
            super::trigger::batch::card_predicate_in(
                lowering,
                "objects",
                cards,
                crate::TargetObjectDomain::Permanent,
            )?
            .map(Some)
        }
        (
            PlayerAction::Scry
            | PlayerAction::Surveil
            | PlayerAction::Proliferate
            | PlayerAction::Exert
            | PlayerAction::CommitCrime
            | PlayerAction::CompleteDungeon
            | PlayerAction::GetEnergy
            | PlayerAction::CreateToken
            | PlayerAction::ShuffleLibrary
            | PlayerAction::RingTempts
            | PlayerAction::ChooseRingBearer
            // The tap event has its own filter owner, and the ordinal owner
            // lowers what a player expends.
            | PlayerAction::TapPermanent
            | PlayerAction::Expend
            | PlayerAction::RollDie
            | PlayerAction::BecomeMonarch
            | PlayerAction::LoseGame
            | PlayerAction::WinCoinFlip
            | PlayerAction::LoseCoinFlip
            | PlayerAction::SearchLibrary
            | PlayerAction::FaceDilemma
            | PlayerAction::ManifestDread
            | PlayerAction::Clash
            | PlayerAction::WinClash
            | PlayerAction::SolveCase
            | PlayerAction::PayCumulativeUpkeep
            | PlayerAction::DeclineCumulativeUpkeep
            | PlayerAction::BottomWhileScrying
            | PlayerAction::RollNatural20
            | PlayerAction::RollHighestNatural
            | PlayerAction::SetSchemeInMotion
            | PlayerAction::Planeswalk
            | PlayerAction::PlaneswalkAway
            | PlayerAction::ChaosEnsues
            | PlayerAction::CounterSpell
            | PlayerAction::UsePlayPermission
            | PlayerAction::GiveGift
            | PlayerAction::Discover
            | PlayerAction::RollPlanarDie
            | PlayerAction::RollPlanarBlank,
            _,
        ) => None,
    };
    predicate.ok_or_else(|| {
        lowering.refuse(
            TYPE,
            event,
            NodeCapability::Engine("object of this player act at its observer"),
        )
    })
}

/// "Whenever you tap a ... for mana": an activated mana ability with the tap
/// symbol in its cost (rule 106.12). The activation observer tests the tapped
/// permanent's types or subtypes, or that it is the source.
fn tapped_for_mana(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    players: &ir::PlayerSet,
    objects: Option<&ir::ObjectFilter>,
) -> Lowered<NodeTrigger> {
    // The activation observer stores the player who tapped for a program that
    // names that player (rule 106.12a).
    let scope = battlefield_observer_scope(lowering, event, players)?;
    let observed = match objects {
        Some(ir::ObjectFilter::CardType(CardType::Creature)) => Some((
            TriggerSubject::Any,
            Some(TargetSpecPredicate::PermanentTypes(vec![
                PermanentType::Creature,
            ])),
        )),
        Some(ir::ObjectFilter::CardType(CardType::Land)) => Some((
            TriggerSubject::Any,
            Some(TargetSpecPredicate::PermanentTypes(vec![
                PermanentType::Land,
            ])),
        )),
        Some(ir::ObjectFilter::Subtype(kind)) => vocabulary::land_subtype_name(kind).map(|name| {
            (
                TriggerSubject::Any,
                Some(TargetSpecPredicate::PermanentSubtype(name.to_owned())),
            )
        }),
        Some(ir::ObjectFilter::SameObject(ir::ObjectRef::Source)) => {
            Some((TriggerSubject::Source, None))
        }
        // Only a permanent has a mana ability with a tap cost that a player
        // activates (rule 106.12), so "a permanent" adds no test.
        Some(ir::ObjectFilter::Any) => Some((TriggerSubject::Any, None)),
        // Any other description is the shared predicate, which the observer
        // tests on the tapped permanent.
        Some(filter) => tapped_predicate(lowering, filter)?
            .map(|predicate| (TriggerSubject::Any, Some(predicate))),
        None => None,
    };
    let Some((subject, filter)) = observed else {
        return Err(lowering.refuse(
            TYPE,
            event,
            NodeCapability::Slot("permanent tapped for mana"),
        ));
    };
    let mut trigger = spec(TriggerEventKind::AbilityActivated, subject);
    trigger.activation_kind_filter = TriggerActivationKindFilter::Mana;
    trigger.activation_cost_filter = TriggerActivationCostFilter::TapsSource;
    trigger.object_filter = filter;
    trigger.controller_scope = scope;
    Ok(NodeTrigger::single(trigger, true))
}

/// "Whenever you tap a permanent for {C}": only a tap that produces this kind
/// of mana (rule 106.12).
pub(super) fn tapped_for_kind(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    (players, objects): (&ir::PlayerSet, &ir::ObjectFilter),
    mana: &ir::Operand,
) -> Lowered<NodeTrigger> {
    let Some(kind) = vocabulary::produced_kind(mana) else {
        return Err(lowering.refuse(
            TYPE,
            event,
            NodeCapability::Engine("mana kind in the mana event"),
        ));
    };
    let mut trigger = tapped_for_mana(lowering, event, players, Some(objects))?;
    trigger.spec.activation_kind_filter = TriggerActivationKindFilter::ManaOfKind(kind);
    Ok(trigger)
}

/// The permanent that a tap-for-mana observer reads, or `None` for a filter
/// that the shared predicate does not express.
fn tapped_predicate(
    lowering: &mut Lowering,
    objects: &ir::ObjectFilter,
) -> Lowered<Option<TargetSpecPredicate>> {
    let lowered = lowering.field("objects", |lowering| {
        filter::lower_filter(lowering, &mut Scope::default(), objects)
    })?;
    if lowered.zone.is_some() || lowered.predicate.as_ref().is_none_or(reads_tapped) {
        return Ok(None);
    }
    Ok(
        targets::matching(vizier_content_magic::TargetObjectDomain::Permanent, lowered)
            .map(|(_, predicate)| predicate),
    )
}

/// "Whenever you tap an untapped ...": the one tap of an untapped permanent
/// by an effect or a cost of a spell or ability that you control. The filter
/// reads the permanent after the tap.
fn tapped(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    players: &ir::PlayerSet,
    objects: Option<&ir::ObjectFilter>,
) -> Lowered<NodeTrigger> {
    if observer_scope(lowering, event, players)? != TriggerControllerScope::SourceController {
        return Err(lowering.refuse(
            "PlayerSet",
            players,
            NodeCapability::Slot("player who tapped"),
        ));
    }
    let refused = NodeCapability::Slot("tapped permanent");
    let Some(objects) = objects else {
        return Err(lowering.refuse(TYPE, event, refused));
    };
    // Only an untapped permanent can be tapped (rule 701.26a), so the
    // printed "untapped" adds nothing to the event.
    let rest = if let ir::ObjectFilter::AllOf(parts) = objects {
        ir::ObjectFilter::AllOf(
            parts
                .iter()
                .filter(|part| !untapped(part))
                .cloned()
                .collect(),
        )
    } else {
        objects.clone()
    };
    let lowered = lowering.field("objects", |lowering| {
        filter::lower_filter(lowering, &mut Scope::default(), &rest)
    })?;
    // Each permanent is tapped when the filter reads it.
    if lowered.predicate.as_ref().is_none_or(reads_tapped) {
        return Err(lowering.refuse(TYPE, event, refused));
    }
    let Some((_, predicate)) =
        targets::matching(vizier_content_magic::TargetObjectDomain::Permanent, lowered)
    else {
        return Err(lowering.refuse(TYPE, event, refused));
    };
    let mut trigger = spec(
        TriggerEventKind::PlayerAction(PlayerAction::TapPermanent),
        TriggerSubject::Any,
    );
    trigger.controller_scope = TriggerControllerScope::SourceController;
    trigger.object_filter = Some(predicate);
    Ok(NodeTrigger::single(trigger, true))
}

fn untapped(filter: &ir::ObjectFilter) -> bool {
    matches!(filter, ir::ObjectFilter::Not(inner) if matches!(inner.as_ref(), ir::ObjectFilter::Tapped))
}

fn reads_tapped(predicate: &ObjectPredicate) -> bool {
    *predicate == ObjectPredicate::Tapped || predicate.children().iter().any(reads_tapped)
}

/// A card play: a land play, or a cast of a card (rules 601.1a and 701.18b).
fn card_observer(event: TriggerEventKind, scope: TriggerControllerScope) -> TriggerSpec {
    let mut observer = spec(event, TriggerSubject::Any);
    observer.controller_scope = scope;
    observer.observation_condition = Some(TriggerObservationCondition::CardPlayed);
    observer
}

/// The play's usage record holds no source zone beside the land itself. Each
/// play fires until the event owner reads the "if it wasn't the first land"
/// clause.
fn land_play(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    players: &ir::PlayerSet,
    objects: Option<&ir::ObjectFilter>,
) -> Lowered<NodeTrigger> {
    let scope = battlefield_observer_scope(lowering, event, players)?;
    let refused = NodeCapability::Engine("land that a play observation does not name");
    let Some(objects) = objects else {
        return Err(lowering.refuse(TYPE, event, refused));
    };
    let mut observer = card_observer(TriggerEventKind::LandPlayed, scope);
    if !matches!(objects, ir::ObjectFilter::CardType(CardType::Land)) {
        let lowered = lowering.field("objects", |lowering| {
            filter::lower_reading(
                lowering,
                &mut Scope::default(),
                filter::Reads {
                    source: true,
                    ..filter::Reads::default()
                },
                objects,
            )
        })?;
        let Some((_, predicate)) =
            targets::matching(vizier_content_magic::TargetObjectDomain::Permanent, lowered)
        else {
            return Err(lowering.refuse(TYPE, event, refused));
        };
        observer.object_filter = Some(predicate);
    }
    Ok(NodeTrigger::single(observer, true))
}

/// "Whenever you play a land from exile", "not from your hand", or a card from
/// exile. `both` adds the cast of a spell that is a card.
fn play_from(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    players: &ir::PlayerSet,
    objects: Option<&ir::ObjectFilter>,
    (mark, both): (TriggerObservationCondition, bool),
) -> Lowered<NodeTrigger> {
    let scope = battlefield_observer_scope(lowering, event, players)?;
    // "A card from exile" names every card there, which the mark of the play
    // already states.
    if !matches!(
        objects,
        None | Some(ir::ObjectFilter::Any | ir::ObjectFilter::CardType(CardType::Land))
    ) && (mark != TriggerObservationCondition::CardPlayedFromExile
        || !objects.is_some_and(any_exiled_card))
    {
        return Err(lowering.refuse(
            TYPE,
            event,
            NodeCapability::Engine("land that a play observation does not name"),
        ));
    }
    let mut land = card_observer(TriggerEventKind::LandPlayed, scope);
    land.observation_condition = Some(mark.clone());
    let mut trigger = NodeTrigger::single(land, true);
    if both {
        let mut cast = card_observer(TriggerEventKind::SpellCast, scope);
        cast.object_filter = Some(TargetSpecPredicate::Spell);
        cast.observation_condition = Some(mark);
        trigger.alternatives.push(cast);
    }
    Ok(trigger)
}

fn any_exiled_card(filter: &ir::ObjectFilter) -> bool {
    matches!(filter, ir::ObjectFilter::InSet(set) if matches!(
        set.as_ref(),
        ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Exile),
            kind: ir::ObjectKind::Card,
            filter: ir::ObjectFilter::Any,
        }
    ))
}

/// "Whenever you play a card" is two observers, one for each way to play.
/// A cast copy of a card is no card.
fn card_play(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    players: &ir::PlayerSet,
    objects: Option<&ir::ObjectFilter>,
) -> Lowered<NodeTrigger> {
    let scope = battlefield_observer_scope(lowering, event, players)?;
    if scope != TriggerControllerScope::SourceController {
        return Err(lowering.refuse(
            "PlayerSet",
            players,
            NodeCapability::Slot("player who played a card"),
        ));
    }
    if !matches!(objects, None | Some(ir::ObjectFilter::Any)) {
        return Err(lowering.refuse(
            TYPE,
            event,
            NodeCapability::Engine("land that a play observation does not name"),
        ));
    }
    let mut cast = card_observer(TriggerEventKind::SpellCast, scope);
    cast.object_filter = Some(TargetSpecPredicate::Spell);
    let mut trigger = NodeTrigger::single(card_observer(TriggerEventKind::LandPlayed, scope), true);
    trigger.alternatives.push(cast);
    Ok(trigger)
}

/// "If it wasn't the first land you played this turn": the ordinal of a play
/// cannot change before the ability resolves (rule 603.4), and the observer
/// of an unmarked land play skips the first land of its controller.
pub(super) fn later_land_play(
    lowering: &mut Lowering,
    condition: &ir::Condition,
    trigger: &mut NodeTrigger,
) -> Lowered<Option<Program>> {
    let not_first = matches!(condition, ir::Condition::ObjectMatches {
        object: ir::ObjectRef::EventSubject,
        filter: ir::ObjectFilter::Not(inner),
    } if matches!(inner.as_ref(),
        ir::ObjectFilter::State(ir::ObjectState::FirstLandPlayedThisTurn)));
    if !not_first
        || !trigger.alternatives.is_empty()
        || trigger.spec.controller_scope != TriggerControllerScope::SourceController
    {
        return Err(lowering.refuse(
            "Condition",
            condition,
            NodeCapability::Engine("land play after the first one"),
        ));
    }
    trigger.spec.observation_condition = None;
    Ok(None)
}

/// The life observers of an opponent or of any player. "You" keeps its arm in
/// the event owner. The body can read the amount of the change, and no
/// binding names the player (rules 118.3 and 119.9).
fn other_life(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    kind: TriggerEventKind,
    players: &ir::PlayerSet,
    objects: Option<&ir::ObjectFilter>,
) -> Lowered<Option<NodeTrigger>> {
    if objects.is_some()
        || !matches!(
            scope_of(players),
            Some(TriggerControllerScope::Any | TriggerControllerScope::OpponentOfSourceController)
        )
    {
        return Ok(None);
    }
    let scope = observer_scope(lowering, event, players)?;
    let mut trigger = spec(kind, TriggerSubject::Any);
    trigger.controller_scope = scope;
    Ok(Some(NodeTrigger::single(trigger, true)))
}
