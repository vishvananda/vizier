//! Observe each action that a player performed once, at its commit (CR 603.2).
//!
//! Scry and proliferate leave no other record of who did them, so their
//! instructions commit `KeywordActionPerformed`. The other actions read the
//! record that their one commit point already writes. Manifest dread keeps
//! only the public graveyard arrivals for observers that read the group.
//!
//! Work for each committed event: one classification of the event, then one
//! pass over the battlefield's abilities only when the event is an action
//! that an ability of the pack watches.

use smallvec::SmallVec;
use vizier_content_magic::{
    AbilityDefinition, AbilityZone, PlayerAction, SourceTapCondition, TargetObjectDomain,
    TargetPredicate, TriggerActivationCostFilter, TriggerActivationKindFilter,
    TriggerControllerScope, TriggerEventKind, TriggerObservationCondition, TriggerSubject,
};
use vizier_core::{ObjectId, PlayerId};

use super::EngineFault;
use super::query::RulesQuery;
use super::query_environment::RulesEnvironment;
use super::triggers::ObservedTrigger;
use crate::CardPack;
use crate::state::{
    CardSubstrate, CommittedEvent, DesignationState, EXERTED_DESIGNATION, GameInt,
    MONARCH_DESIGNATION, MagicEventKind, MagicState, ObjectReference, ObjectRole, ObjectState,
    PerformedKeywordAction, PlayerParticipation, RegionId, Representation, RulesSource,
    SOLVED_DESIGNATION, StackChoices, TypedValue, ZoneKind, ZoneTransition,
};

/// One action of one player that the committed event completes.
#[derive(Clone, Copy)]
struct Performed {
    player: PlayerId,
    action: PlayerAction,
    /// The event object, for an action that has one.
    object: Option<ObjectId>,
    /// The spell or ability whose targets still have to show a crime.
    crime_of: Option<ObjectId>,
    /// The mana that this cast adds to what the player expended.
    spent: i64,
    /// The result of the roll, the cards looked at or the counters gotten.
    amount: Option<i64>,
}

impl Performed {
    const fn new(player: PlayerId, action: PlayerAction) -> Self {
        Self {
            player,
            action,
            object: None,
            crime_of: None,
            spent: 0,
            amount: None,
        }
    }
}

/// Appends the observed triggers. `writes` receives the once-each-turn marks,
/// after the marks that earlier observers of this event wrote.
pub(super) fn collect(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    pack: &CardPack,
    event: &CommittedEvent,
    output: &mut Vec<ObservedTrigger>,
    writes: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    // A position setup is not an action of a player.
    // Some acts have no flag: the card that moves or the record of the act
    // tells of it.
    let unflagged = match &event.kind {
        MagicEventKind::ZoneChanged(batch) => batch.transitions.iter().any(|transition| {
            set_in_motion(state, pack, transition).is_some()
                || planeswalked(state, pack, transition).is_some()
        }),
        MagicEventKind::KeywordActionPerformed { action, .. } => matches!(
            *action,
            PerformedKeywordAction::ChaosEnsues
                | PerformedKeywordAction::RollPlanarDie
                | PerformedKeywordAction::Counter
                | PerformedKeywordAction::GiveGift
                | PerformedKeywordAction::Discover
                | PerformedKeywordAction::TurnPermanentFaceUp
        ),
        _ => false,
    };
    if !(pack.watches_any_player_action() || unflagged)
        || event.provenance.source == RulesSource::Rule(super::puzzle::SETUP_RULE)
        || (!crate::state::verifying_memos()
            && super::graveyard_watchers::none_waits(state, pack)
            && state.has_observer_free_battlefield(
                state.active_game_id(),
                pack.catalog(),
                queries.rules,
            ))
    {
        return Ok(());
    }
    let mut performed = performed(state, pack, &event.kind);
    performed.retain(|action| {
        !action.action.has_release_flag() || pack.watches_player_action(action.action)
    });
    let solved =
        solved_case(&event.kind).filter(|_| pack.watches_player_action(PlayerAction::SolveCase));
    if performed.is_empty() && solved.is_none() {
        return Ok(());
    }
    let query = queries
        .for_flow(state, state.active_flow_address())
        .map_err(|_| EngineFault::ZoneTriggerRegion)?;
    // The player who solves a Case is the one who controls it now, after
    // every control effect (rules 109.4 and 719.3).
    if let Some(case) = solved {
        let player = query.controller(case).ok_or(EngineFault::TriggerPlayer)?;
        performed.push(Performed {
            object: Some(case),
            ..Performed::new(player, PlayerAction::SolveCase)
        });
    }
    // Test each crime at most once, and only when an ability waits for one.
    let mut crimes: SmallVec<[Option<bool>; 2]> = smallvec::smallvec![None; performed.len()];
    let battlefield = query.location(ZoneKind::Battlefield, None);
    for source in query.battlefield_ability_sources(battlefield) {
        let Some(object) = query.object(*source) else {
            continue;
        };
        let ObjectRole::Permanent(permanent) = &object.role else {
            continue;
        };
        if permanent.phased_out {
            continue;
        }
        let current = query
            .current_characteristics_shared(*source)
            .map_err(|_| EngineFault::Characteristics)?;
        let controller = current.controller.ok_or(EngineFault::TriggerPlayer)?;
        for (action, crime) in performed.iter().zip(&mut crimes) {
            for ability in super::combat_trigger_definitions::current_instances(
                query,
                *source,
                TriggerEventKind::PlayerAction(action.action),
                &current.abilities,
            )? {
                if !ability
                    .active_zones
                    .zones
                    .contains(&AbilityZone::Battlefield)
                {
                    continue;
                }
                let observer = (ability, *source, controller);
                observe(query, observer, (*action, crime), event, (output, writes))?;
            }
        }
    }
    if let MagicEventKind::ZoneChanged(batch) = &event.kind {
        for transition in &batch.transitions {
            departed_plane(query, transition, event, output)?;
        }
    }
    // A face-up scheme or plane watches from the command zone (rules 901.7 and
    // 904.8). The work is linear in the sources there and in their abilities.
    for source in super::triggers::step_sources::command_zone(query) {
        let Some((controller, definition)) = super::variant_deck::command_source(query, source)
        else {
            continue;
        };
        let face = query
            .pack
            .default_face(definition)
            .ok_or(EngineFault::AbilityDefinition)?;
        for (action, crime) in performed.iter().zip(&mut crimes) {
            let kind = TriggerEventKind::PlayerAction(action.action);
            for ability in face
                .abilities
                .iter()
                .filter_map(|id| query.pack.catalog().ability(*id))
                .filter(|ability| {
                    ability.active_zones.zones.contains(&AbilityZone::Command)
                        && ability
                            .trigger
                            .as_ref()
                            .is_some_and(|trigger| trigger.observes(kind))
                })
            {
                let observer = (ability, source, controller);
                observe(query, observer, (*action, crime), event, (output, writes))?;
            }
        }
    }
    for (action, crime) in performed.iter().zip(&mut crimes) {
        let kind = TriggerEventKind::PlayerAction(action.action);
        for watcher in super::graveyard_watchers::watching(query, kind)? {
            let observer = (watcher.ability, watcher.object, watcher.controller);
            observe(query, observer, (*action, crime), event, (output, writes))?;
        }
    }
    Ok(())
}

/// Observe one act for one ability of one source. `crime` keeps the answer of
/// the one test of a crime for this act.
fn observe(
    query: RulesQuery<'_>,
    (ability, source, controller): (&AbilityDefinition, ObjectId, PlayerId),
    (action, crime): (Performed, &mut Option<bool>),
    event: &CommittedEvent,
    (output, writes): (&mut Vec<ObservedTrigger>, &mut Vec<MagicEventKind>),
) -> Result<(), EngineFault> {
    if !matches(query, ability, source, controller, action)? {
        return Ok(());
    }
    if let Some(stack) = action.crime_of {
        let committed = match *crime {
            Some(known) => known,
            None => *crime.insert(commits_crime(query, stack)?),
        };
        if !committed {
            return Ok(());
        }
    }
    let mut captured = if super::event_members::keeps(ability) {
        let MagicEventKind::KeywordActionPerformed {
            action: PerformedKeywordAction::ManifestDread,
            object,
            other,
            ..
        } = &event.kind
        else {
            return Err(EngineFault::ZoneTriggerMissingMetadata);
        };
        let mut group = super::event_members::capture(
            object
                .iter()
                .chain(other)
                .copied()
                .map(ObjectReference::Live),
        )?;
        // Keep the participant even for an empty group. They identify the
        // graveyard, independently of who controls the ability at resolution.
        group.insert(0, TypedValue::Player(action.player));
        group
    } else {
        Vec::new()
    };
    super::trigger_event_values::add_event_player(
        query.pack.catalog(),
        ability,
        TriggerEventKind::PlayerAction(action.action),
        Some(action.player),
        &mut captured,
    )?;
    if let Some(amount) = action.amount
        && super::damage_triggers::captures_event_amount(query.pack.catalog(), ability)
    {
        captured.push(TypedValue::Integer(GameInt::new(amount)));
    }
    // "Put a counter on it": the permanent that the player turned face up.
    if action.action == PlayerAction::TurnFaceUp {
        let object = action
            .object
            .ok_or(EngineFault::ZoneTriggerMissingMetadata)?;
        captured.push(TypedValue::Object(ObjectReference::Live(object)));
    }
    let watcher = ObjectReference::Live(source);
    if !super::trigger_once_each_turn::event_holds(query, &watcher, controller, ability)? {
        return Ok(());
    }
    for _ in 0..super::trigger_once_each_turn::admit(query, source, ability, writes)? {
        output.push(ObservedTrigger {
            address: query.address(),
            ability: ability.clone(),
            source: ObjectReference::Live(source),
            controller,
            caused_by: event.sequence,
            captured: captured.clone(),
        });
    }
    Ok(())
}

fn performed(
    state: &MagicState,
    pack: &CardPack,
    kind: &MagicEventKind,
) -> SmallVec<[Performed; 2]> {
    let mut performed = SmallVec::new();
    match kind {
        MagicEventKind::KeywordActionPerformed {
            player,
            action,
            amount,
            object,
            ..
        } => {
            let count = i64::try_from(*amount).ok();
            let (action, amount) = match action {
                PerformedKeywordAction::Scry => (PlayerAction::Scry, count),
                PerformedKeywordAction::Proliferate => (PlayerAction::Proliferate, None),
                PerformedKeywordAction::RingTempts => (PlayerAction::RingTempts, None),
                PerformedKeywordAction::RollDie => {
                    // A natural 20 is a die that shows 20 (rule 706.2).
                    if count == Some(20) {
                        performed.push(Performed::new(*player, PlayerAction::RollNatural20));
                    }
                    (PlayerAction::RollDie, count)
                }
                PerformedKeywordAction::RollHighestNatural => {
                    (PlayerAction::RollHighestNatural, None)
                }
                PerformedKeywordAction::SearchLibrary => (PlayerAction::SearchLibrary, None),
                PerformedKeywordAction::ManifestDread => (PlayerAction::ManifestDread, None),
                PerformedKeywordAction::Clash => (PlayerAction::Clash, count),
                PerformedKeywordAction::WinClash => (PlayerAction::WinClash, None),
                PerformedKeywordAction::PayCumulativeUpkeep => {
                    (PlayerAction::PayCumulativeUpkeep, None)
                }
                PerformedKeywordAction::DeclineCumulativeUpkeep => {
                    (PlayerAction::DeclineCumulativeUpkeep, None)
                }
                PerformedKeywordAction::ChaosEnsues => (PlayerAction::ChaosEnsues, None),
                // Rule 901.9d: a roll of the planar die is a die roll with
                // no number.
                PerformedKeywordAction::RollPlanarDie => {
                    performed.push(Performed::new(*player, PlayerAction::RollPlanarDie));
                    if *amount == super::planar_die::BLANK {
                        performed.push(Performed::new(*player, PlayerAction::RollPlanarBlank));
                    }
                    (PlayerAction::RollDie, None)
                }
                PerformedKeywordAction::Counter => (PlayerAction::CounterSpell, None),
                PerformedKeywordAction::GiveGift => (PlayerAction::GiveGift, None),
                PerformedKeywordAction::Discover => (PlayerAction::Discover, count),
                PerformedKeywordAction::TurnPermanentFaceUp => (PlayerAction::TurnFaceUp, None),
                PerformedKeywordAction::BottomWhileScry => {
                    (PlayerAction::BottomWhileScrying, count)
                }
                // An act of one object on another has its own observer.
                PerformedKeywordAction::Crew
                | PerformedKeywordAction::Saddle
                | PerformedKeywordAction::Enlist
                | PerformedKeywordAction::Explore
                | PerformedKeywordAction::Connive
                | PerformedKeywordAction::Fight
                | PerformedKeywordAction::Evolve
                | PerformedKeywordAction::Teamwork
                | PerformedKeywordAction::Train
                | PerformedKeywordAction::PayEcho
                | PerformedKeywordAction::VisitAttraction
                | PerformedKeywordAction::PlayLandFromExile
                | PerformedKeywordAction::PlayLandElsewhere
                | PerformedKeywordAction::LoseNoncreatureToOpponent
                | PerformedKeywordAction::LoseCreatureSpellToOpponent
                | PerformedKeywordAction::UsePlayPermission => return performed,
            };
            performed.push(Performed {
                object: *object,
                amount,
                ..Performed::new(*player, action)
            });
        }
        // Surveil 0 is no surveil event (CR 701.25c).
        MagicEventKind::Surveilled {
            player,
            requested,
            looked,
            ..
        } if *requested > 0 => {
            performed.push(Performed {
                amount: i64::try_from(*looked).ok(),
                ..Performed::new(*player, PlayerAction::Surveil)
            });
        }
        MagicEventKind::ObjectDesignationsChanged {
            object,
            before,
            after,
        } => {
            // A permanent can be exerted again (CR 701.43b): each exert adds
            // one designation, and expiry only removes them.
            if let Some(player) = new_exerter(before, after) {
                performed.push(Performed {
                    object: Some(*object),
                    ..Performed::new(player, PlayerAction::Exert)
                });
            }
        }
        // Each temptation writes a new record, also for the same creature.
        MagicEventKind::PlayerDesignationsChanged {
            player,
            before,
            after,
            ..
        } => {
            if let Some(object) = new_ring_bearer(before, after) {
                performed.push(Performed {
                    object: Some(object),
                    ..Performed::new(*player, PlayerAction::ChooseRingBearer)
                });
            }
            // The monarch who stays the monarch changes no record.
            if !is_monarch(before) && is_monarch(after) {
                performed.push(Performed::new(*player, PlayerAction::BecomeMonarch));
            }
        }
        // The record of a called flip says who won it. An uncalled flip has
        // no winner (rule 705.2).
        MagicEventKind::CalledCoinFlip(flip) => {
            let action = if flip.won() {
                PlayerAction::WinCoinFlip
            } else {
                PlayerAction::LoseCoinFlip
            };
            performed.push(Performed::new(flip.player, action));
        }
        // A concession is a loss (CR 104.3a). Another way to leave is not.
        MagicEventKind::ParticipationChanged {
            player,
            before: PlayerParticipation::Playing,
            after: PlayerParticipation::Lost { .. } | PlayerParticipation::Conceded { .. },
            ..
        } => performed.push(Performed::new(*player, PlayerAction::LoseGame)),
        MagicEventKind::DungeonProgressChanged {
            player,
            before,
            after,
            ..
        } if after.completed.len() > before.completed.len() => {
            performed.push(Performed::new(*player, PlayerAction::CompleteDungeon));
        }
        MagicEventKind::PlayerCounterChanged {
            player,
            kind,
            before,
            after,
            ..
        } if *kind == super::counter_kind::ENERGY_COUNTER && after > before => {
            performed.push(Performed {
                amount: Some(after.get().saturating_sub(before.get())),
                ..Performed::new(*player, PlayerAction::GetEnergy)
            });
        }
        MagicEventKind::PermanentChanged {
            object,
            before,
            after,
            tapped_by: Some(player),
        } if !before.tapped && after.tapped => {
            performed.push(Performed {
                object: Some(*object),
                ..Performed::new(*player, PlayerAction::TapPermanent)
            });
        }
        // Count only a library, including one with zero or one card
        // (701.24e). Reordering a graveyard shares the permutation event.
        MagicEventKind::RegionShuffled(shuffle) => {
            performed.extend(
                library_owner(state, shuffle.region)
                    .map(|player| Performed::new(player, PlayerAction::ShuffleLibrary)),
            );
        }
        MagicEventKind::ObjectCreated { object, .. } => {
            if let Some(player) = token_creator(object) {
                performed.push(Performed {
                    object: Some(object.id),
                    ..Performed::new(player, PlayerAction::CreateToken)
                });
            }
            performed.extend(targeted_announcement(object));
            performed.extend(modal_announcement(object));
        }
        // A spell that was already a spell is not cast again.
        MagicEventKind::ZoneChanged(batch) => {
            for transition in &batch.transitions {
                performed.extend(set_in_motion(state, pack, transition));
                performed.extend(planeswalked(state, pack, transition));
                if matches!(transition.last_known.object.role, ObjectRole::Spell(_)) {
                    continue;
                }
                performed.extend(super::player_facts::spent_on_spell(transition).map(
                    |(player, spent)| Performed {
                        spent,
                        ..Performed::new(player, PlayerAction::Expend)
                    },
                ));
                for row in &transition.successors {
                    if matches!(row.object.role, ObjectRole::Spell(_)) {
                        performed.extend(targeted_announcement(&row.object));
                        performed.extend(modal_announcement(&row.object));
                    }
                }
            }
        }
        // A triggered ability takes its modes and first targets as it is put
        // on the stack. A later change of targets is no new crime.
        MagicEventKind::StackChoicesChanged { object, before, .. } => {
            if let Some(object) = state.objects().get(*object)
                && let ObjectRole::StackAbility(ability) = &object.role
            {
                if before.target_groups.is_empty()
                    && super::trigger_placement::takes_targets_after_placement(pack, ability)
                {
                    performed.extend(targeted_announcement(object));
                }
                // A mode with no target is a chosen mode too.
                if before.modes.is_empty()
                    && super::trigger_placement::controller_chooses_modes(pack, ability)
                {
                    performed.extend(modal_announcement(object));
                }
            }
        }
        _ => {}
    }
    performed
}

/// Whether this change is one in which a player planeswalks.
pub(super) fn is_planeswalk(
    state: &MagicState,
    pack: &CardPack,
    transition: &ZoneTransition,
) -> bool {
    planeswalked(state, pack, transition).is_some()
}

/// A plane card that turns face up is the plane that a player planeswalked to
/// (rules 701.31b and 701.31d). It leaves the deck of that player, or it is
/// the face-up plane that turns up again, for the planar controller.
fn planeswalked(
    state: &MagicState,
    pack: &CardPack,
    transition: &ZoneTransition,
) -> Option<Performed> {
    let face_up = transition
        .successors
        .iter()
        .find(|row| super::variant_deck::deck_owner(state, row.object.location).is_none())?;
    super::variant_deck::plane(pack, &transition.last_known.object)?;
    let player =
        super::variant_deck::deck_owner(state, transition.from.location).or_else(|| {
            let game = face_up.object.game;
            let turn = state
                .active_or_enclosing_flow(game)?
                .flow()
                .turn
                .player
                .id();
            crate::state::variant_deck::planar_controller(state, game, turn)
        })?;
    Some(Performed {
        object: Some(face_up.object.id),
        ..Performed::new(player, PlayerAction::Planeswalk)
    })
}

/// "When you planeswalk away from" a plane (rule 701.31d): the plane that was
/// face up went back to a deck or left the game, so its ability is read as the
/// card last existed. The work is linear in its abilities.
fn departed_plane(
    query: RulesQuery<'_>,
    transition: &ZoneTransition,
    event: &CommittedEvent,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let was_face_up = transition.from.location == query.location(ZoneKind::Command, None)
        && matches!(transition.last_known.object.role, ObjectRole::ZoneCard);
    if !was_face_up {
        return Ok(());
    }
    let Some(definition) = super::variant_deck::plane(query.pack, &transition.last_known.object)
    else {
        return Ok(());
    };
    let face = query
        .pack
        .default_face(definition)
        .ok_or(EngineFault::AbilityDefinition)?;
    let Some(controller) = super::variant_deck::planar_controller(query) else {
        return Ok(());
    };
    let kind = TriggerEventKind::PlayerAction(PlayerAction::PlaneswalkAway);
    for ability in face
        .abilities
        .iter()
        .filter_map(|id| query.pack.catalog().ability(*id))
        .filter(|ability| {
            ability.active_zones.zones.contains(&AbilityZone::Command)
                && ability
                    .trigger
                    .as_ref()
                    .is_some_and(|trigger| trigger.observes(kind))
        })
    {
        output.push(ObservedTrigger {
            address: query.address(),
            ability: ability.clone(),
            source: ObjectReference::LastKnown(transition.last_known.id),
            controller,
            caused_by: event.sequence,
            captured: Vec::new(),
        });
    }
    Ok(())
}

/// A card that leaves a deck of the command zone turns face up: its owner set
/// that scheme in motion (rule 701.32b). A plane card is no scheme.
fn set_in_motion(
    state: &MagicState,
    pack: &CardPack,
    transition: &ZoneTransition,
) -> Option<Performed> {
    let owner = super::variant_deck::deck_owner(state, transition.from.location)?;
    let face_up = transition
        .successors
        .iter()
        .find(|row| super::variant_deck::deck_owner(state, row.object.location).is_none())?;
    super::variant_deck::scheme(pack, &transition.last_known.object)?;
    Some(Performed {
        object: Some(face_up.object.id),
        ..Performed::new(owner, PlayerAction::SetSchemeInMotion)
    })
}

fn is_monarch(records: &[DesignationState]) -> bool {
    records
        .iter()
        .any(|record| record.kind == MONARCH_DESIGNATION)
}

fn library_owner(state: &MagicState, region: RegionId) -> Option<PlayerId> {
    super::query::active_game(state)
        .players
        .iter()
        .find(|(_, player)| player.regions.library == region)
        .map(|(id, _)| *id)
}

fn new_exerter(before: &[DesignationState], after: &[DesignationState]) -> Option<PlayerId> {
    after
        .iter()
        .filter(|record| record.kind == EXERTED_DESIGNATION)
        .find(|record| !before.contains(record))
        .and_then(|record| match record.value {
            TypedValue::Player(player) => Some(player),
            _ => None,
        })
}

fn new_ring_bearer(before: &[DesignationState], after: &[DesignationState]) -> Option<ObjectId> {
    crate::state::ring::bearer(after).filter(|_| {
        after
            .iter()
            .any(|record| record.kind == crate::state::ring::BEARER && !before.contains(record))
    })
}

/// The player who creates a token is its owner (CR 111.2).
fn token_creator(object: &ObjectState) -> Option<PlayerId> {
    if !matches!(object.role, ObjectRole::Permanent(_)) {
        return None;
    }
    let Representation::CardLike(card) = &object.representation else {
        return None;
    };
    if let CardSubstrate::Token { owner, .. } = &card.substrate {
        Some(*owner)
    } else {
        None
    }
}

fn targeted_announcement(object: &ObjectState) -> Option<Performed> {
    let (player, choices): (PlayerId, &StackChoices) = super::crime_audit::announced(object)?;
    choices.targets().next()?;
    Some(Performed {
        crime_of: Some(object.id),
        ..Performed::new(player, PlayerAction::CommitCrime)
    })
}

/// A player faces a dilemma as they choose one or more modes of a spell or
/// ability. A copy chooses none.
fn modal_announcement(object: &ObjectState) -> Option<Performed> {
    let (player, choices): (PlayerId, &StackChoices) = super::crime_audit::announced(object)?;
    (!choices.modes.is_empty()).then(|| Performed::new(player, PlayerAction::FaceDilemma))
}

/// The Case that the event solved. A Case is solved once.
fn solved_case(kind: &MagicEventKind) -> Option<ObjectId> {
    let MagicEventKind::ObjectDesignationsChanged {
        object,
        before,
        after,
    } = kind
    else {
        return None;
    };
    newly_solved(before, after).then_some(*object)
}

fn newly_solved(before: &[DesignationState], after: &[DesignationState]) -> bool {
    let solved = |records: &[DesignationState]| {
        records.iter().any(|record| {
            record.kind == SOLVED_DESIGNATION && record.value == TypedValue::Bool(true)
        })
    };
    !solved(before) && solved(after)
}

fn commits_crime(query: RulesQuery<'_>, stack: ObjectId) -> Result<bool, EngineFault> {
    let object = query.object(stack).ok_or(EngineFault::StackObject)?;
    let (player, choices) =
        super::crime_audit::announced(object).ok_or(EngineFault::StackObject)?;
    super::crime_audit::targets_opponent(query, player, choices)
        .map_err(|_| EngineFault::TriggerPlayer)
}

/// Refuse any trigger axis that this observer does not evaluate. The boundary
/// applies intervening conditions to every observed trigger.
fn matches(
    query: RulesQuery<'_>,
    ability: &AbilityDefinition,
    source: ObjectId,
    controller: PlayerId,
    performed: Performed,
) -> Result<bool, EngineFault> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(EngineFault::ZoneTriggerMissingMetadata)?;
    // "One or more tokens": one trigger for the tokens of one change.
    let grouped = trigger.subject == TriggerSubject::SimultaneousMatching
        && performed.action == PlayerAction::CreateToken;
    // "This enchantment's cumulative upkeep": the act names its permanent.
    let about_source = trigger.subject == TriggerSubject::Source
        && matches!(
            performed.action,
            PlayerAction::PayCumulativeUpkeep
                | PlayerAction::DeclineCumulativeUpkeep
                | PlayerAction::SetSchemeInMotion
                | PlayerAction::Planeswalk
        );
    if trigger.subject != TriggerSubject::Any && !grouped && !about_source
        || trigger.step.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.activation_cost_filter != TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != TriggerActivationKindFilter::Any
        || trigger.exclude_source
        || !trigger.captures.is_empty()
            && !vizier_content_magic::event_members::manifest_dread(trigger)
        || !matches!(
            (performed.action, &trigger.observation_condition),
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
                    | PlayerAction::TapPermanent
                    | PlayerAction::RollDie
                    | PlayerAction::RingTempts
                    | PlayerAction::ChooseRingBearer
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
                    | PlayerAction::GiveGift
                    | PlayerAction::Discover
                    | PlayerAction::RollPlanarDie
                    | PlayerAction::RollPlanarBlank
                    | PlayerAction::TurnFaceUp,
                None | Some(TriggerObservationCondition::OnlyOnceEachTurn)
            ) | (
                PlayerAction::Expend,
                Some(TriggerObservationCondition::ManaSpentReaches(_))
            )
        )
    {
        return Err(EngineFault::TriggerConditionProgramUnhandled);
    }
    let player_matches = match trigger.controller_scope {
        TriggerControllerScope::Any => true,
        TriggerControllerScope::SourceController => controller == performed.player,
        TriggerControllerScope::OpponentOfSourceController => {
            query.players_are_opponents(controller, performed.player)
        }
        TriggerControllerScope::AttachedController => {
            query.attached_player(source) == Some(performed.player)
        }
        TriggerControllerScope::ChosenPlayer => {
            return Err(EngineFault::TriggerConditionProgramUnhandled);
        }
    };
    // A player who has left puts no ability on the stack (CR 800.4a).
    if !player_matches
        || performed.action == PlayerAction::LoseGame && controller == performed.player
    {
        return Ok(false);
    }
    // The total crosses the number in this cast (rule 700.14). The history
    // records the cast after its observers.
    if let Some(TriggerObservationCondition::ManaSpentReaches(amount)) =
        trigger.observation_condition
    {
        let before = super::player_facts::expended(query, performed.player);
        let amount = i64::from(amount);
        return Ok(before < amount && amount <= before.saturating_add(performed.spent));
    }
    if about_source && performed.object != Some(source) {
        return Ok(false);
    }
    match (trigger.object_filter.as_ref(), performed.object) {
        (None, _) => Ok(true),
        (Some(predicate), Some(object)) => object_matches(
            query,
            (ability.id, source, controller),
            predicate,
            &ObjectReference::Live(object),
        ),
        (Some(_), None) => Err(EngineFault::TriggerConditionProgramUnhandled),
    }
}

/// Whether the object of an observed act satisfies a filter of the trigger.
pub(super) fn object_matches(
    query: RulesQuery<'_>,
    (ability, source, controller): (vizier_content_magic::AbilityDefId, ObjectId, PlayerId),
    filter: &TargetPredicate,
    object: &ObjectReference,
) -> Result<bool, EngineFault> {
    match (filter, object) {
        (TargetPredicate::PermanentTypes(types), ObjectReference::Live(object))
            if !types.is_empty() =>
        {
            let current = query
                .current_characteristics_shared(*object)
                .map_err(|_| EngineFault::Characteristics)?;
            Ok(types
                .iter()
                .any(|card_type| current.type_line.card_types.contains(card_type)))
        }
        (
            TargetPredicate::ObjectMatching {
                domain: TargetObjectDomain::Permanent,
                predicate,
                inputs,
            },
            object,
        ) => {
            let source = ObjectReference::Live(source);
            let substitutions = super::text_words::ability_substitutions(query, &source, ability);
            Ok(super::query::bound_predicate_holds(
                query,
                controller,
                Some(&source),
                object,
                (predicate, inputs.as_slice()),
                &substitutions,
            ))
        }
        (_, ObjectReference::Live(_) | ObjectReference::LastKnown(_)) => {
            Err(EngineFault::TriggerConditionProgramUnhandled)
        }
    }
}
