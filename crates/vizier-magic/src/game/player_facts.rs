//! What a player is or has done this turn. Each act is recorded once from its
//! committed event, only for a pack with a program that reads player facts. A
//! query is one pass over the facts of the turn.
#![forbid(clippy::wildcard_enum_match_arm)]

use smallvec::SmallVec;
use vizier_content_magic::PermanentType;
use vizier_core::PlayerId;
use vizier_rules::{PlayerFact, TurnWindow};

use super::EngineFault;
use super::query::RulesQuery;
use crate::state::{
    ATTACKED_PLAYER, CastMethod, DamageEvent, DamageRecipient, DamageSourceAssignment,
    DiscardCause, FlowId, GameInstanceId, GameInt, HistoryFactKind, HistoryObservation,
    HistoryObservationKind, MagicEventKind, MagicState, ManaKind, ObjectRole,
    PerformedKeywordAction, PhaseKind, PlayerParticipation, PlayerTally, StepKind, TurnId,
    TypedValue, ZoneChangeBatch, ZoneKind, ZoneMoveReason, ZoneTransition,
};

type Observations = super::turn_history::GameObservations;

/// A designation reads as zero or one; an act reads as its total this turn,
/// and commander casts as their total this game.
pub(super) fn read(query: RulesQuery<'_>, player: PlayerId, fact: PlayerFact) -> Option<i64> {
    query.player(player)?;
    let (tally, amounts) = match fact {
        PlayerFact::CommanderCasts => return commander_casts(query, player),
        PlayerFact::PlayersWhoLost => return players_who_lost(query),
        PlayerFact::UnspentMana => return unspent(query, player, None),
        PlayerFact::UnspentWhiteMana => return unspent(query, player, Some(ManaKind::White)),
        PlayerFact::UnspentBlueMana => return unspent(query, player, Some(ManaKind::Blue)),
        PlayerFact::UnspentBlackMana => return unspent(query, player, Some(ManaKind::Black)),
        PlayerFact::UnspentRedMana => return unspent(query, player, Some(ManaKind::Red)),
        PlayerFact::UnspentGreenMana => return unspent(query, player, Some(ManaKind::Green)),
        PlayerFact::UnspentColorlessMana => {
            return unspent(query, player, Some(ManaKind::Colorless));
        }
        PlayerFact::SpellsCastThisGame => {
            return Some(game_total(query, player, PlayerTally::SpellsCastInGame));
        }
        PlayerFact::LifeGainedThisGame => {
            return Some(game_total(query, player, PlayerTally::LifeGainedInGame));
        }
        PlayerFact::TurnsBegun => {
            // No turn change begins the first turn of the game.
            let first = super::starting_player::of(query)? == player;
            let later = game_total(query, player, PlayerTally::TurnsBegunInGame);
            return later.checked_add(i64::from(first));
        }
        PlayerFact::LandsPlayed => {
            let usage = &query.player(player)?.turn_usage;
            return Some(if usage.turn == query.active_flow().turn.turn {
                usage.lands_played.get()
            } else {
                0
            });
        }
        PlayerFact::LifeGainEvents => return super::infusion::events(query, player),
        PlayerFact::StartingPlayer => {
            return super::starting_player::of(query).map(|starting| i64::from(starting == player));
        }
        PlayerFact::InFirstCombatPhase => {
            let in_combat = query.active_flow().turn.phase == PhaseKind::Combat;
            let first = begun(query, PlayerTally::CombatPhaseBegun) <= 1;
            return Some(i64::from(in_combat && first));
        }
        PlayerFact::InFirstEndStep => {
            let in_end_step = query.active_flow().turn.step == Some(StepKind::End);
            let first = begun(query, PlayerTally::EndStepBegun) <= 1;
            return Some(i64::from(in_end_step && first));
        }
        PlayerFact::CountersOnCreatures => (PlayerTally::CountersOnCreatures, true),
        PlayerFact::PlusCountersOnCreatures => (PlayerTally::PlusCountersOnCreatures, true),
        PlayerFact::PlusCountersOnYourPermanents => {
            (PlayerTally::PlusCountersOnYourPermanents, true)
        }
        PlayerFact::PlusCountersOnYourCreatures => (PlayerTally::PlusCountersOnYourCreatures, true),
        PlayerFact::LoyaltyActivations => (PlayerTally::LoyaltyActivated, false),
        PlayerFact::Scries => (PlayerTally::Scried, false),
        PlayerFact::Surveils => (PlayerTally::Surveilled, false),
        PlayerFact::LibrarySearches => (PlayerTally::LibrarySearched, false),
        PlayerFact::Explorations => (PlayerTally::Explored, false),
        PlayerFact::CardsCycled => (PlayerTally::Cycled, false),
        PlayerFact::NoncreaturesDestroyedByOpponents => {
            (PlayerTally::NoncreatureDestroyedByOpponent, false)
        }
        PlayerFact::CreatureSpellsCounteredByOpponents => {
            (PlayerTally::CreatureSpellCounteredByOpponent, false)
        }
        PlayerFact::CardsPlayedFromExile => (PlayerTally::PlayedFromExile, false),
        PlayerFact::LandsPlayedOutsideHand => (PlayerTally::LandPlayedOutsideHand, false),
        PlayerFact::GraveyardAbilityActivations => (PlayerTally::GraveyardAbilityActivated, false),
        PlayerFact::ExhaustActivations => (PlayerTally::ExhaustActivated, false),
        PlayerFact::SixesRolled => (PlayerTally::RolledSix, false),
        PlayerFact::DiscardEvents => (PlayerTally::DiscardEvent, false),
        PlayerFact::NonlandDiscardEvents => (PlayerTally::NonlandDiscardEvent, false),
        PlayerFact::LandArrivalEvents => (PlayerTally::LandArrivalEvent, false),
        PlayerFact::DiceRolled => (PlayerTally::DieRolled, false),
        PlayerFact::FaceDownEntries => (PlayerTally::FaceDownEntry, false),
        PlayerFact::PermanentsTurnedFaceUp => (PlayerTally::TurnedPermanentFaceUp, false),
        PlayerFact::DilemmasFaced => (PlayerTally::DilemmaFaced, false),
        PlayerFact::CardsDrawnLastTurn => (PlayerTally::DrewLastTurn, true),
        PlayerFact::ExcessDamagedPermanents => (PlayerTally::ExcessDamagedPermanent, false),
        PlayerFact::CombatDamagedSinceTheirTurn => {
            return Some(i64::from(super::turn_history::this_turn(query).any(
                |kind| {
                    matches!(kind, HistoryFactKind::Tallied { player: tallied, tally, .. }
                        if *tallied == player
                            && matches!(tally, PlayerTally::CombatDamaged
                                | PlayerTally::CombatDamagedSinceTheirTurn))
                },
            )));
        }
        PlayerFact::Monarch => {
            return Some(i64::from(super::monarch::holder(query) == Some(player)));
        }
        PlayerFact::PayableLife => {
            let locked = super::life_gain_prohibition::payment_locked(query, player);
            let life = query.player(player)?.life.get();
            return Some(if locked { 0 } else { life.max(0) });
        }
        PlayerFact::CitysBlessing => {
            return Some(i64::from(crate::state::citys_blessing::has_blessing(
                query.magic_state(),
                query.address().game,
                player,
            )));
        }
        PlayerFact::CompletedDungeons => {
            let progress = query.active_game().dungeons.get(&player);
            let completed = progress.map_or(0, |progress| progress.completed.len());
            return i64::try_from(completed).ok();
        }
        PlayerFact::FullParty => {
            return super::cost_party::count(query, player).map(|size| i64::from(size >= 4));
        }
        PlayerFact::MainPhase => {
            return Some(i64::from(
                query.active_player() == Some(player)
                    && super::turn_window::is_open(&query, TurnWindow::MainPhase, player),
            ));
        }
        PlayerFact::BeingAttacked => {
            return Some(i64::from(super::player_relations::being_attacked(
                query, player,
            )));
        }
        PlayerFact::RingTemptations => {
            return Some(crate::state::ring::temptations(
                &query.player(player)?.designations,
            ));
        }
        PlayerFact::MaySearchLibraries => {
            return Some(i64::from(super::library_search_act::may_search(
                query, player,
            )));
        }
        PlayerFact::MayPlaneswalk => {
            return Some(i64::from(super::variant_deck::may_planeswalk(
                query, player,
            )));
        }
        PlayerFact::Night => {
            let designation = query.active_game().day_night;
            return Some(i64::from(designation == crate::state::DayNight::Night));
        }
        PlayerFact::EnduringStory => {
            return Some(i64::from(crate::state::enduring_story::has_story(
                query.magic_state(),
                query.address().game,
                player,
            )));
        }
        PlayerFact::PoisonCounters => {
            let counters = &query.player(player)?.counters;
            return Some(
                counters
                    .get(&super::POISON_COUNTER)
                    .map_or(0, |count| count.get()),
            );
        }
        PlayerFact::Initiative => {
            let holder = crate::state::initiative::holder_in_game(query.active_game()).ok()?;
            return Some(i64::from(holder == Some(player)));
        }
        PlayerFact::LifeLost => (PlayerTally::LifeLost, true),
        PlayerFact::LifeLossEvents => (PlayerTally::LifeLost, false),
        PlayerFact::LifeLostLastTurn => (PlayerTally::LifeLostLastTurn, true),
        PlayerFact::LifeLossEventsLastTurn => (PlayerTally::LifeLostLastTurn, false),
        PlayerFact::CardsDiscarded => (PlayerTally::CardDiscarded, false),
        PlayerFact::Descents => (PlayerTally::Descended, false),
        PlayerFact::CrimesCommitted => (PlayerTally::CrimeCommitted, false),
        PlayerFact::CombatDamageTaken => (PlayerTally::CombatDamaged, true),
        PlayerFact::CombatDamageEvents => (PlayerTally::CombatDamaged, false),
        PlayerFact::NoncombatDamageTaken => (PlayerTally::NoncombatDamaged, true),
        PlayerFact::NoncombatDamageEvents => (PlayerTally::NoncombatDamaged, false),
    };
    super::turn_history::this_turn(query).try_fold(0_i64, |total, kind| {
        if let HistoryFactKind::Tallied {
            player: tallied,
            tally: recorded,
            amount,
        } = kind
            && *tallied == player
            && *recorded == tally
        {
            total.checked_add(if amounts { amount.get() } else { 1 })
        } else {
            Some(total)
        }
    })
}

/// A total of the whole game, which its one fact holds.
fn game_total(query: RulesQuery<'_>, player: PlayerId, tally: PlayerTally) -> i64 {
    super::turn_history::this_game(query)
        .find_map(|kind| kind.tally_amount(player, tally))
        .map_or(0, GameInt::get)
}

/// The turn that began, for its player, in a pack that reads totals.
pub(super) fn turn_began(
    pack: &crate::CardPack,
    flow: FlowId,
    turn: TurnId,
    player: PlayerId,
) -> Option<HistoryObservation> {
    pack.reads_game_totals().then(|| HistoryObservation {
        flow,
        turn,
        kind: HistoryObservationKind::Tallied {
            player,
            tally: PlayerTally::TurnsBegunInGame,
            amount: GameInt::new(1),
        },
    })
}

/// The casts and life gains of this event that a total of the game counts.
/// A total is kept only for a pack with a program that reads one.
pub(super) fn game_totals(
    state: &MagicState,
    pack: &crate::CardPack,
    event: &MagicEventKind,
    facts: &mut Observations,
) -> Result<(), EngineFault> {
    if !pack.reads_game_totals() {
        return Ok(());
    }
    attacks(state, event, facts);
    if let MagicEventKind::TurnUsageChanged {
        game,
        player,
        before,
        after,
    } = event
        && after.spells_cast > before.spells_cast
    {
        let cast = (
            *player,
            PlayerTally::SpellsCastInGame,
            GameInt::new(after.spells_cast.get() - before.spells_cast.get()),
        );
        push(state, *game, cast, facts);
    }
    if let MagicEventKind::LifeChanged {
        game,
        player,
        before,
        after,
    } = event
        && after > before
    {
        let gained = after
            .get()
            .checked_sub(before.get())
            .ok_or(EngineFault::ProgramEvaluation)?;
        let gained = (*player, PlayerTally::LifeGainedInGame, GameInt::new(gained));
        push(state, *game, gained, facts);
    }
    Ok(())
}

/// The players that a player now counts as attacked and did not before
/// (rule 508.1), kept for the next turns to read.
fn attacks(state: &MagicState, event: &MagicEventKind, facts: &mut Observations) {
    let MagicEventKind::PlayerDesignationsChanged {
        game,
        player,
        before,
        after,
    } = event
    else {
        return;
    };
    for designation in after {
        if designation.kind == ATTACKED_PLAYER
            && !before.contains(designation)
            && let TypedValue::Player(defender) = designation.value
        {
            let attacked = (
                *player,
                PlayerTally::AttackedPlayer,
                GameInt::new(i64::from(defender.0)),
            );
            push(state, *game, attacked, facts);
        }
    }
}

/// Whether `attacker` declared an attack on `defender` during the last turn
/// of the attacker that ended.
pub(super) fn attacked_last_turn(
    query: RulesQuery<'_>,
    attacker: PlayerId,
    defender: PlayerId,
) -> bool {
    let bit = crate::state::player_bit(i64::from(defender.0));
    game_total(query, attacker, PlayerTally::AttackedInLastTurn) & bit != 0
}

/// How often this part of the turn has begun. A state that starts inside one
/// records none, so that one is the first.
fn begun(query: RulesQuery<'_>, part: PlayerTally) -> usize {
    super::turn_history::this_turn(query)
        .filter(|kind| matches!(kind, HistoryFactKind::Tallied { tally, .. } if *tally == part))
        .count()
}

/// The counters that one committed event put on permanents, with the player
/// who put them; a permanent that enters with counters had them put by its
/// controller (rule 122.6a). The work is the placements of the event.
pub(super) fn counters(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
    event: &MagicEventKind,
    facts: &mut Observations,
) -> Result<(), EngineFault> {
    let creature = pack.permanent_type_id(PermanentType::Creature);
    // Only damage needs a query to name the player.
    let damaging = if let MagicEventKind::DamageDealt(_) = event {
        let address = state.active_flow_address();
        Some(
            RulesQuery::for_flow(state, address, pack, rules)
                .map_err(|_| EngineFault::ZoneTriggerRegion)?,
        )
    } else {
        None
    };
    for placement in super::counter_placement_triggers::placements(damaging, event) {
        if placement.removed {
            continue;
        }
        let Some(object) = state.objects().get(placement.object) else {
            continue;
        };
        if !matches!(object.role, ObjectRole::Permanent(_)) {
            continue;
        }
        let game = object.game;
        let Some(context) = state.active_or_enclosing_flow(game) else {
            continue;
        };
        let query = RulesQuery::for_flow(state, context.address(), pack, rules)
            .map_err(|_| EngineFault::ZoneTriggerRegion)?;
        let current = query
            .current_characteristics_shared(object.id)
            .map_err(|_| EngineFault::Characteristics)?;
        let is_creature = creature.is_some_and(|kind| current.type_line.card_types.contains(&kind));
        let plus = placement.kind == super::PLUS_ONE_PLUS_ONE_COUNTER;
        let controller = current.controller;
        let by = placement.by.or(controller);
        let amount = GameInt::new(placement.count);
        let mut add = |player: Option<PlayerId>, tally| {
            if let Some(player) = player {
                push(state, game, (player, tally, amount), facts);
            }
        };
        if is_creature {
            add(by, PlayerTally::CountersOnCreatures);
        }
        if plus {
            add(controller, PlayerTally::PlusCountersOnYourPermanents);
        }
        if plus && is_creature {
            add(by, PlayerTally::PlusCountersOnCreatures);
            if by == controller {
                add(by, PlayerTally::PlusCountersOnYourCreatures);
            }
        }
    }
    Ok(())
}

/// The activation of an ability that a fact counts, which puts the ability
/// on the stack (rules 602.2, 606.1, 702.6 and 702.193).
pub(super) fn activation(
    state: &MagicState,
    pack: &crate::CardPack,
    object: &crate::state::ObjectState,
    facts: &mut Observations,
) -> Result<(), EngineFault> {
    let ObjectRole::StackAbility(stack) = &object.role else {
        return Ok(());
    };
    if stack.is_copy || stack.kind != crate::state::StackAbilityKind::Activated {
        return Ok(());
    }
    let definition = pack
        .catalog()
        .ability(stack.definition)
        .ok_or(EngineFault::AbilityDefinition)?;
    let Some(activation) = definition.activation.as_ref() else {
        return Ok(());
    };
    for (counted, tally) in [
        (
            activation.loyalty_cost.is_some(),
            PlayerTally::LoyaltyActivated,
        ),
        (
            definition
                .traits
                .contains(&vizier_content_magic::AbilityTrait::Equip),
            PlayerTally::EquipActivated,
        ),
        (
            activation.tracking == vizier_content_magic::ActivationTracking::PowerUp,
            PlayerTally::PowerUpActivated,
        ),
        (
            activation.tracking == vizier_content_magic::ActivationTracking::Exhaust,
            PlayerTally::ExhaustActivated,
        ),
        // An ability that functions only there is one of a card there.
        (
            definition.active_zones.zones == [vizier_content_magic::AbilityZone::Graveyard],
            PlayerTally::GraveyardAbilityActivated,
        ),
    ] {
        if counted {
            let one = (stack.controller, tally, GameInt::new(1));
            push(state, object.game, one, facts);
        }
    }
    Ok(())
}

/// A combat phase or an end step that began.
pub(super) fn turn_parts(state: &MagicState, event: &MagicEventKind, facts: &mut Observations) {
    let MagicEventKind::TurnChanged {
        game,
        before,
        after,
        ..
    } = event
    else {
        return;
    };
    if before.turn != after.turn || before.step_ordinal == after.step_ordinal {
        return;
    }
    let part = if after.step == Some(StepKind::BeginningOfCombat) {
        PlayerTally::CombatPhaseBegun
    } else if after.step == Some(StepKind::End) {
        PlayerTally::EndStepBegun
    } else {
        return;
    };
    let began = (after.player.id(), part, GameInt::new(1));
    push(state, *game, began, facts);
}

/// A player who concedes loses the game (rule 104.3a). The work is one visit
/// of each seat.
fn players_who_lost(query: RulesQuery<'_>) -> Option<i64> {
    let lost = query
        .active_game()
        .players
        .keys()
        .filter(|player| {
            query
                .player(**player)
                .is_some_and(|player| match player.participation {
                    PlayerParticipation::Lost { .. } | PlayerParticipation::Conceded { .. } => true,
                    PlayerParticipation::Playing | PlayerParticipation::Left { .. } => false,
                })
        })
        .count();
    i64::try_from(lost).ok()
}

/// The casts that the commander tax counts (rule 903.8), of every commander
/// this player has cast from the command zone. The bound is one row for each
/// commander component and caster.
fn commander_casts(query: RulesQuery<'_>, player: PlayerId) -> Option<i64> {
    query
        .active_game()
        .commander_history
        .command_casts
        .iter()
        .filter(|((_, caster), _)| *caster == player)
        .try_fold(0_i64, |total, (_, casts)| {
            total.checked_add(i64::from(*casts))
        })
}

/// A completed scry, surveil, explore or library search. Scry 0 and surveil 0 are no events
/// (701.22b, 701.25c).
pub(super) fn looks(state: &MagicState, event: &MagicEventKind, facts: &mut Observations) {
    let one = GameInt::new(1);
    if let MagicEventKind::KeywordActionPerformed {
        game,
        player,
        action,
        amount,
        ..
    } = event
    {
        match action {
            PerformedKeywordAction::Scry => {
                push(state, *game, (*player, PlayerTally::Scried, one), facts);
            }
            PerformedKeywordAction::SearchLibrary => {
                push(
                    state,
                    *game,
                    (*player, PlayerTally::LibrarySearched, one),
                    facts,
                );
            }
            PerformedKeywordAction::TurnPermanentFaceUp => {
                let turned = (*player, PlayerTally::TurnedPermanentFaceUp, one);
                push(state, *game, turned, facts);
            }
            PerformedKeywordAction::Explore => {
                push(state, *game, (*player, PlayerTally::Explored, one), facts);
            }
            PerformedKeywordAction::LoseNoncreatureToOpponent => {
                let lost = (*player, PlayerTally::NoncreatureDestroyedByOpponent, one);
                push(state, *game, lost, facts);
            }
            PerformedKeywordAction::LoseCreatureSpellToOpponent => {
                let lost = (*player, PlayerTally::CreatureSpellCounteredByOpponent, one);
                push(state, *game, lost, facts);
            }
            PerformedKeywordAction::PlayLandFromExile => {
                let played = (*player, PlayerTally::PlayedFromExile, one);
                push(state, *game, played, facts);
                let outside = (*player, PlayerTally::LandPlayedOutsideHand, one);
                push(state, *game, outside, facts);
            }
            PerformedKeywordAction::PlayLandElsewhere => {
                let outside = (*player, PlayerTally::LandPlayedOutsideHand, one);
                push(state, *game, outside, facts);
            }
            // The amount of a roll is its result.
            PerformedKeywordAction::RollDie => {
                if *amount == 6 {
                    push(state, *game, (*player, PlayerTally::RolledSix, one), facts);
                }
            }
            PerformedKeywordAction::Proliferate
            | PerformedKeywordAction::RollHighestNatural
            | PerformedKeywordAction::RingTempts
            | PerformedKeywordAction::ManifestDread
            | PerformedKeywordAction::Clash
            | PerformedKeywordAction::WinClash
            | PerformedKeywordAction::PayCumulativeUpkeep
            | PerformedKeywordAction::DeclineCumulativeUpkeep
            | PerformedKeywordAction::BottomWhileScry
            | PerformedKeywordAction::Crew
            | PerformedKeywordAction::Saddle
            | PerformedKeywordAction::Enlist
            | PerformedKeywordAction::RollPlanarDie
            | PerformedKeywordAction::Connive
            | PerformedKeywordAction::Fight
            | PerformedKeywordAction::Evolve
            | PerformedKeywordAction::Teamwork
            | PerformedKeywordAction::Train
            | PerformedKeywordAction::PayEcho
            | PerformedKeywordAction::ChaosEnsues
            | PerformedKeywordAction::GiveGift
            | PerformedKeywordAction::Discover
            | PerformedKeywordAction::VisitAttraction
            | PerformedKeywordAction::Counter
            | PerformedKeywordAction::UsePlayPermission => {}
        }
    } else if let MagicEventKind::Surveilled {
        game,
        player,
        requested,
        ..
    } = event
        && *requested > 0
    {
        push(state, *game, (*player, PlayerTally::Surveilled, one), facts);
    }
}

pub(super) fn push(
    state: &MagicState,
    game: GameInstanceId,
    (player, tally, amount): (PlayerId, PlayerTally, GameInt),
    facts: &mut Observations,
) {
    let Some(context) = state.active_or_enclosing_flow(game) else {
        return;
    };
    facts.push(
        game,
        HistoryObservation {
            flow: context.address().flow,
            turn: context.flow().turn.turn,
            kind: HistoryObservationKind::Tallied {
                player,
                tally,
                amount,
            },
        },
    );
}

/// A life change that lowers the total: a loss, a payment or a lower set total.
pub(super) fn life_change(
    state: &MagicState,
    game: GameInstanceId,
    player: PlayerId,
    (before, after): (GameInt, GameInt),
    facts: &mut Observations,
) -> Result<(), EngineFault> {
    if after < before {
        let lost = before
            .get()
            .checked_sub(after.get())
            .ok_or(EngineFault::ProgramEvaluation)?;
        push(
            state,
            game,
            (player, PlayerTally::LifeLost, GameInt::new(lost)),
            facts,
        );
    }
    Ok(())
}

/// One fact for the controller of each creature or planeswalker that the
/// damage event dealt excess damage (rule 120.10).
pub(super) fn excess_damage(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
    excess: &super::turn_history::Excess,
    facts: &mut Observations,
) -> Result<(), EngineFault> {
    for (object, amount) in excess {
        if *amount <= 0 {
            continue;
        }
        let Some(game) = state.objects().get(*object).map(|state| state.game) else {
            continue;
        };
        let Some(context) = state.active_or_enclosing_flow(game) else {
            continue;
        };
        let query = RulesQuery::for_flow(state, context.address(), pack, rules)
            .map_err(|_| EngineFault::ZoneTriggerRegion)?;
        let (counted, player) = if let Some((face, st)) = query.plain_static_free_face(*object)
            && let ObjectRole::Permanent(perm) = &st.role
        {
            let counted = [pack.creature_type(), pack.planeswalker_type()]
                .into_iter()
                .flatten()
                .any(|kind| face.type_line.card_types.contains(&kind));
            (counted, Some(perm.base_controller))
        } else {
            let current = query
                .current_characteristics_shared(*object)
                .map_err(|_| EngineFault::Characteristics)?;
            let counted = [pack.creature_type(), pack.planeswalker_type()]
                .into_iter()
                .flatten()
                .any(|kind| current.type_line.card_types.contains(&kind));
            (counted, query.controller(*object))
        };
        let Some(player) = player.filter(|_| counted) else {
            continue;
        };
        facts.push(
            game,
            HistoryObservation {
                flow: context.address().flow,
                turn: context.flow().turn.turn,
                kind: HistoryObservationKind::Tallied {
                    player,
                    tally: PlayerTally::ExcessDamagedPermanent,
                    amount: GameInt::new(1),
                },
            },
        );
    }
    Ok(())
}

/// Damage causes loss of life except where its recorded result says otherwise
/// (120.3a, 120.3b). This reads the totals that damage completion applies.
pub(super) fn damage(
    state: &MagicState,
    damage: &DamageEvent,
    facts: &mut Observations,
) -> Result<(), EngineFault> {
    let mut totals = SmallVec::<[((GameInstanceId, PlayerId), i64); 2]>::new();
    for assignment in &damage.assignments {
        dealt(state, assignment, facts);
        let poisons = assignment
            .infect
            .as_ref()
            .is_some_and(|infect| !infect.creatures_only);
        if poisons {
            continue;
        }
        for recipient in &assignment.recipients {
            if let DamageRecipient::Player {
                game,
                player,
                amount,
            } = *recipient
            {
                let key = (game, player);
                if let Some((_, total)) = totals.iter_mut().find(|(k, _)| *k == key) {
                    *total = total
                        .checked_add(amount.get())
                        .ok_or(EngineFault::ProgramEvaluation)?;
                } else {
                    totals.push((key, amount.get()));
                }
            }
        }
    }
    for result in &damage.results {
        if let Some((_, total)) = totals
            .iter_mut()
            .find(|(k, _)| *k == (result.game, result.player))
        {
            *total = result.amount.get();
        }
    }
    if totals.len() > 1 {
        totals.sort_by_key(|(key, _)| *key);
    }
    for ((game, player), lost) in totals {
        if lost > 0 {
            push(
                state,
                game,
                (player, PlayerTally::LifeLost, GameInt::new(lost)),
                facts,
            );
        }
    }
    Ok(())
}

/// The damage that one source dealt to each player, poison counters included
/// (rule 120.3b). The work is the recipients of the assignment.
fn dealt(state: &MagicState, assignment: &DamageSourceAssignment, facts: &mut Observations) {
    let tally = if assignment.combat {
        PlayerTally::CombatDamaged
    } else {
        PlayerTally::NoncombatDamaged
    };
    for recipient in &assignment.recipients {
        if let DamageRecipient::Player {
            game,
            player,
            amount,
        } = *recipient
            && amount.get() > 0
        {
            push(state, game, (player, tally, amount), facts);
        }
    }
}

/// Discards and descents, one fact for each card or permanent.
pub(super) fn zone_changes(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
    changes: &ZoneChangeBatch,
    facts: &mut Observations,
) -> Result<(), EngineFault> {
    let game = changes.game;
    let Some(context) = state.active_or_enclosing_flow(game) else {
        return Ok(());
    };
    let query = RulesQuery::for_flow(state, context.address(), pack, rules)
        .map_err(|_| EngineFault::ZoneTriggerRegion)?;
    let one = GameInt::new(1);
    for transition in &changes.transitions {
        let owner = transition.last_known.effective_owner;
        if let ZoneMoveReason::Discard(cause) = transition.reason {
            push(state, game, (owner, PlayerTally::CardDiscarded, one), facts);
            if cause == DiscardCause::Cycling {
                push(state, game, (owner, PlayerTally::Cycled, one), facts);
            }
        }
        if let Some(caster) = cast_from_exile(query, transition) {
            let played = (caster, PlayerTally::PlayedFromExile, one);
            push(state, game, played, facts);
        }
        for _ in 0..descents(query, pack, game, transition)? {
            push(state, game, (owner, PlayerTally::Descended, one), facts);
        }
        if let Some((caster, spent)) = spent_on_spell(transition) {
            let spent = GameInt::new(spent);
            push(
                state,
                game,
                (caster, PlayerTally::ManaSpentOnSpells, spent),
                facts,
            );
        }
    }
    Ok(())
}

/// The caster of a card that this move puts onto the stack from exile (rule
/// 601.2a). A copy of a card is not a card.
fn cast_from_exile(query: RulesQuery<'_>, transition: &ZoneTransition) -> Option<PlayerId> {
    let from = transition.from.location.region;
    if query.active_game().regions.get(from)?.kind != ZoneKind::Exile {
        return None;
    }
    transition.successors.iter().find_map(|successor| {
        let ObjectRole::Spell(spell) = &successor.object.role else {
            return None;
        };
        (spell.cast_via != CastMethod::Copy).then_some(spell.controller)
    })
}

/// The caster and the mana spent, for the one move that puts a cast spell onto
/// the stack with what was paid for it.
pub(super) fn spent_on_spell(transition: &ZoneTransition) -> Option<(PlayerId, i64)> {
    if matches!(transition.last_known.object.role, ObjectRole::Spell(_)) {
        return None;
    }
    transition.successors.iter().find_map(|successor| {
        let ObjectRole::Spell(spell) = &successor.object.role else {
            return None;
        };
        let spent = super::mana_spent::CastingMana::from_role(&successor.object.role).total();
        (spent > 0).then_some((spell.controller, spent))
    })
}

/// What one player spent on spells this turn, before the current event is
/// recorded. One pass over the facts of the turn.
pub(super) fn expended(query: RulesQuery<'_>, player: PlayerId) -> i64 {
    super::turn_history::this_turn(query).fold(0, |total, kind| {
        if let HistoryFactKind::Tallied {
            player: tallied,
            tally: PlayerTally::ManaSpentOnSpells,
            amount,
        } = kind
            && *tallied == player
        {
            total.saturating_add(amount.get())
        } else {
            total
        }
    })
}

/// The permanent cards this transition puts into a graveyard from elsewhere.
/// A token or a copy is not a card.
fn descents(
    query: RulesQuery<'_>,
    pack: &crate::CardPack,
    game: GameInstanceId,
    transition: &ZoneTransition,
) -> Result<usize, EngineFault> {
    let graveyard = |region| {
        query
            .active_game()
            .regions
            .get(region)
            .is_some_and(|region| region.kind == ZoneKind::Graveyard)
    };
    let copy = matches!(
        &transition.last_known.object.role,
        ObjectRole::Spell(spell) if spell.cast_via == CastMethod::Copy
    );
    if copy || graveyard(transition.from.location.region) {
        return Ok(0);
    }
    let mut count = 0;
    for successor in &transition.successors {
        if successor.object.game != game
            || successor.object.is_token()
            || !graveyard(successor.to.location.region)
        {
            continue;
        }
        let permanent = if let Some((face, _)) = query.plain_static_free_face(successor.object.id) {
            PermanentType::ALL
                .into_iter()
                .filter_map(|kind| pack.permanent_type_id(kind))
                .chain(pack.damageable_types()[2])
                .any(|kind| face.type_line.card_types.contains(&kind))
        } else {
            let characteristics = query
                .current_characteristics_shared(successor.object.id)
                .map_err(|_| EngineFault::Characteristics)?;
            let types = &characteristics.type_line.card_types;
            PermanentType::ALL
                .into_iter()
                .filter_map(|kind| pack.permanent_type_id(kind))
                .chain(pack.damageable_types()[2])
                .any(|kind| types.contains(&kind))
        };
        count += usize::from(permanent);
    }
    Ok(count)
}

/// The mana in the pool of the player, all of it or of one type. Work: one
/// pass over the pool.
fn unspent(query: RulesQuery<'_>, player: PlayerId, kind: Option<ManaKind>) -> Option<i64> {
    query
        .player(player)?
        .mana
        .iter()
        .filter(|unit| kind.is_none_or(|kind| unit.kind == kind))
        .try_fold(0_i64, |total, unit| total.checked_add(unit.amount.get()))
}
