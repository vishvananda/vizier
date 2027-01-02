//! Recording what the rules read of the past into the state's
//! [`RulesHistory`] as it happens, and reading it back.
//!
//! A fact is recorded when the event that makes it is staged, after
//! everything else the event staged, and read from the state: a position
//! reads the same whatever event history it carries, and a search carries
//! none.

use std::collections::BTreeMap;

use smallvec::SmallVec;
use vizier_content_magic::PermanentType;
use vizier_core::PlayerId;

use super::EngineFault;
use super::query::RulesQuery;
use crate::state::{
    DamageEvent, DamageRecipient, FlowId, GameInstanceId, GameInt, Happening, HistoryFactKind,
    HistoryObservation, HistoryObservationKind, HistoryRecipient, HistorySpan, MagicEventKind,
    MagicState, ObjectReference, ObjectRole, PlayerTally, RuleTag, RulesHistory, TurnId,
    ZoneChangeBatch, ZoneKind,
};

/// The engine's record of the past: no rule of its own.
pub(in crate::game) const RULES_HISTORY: RuleTag = RuleTag(100_000);

/// Observations grouped by game instance, keeping the single-game common case
/// inline without heap allocations.
#[derive(Default)]
pub(super) struct GameObservations {
    entries: SmallVec<[(GameInstanceId, SmallVec<[HistoryObservation; 8]>); 1]>,
}

impl GameObservations {
    pub(super) fn push(&mut self, game: GameInstanceId, observation: HistoryObservation) {
        if let Some((_, list)) = self.entries.iter_mut().find(|(id, _)| *id == game) {
            list.push(observation);
        } else {
            let mut list = SmallVec::new();
            list.push(observation);
            self.entries.push((game, list));
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn retain_observations(&mut self, mut keep: impl FnMut(&HistoryObservation) -> bool) {
        for (_, facts) in &mut self.entries {
            facts.retain(|fact| keep(fact));
        }
        self.entries.retain(|(_, facts)| !facts.is_empty());
    }

    fn sort_in_place(&mut self) {
        if self.entries.len() > 1 {
            self.entries.sort_by_key(|(game, _)| *game);
        }
    }

    fn into_btree_map(mut self) -> BTreeMap<GameInstanceId, Vec<HistoryObservation>> {
        self.sort_in_place();
        self.entries
            .into_iter()
            .map(|(game, facts)| (game, facts.into_vec()))
            .collect()
    }
}

/// The history changes `event` makes, one a game it records a fact in.
pub(super) fn record(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
    (event, excess): (&MagicEventKind, &Excess),
    authored: bool,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let resolution = if pack.tracks_ability_resolutions()
        && matches!(
            event,
            MagicEventKind::StackResolvingChanged {
                before: None,
                after: Some(_),
                observed_start: None,
                ..
            }
        ) {
        super::ability_resolutions::record(state, pack, rules, event)?
    } else {
        None
    };
    let payments = if (pack.tracks_casting_mana()
        || pack.tracks_casting_mana_sources()
        || pack.records_convokers())
        && matches!(event, MagicEventKind::ZoneChanged(_))
    {
        super::casting_mana::record(state, pack, event)
    } else {
        Vec::new()
    };
    let mut observed = GameObservations::default();
    observe_into(state, pack, rules, (event, excess), &mut observed)?;
    // An authored position establishes what is where and each life total
    // without inventing an act of a player.
    if authored {
        observed.retain_observations(|fact| {
            !matches!(
                fact.kind,
                HistoryObservationKind::Tallied { .. }
                    | HistoryObservationKind::Moved { .. }
                    | HistoryObservationKind::Happened {
                        happening: crate::state::Happening::TurnedFaceUp
                            | crate::state::Happening::CountersPut(_)
                            | crate::state::Happening::CountersPutBy { .. },
                        ..
                    }
            )
        });
    }
    if observed.is_empty() {
        if resolution.is_none() && payments.is_empty() {
            return Ok(Vec::new());
        }
        return Ok(resolution.into_iter().chain(payments).collect());
    }
    observed.sort_in_place();
    observed
        .entries
        .drain(..)
        .filter_map(|(game, observed)| {
            let current = &state.instances.get(game)?.rules_history;
            match current.plan_append(&observed) {
                Ok(Some(added)) => (!added.is_empty())
                    .then_some(Ok(MagicEventKind::RulesHistoryAppended { game, added })),
                Ok(None) => {
                    let before = current.clone();
                    let mut after = before.clone();
                    for observation in observed {
                        if after.observe(&observation).is_err() {
                            return Some(Err(EngineFault::ProgramEvaluation));
                        }
                    }
                    (!after.facts.shares_storage(&before.facts) && after != before).then_some(Ok(
                        MagicEventKind::RulesHistoryChanged {
                            game,
                            before,
                            after,
                        },
                    ))
                }
                Err(_) => Some(Err(EngineFault::ProgramEvaluation)),
            }
        })
        .chain(resolution.into_iter().chain(payments).map(Ok))
        .collect()
}

/// Applies history observations directly onto `journal` in place for a
/// disposable unhashed search transaction without allocating
/// `RulesHistoryAppended`, `Vec<MagicEventKind>`, or `CommittedEvent`s.
pub(super) fn apply_settled_in_place(
    journal: &mut crate::state::EventTransaction<'_>,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
    (event, excess): (&MagicEventKind, &Excess),
    combined_change: &mut crate::state::MemoChange,
    cause: &mut crate::state::CauseRef,
    parent: &mut Option<vizier_core::EventSeq>,
) -> Result<(), EngineFault> {
    let resolution = if pack.tracks_ability_resolutions()
        && matches!(
            event,
            MagicEventKind::StackResolvingChanged {
                before: None,
                after: Some(_),
                observed_start: None,
                ..
            }
        ) {
        super::ability_resolutions::record(journal.state(), pack, rules, event)?
    } else {
        None
    };
    let payments = if (pack.tracks_casting_mana()
        || pack.tracks_casting_mana_sources()
        || pack.records_convokers())
        && matches!(event, MagicEventKind::ZoneChanged(_))
    {
        super::casting_mana::record(journal.state(), pack, event)
    } else {
        Vec::new()
    };
    let mut observed = GameObservations::default();
    observe_into(journal.state(), pack, rules, (event, excess), &mut observed)?;
    if !observed.is_empty() {
        observed.sort_in_place();
        for (game, facts) in observed.entries {
            if let Some(seq) = journal
                .stage_settled_history_in_place(game, &facts, combined_change)
                .map_err(|_| EngineFault::ProgramEvaluation)?
            {
                *cause = crate::state::CauseRef::Event(seq);
                *parent = Some(seq);
            }
        }
    }
    if let Some(res_kind) = resolution {
        let seq = journal
            .stage_settled_kind(&res_kind, combined_change)
            .map_err(|_| EngineFault::ProgramEvaluation)?;
        *cause = crate::state::CauseRef::Event(seq);
        *parent = Some(seq);
    }
    for pay_kind in payments {
        let seq = journal
            .stage_settled_kind(&pay_kind, combined_change)
            .map_err(|_| EngineFault::ProgramEvaluation)?;
        *cause = crate::state::CauseRef::Event(seq);
        *parent = Some(seq);
    }
    Ok(())
}

/// Captures primitive evidence after the event's staged consequences. It never
/// copies `RulesHistoryChanged` or uses its derived `after` value. A recipient
/// adapter must capture these inputs at this boundary, then redact and bind them.
pub(super) fn observations(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
    event: &MagicEventKind,
) -> Result<BTreeMap<GameInstanceId, Vec<HistoryObservation>>, EngineFault> {
    observations_with_excess(state, pack, rules, (event, &Excess::new()))
}

/// As `observations`, with the excess damage that was read before the event.
pub(super) fn observations_with_excess(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
    event: (&MagicEventKind, &Excess),
) -> Result<BTreeMap<GameInstanceId, Vec<HistoryObservation>>, EngineFault> {
    let mut observed = GameObservations::default();
    observe_into(state, pack, rules, event, &mut observed)?;
    Ok(observed.into_btree_map())
}

fn observe_into(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
    (event, excess): (&MagicEventKind, &Excess),
    facts: &mut GameObservations,
) -> Result<(), EngineFault> {
    // As a turn ends, the facts of the turn go, the game's stay, and the
    // player whose turn it was has completed it.
    if let MagicEventKind::TurnChanged {
        game,
        flow,
        before: ending,
        after: starting,
    } = event
        && ending.turn != starting.turn
    {
        if state.instances.get(*game).is_some() {
            facts.push(
                *game,
                observation(
                    *flow,
                    starting.turn,
                    HistoryObservationKind::TurnBegan {
                        ending: ending.turn,
                        player: ending.player.id(),
                    },
                ),
            );
            let began = starting.player.id();
            if let Some(fact) = super::player_facts::turn_began(pack, *flow, starting.turn, began) {
                facts.push(*game, fact);
            }
        }
        return Ok(());
    }
    if let MagicEventKind::CombatChanged {
        game,
        flow,
        after: None,
        ..
    } = event
    {
        if pack.watches_object_happenings()
            && let Some(context) = state.active_or_enclosing_flow(*game)
        {
            let turn = context.flow().turn.turn;
            let ended = observation(*flow, turn, HistoryObservationKind::CombatEnded);
            facts.push(*game, ended);
        }
        return Ok(());
    }
    match event {
        MagicEventKind::LifeChanged {
            game,
            player,
            before,
            after,
        } if after > before => {
            if let Some(context) = state.active_or_enclosing_flow(*game) {
                facts.push(
                    *game,
                    observation(
                        context.address().flow,
                        context.flow().turn.turn,
                        HistoryObservationKind::LifeGained {
                            player: *player,
                            amount: GameInt::new(
                                after
                                    .get()
                                    .checked_sub(before.get())
                                    .ok_or(EngineFault::ProgramEvaluation)?,
                            ),
                        },
                    ),
                );
            }
        }
        MagicEventKind::FaceStateChanged {
            object,
            before,
            after,
        } if pack.watches_face_up_changes() && super::happenings::turns_face_up(before, after) => {
            super::happenings::turned_face_up(state, *object, facts);
        }
        MagicEventKind::CardsDrawn {
            game,
            player,
            cards,
        } => draw_facts(state, pack, rules, (*game, *player, cards), facts)?,
        MagicEventKind::ObjectCreated { object, .. } => {
            // The creator can acquire a first-event rule later in this turn.
            // Record the act from creation, never from a zone change, an
            // authored permanent or a later controller of the token.
            // The release answers this, not the cards of one match: a match
            // pack writes the same history as the whole pack.
            if pack.has_count_rules()
                && matches!(
                    object
                        .representation
                        .card_like()
                        .map(|card| &card.substrate),
                    Some(crate::state::CardSubstrate::Token { .. })
                )
                && let ObjectRole::Permanent(permanent) = &object.role
                && let Some(context) = state.active_or_enclosing_flow(object.game)
            {
                facts.push(
                    object.game,
                    observation(
                        context.address().flow,
                        context.flow().turn.turn,
                        HistoryObservationKind::Tallied {
                            player: permanent.base_controller,
                            tally: PlayerTally::TokenCreated,
                            amount: GameInt::new(1),
                        },
                    ),
                );
            }
            tapped_for_ability_facts(state, pack, rules, object, facts)?;
            if matches!(object.role, ObjectRole::Permanent(_)) {
                super::celebration::created_entry(state, pack, rules, object, facts)?;
            }
        }
        MagicEventKind::DamageDealt(damage) => {
            damage_facts(state, pack, rules, damage, facts)?;
            if pack.records_excess_amounts() {
                super::happenings::excess_damage(state, excess, facts);
            }
            if pack.tracks_player_acts() {
                super::player_facts::excess_damage(state, pack, rules, excess, facts)?;
                super::player_facts::damage(state, damage, facts)?;
            }
        }
        MagicEventKind::LifeChanged {
            game,
            player,
            before,
            after,
        } if pack.tracks_player_acts() => {
            let change = (*before, *after);
            super::player_facts::life_change(state, *game, *player, change, facts)?;
        }
        MagicEventKind::PlayerDesignationsChanged {
            game,
            before,
            after,
            ..
        } if pack.tracks_moves() => {
            let change = (before.as_slice(), after.as_slice());
            super::pair_history::blocks(state, pack, rules, *game, change, facts)?;
        }
        MagicEventKind::ZoneChanged(changes) => {
            if changes.transitions.iter().any(|transition| {
                matches!(transition.reason, crate::state::ZoneMoveReason::Discard(_))
            }) {
                super::mayhem::discard_observations(state, changes, facts);
            }
            death_facts(state, pack, rules, changes, facts)?;
            if changes.transitions.iter().any(|transition| {
                matches!(transition.last_known.object.role, ObjectRole::Permanent(_))
            }) {
                super::revolt::departure_facts(state, changes, facts);
            }
            if changes.transitions.iter().any(|transition| {
                transition
                    .successors
                    .iter()
                    .any(|successor| matches!(successor.object.role, ObjectRole::Permanent(_)))
            }) {
                super::celebration::zone_entries(state, pack, rules, changes, facts)?;
            }
            if pack.tracks_player_acts() {
                super::player_facts::zone_changes(state, pack, rules, changes, facts)?;
            }
            if pack.counts_turn_events() {
                super::event_tallies::zone_changes(state, pack, rules, changes, facts)?;
            }
        }
        _ => {}
    }
    if pack.watches_object_happenings()
        && matches!(
            event,
            MagicEventKind::CombatChanged {
                before: Some(_),
                after: Some(_),
                ..
            }
        )
    {
        super::pair_history::declared(state, pack, rules, event, facts)?;
    }
    if pack.counts_turn_events() {
        super::event_tallies::die_rolls(state, event, facts);
    }
    if pack.tracks_player_acts() {
        super::player_facts::looks(state, event, facts);
        super::player_facts::turn_parts(state, event, facts);
        super::player_facts::counters(state, pack, rules, event, facts)?;
        if let MagicEventKind::ObjectCreated { object, .. } = event {
            super::player_facts::activation(state, pack, object, facts)?;
        }
        super::crime_history::observe(state, pack, rules, event, facts)?;
        super::starting_player::observe(state, event, facts);
        super::player_facts::game_totals(state, pack, event, facts)?;
    }
    if let MagicEventKind::ZoneChanged(batch) = event
        && batch.transitions.iter().any(|transition| {
            matches!(transition.last_known.object.role, ObjectRole::Permanent(_))
                || transition.successors.iter().any(|successor| {
                    matches!(
                        &successor.object.role,
                        ObjectRole::Spell(spell) if spell.choices.warped == crate::state::WarpCost::Paid
                    )
                })
        })
    {
        super::void_history::observe(state, pack, rules, event, facts)?;
    }
    if pack.tracks_moves() {
        super::filtered_history::observe(state, pack, rules, event, facts)?;
    }
    if may_have_targeting_observation(event) {
        super::targeting_history::observe(state, pack, rules, event, facts)?;
    }
    if pack.watches_object_happenings() {
        super::happenings::observe(state, pack, rules, event, facts)?;
    }
    Ok(())
}

#[inline]
fn stack_object_has_targets(object: &crate::state::ObjectState) -> bool {
    match &object.role {
        ObjectRole::Spell(spell) => spell.choices.targets().next().is_some(),
        ObjectRole::StackAbility(ability) => ability.choices.targets().next().is_some(),
        _ => false,
    }
}

#[inline]
fn may_have_targeting_observation(event: &MagicEventKind) -> bool {
    match event {
        MagicEventKind::StackChoicesChanged { .. } => true,
        MagicEventKind::ObjectCreated { object, .. } => stack_object_has_targets(object),
        MagicEventKind::ZoneChanged(batch) => batch.transitions.iter().any(|transition| {
            transition
                .successors
                .iter()
                .any(|successor| stack_object_has_targets(&successor.object))
        }),
        _ => false,
    }
}

pub(super) fn observation(
    flow: FlowId,
    turn: TurnId,
    kind: HistoryObservationKind,
) -> HistoryObservation {
    HistoryObservation { flow, turn, kind }
}

fn damage_facts(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
    damage: &DamageEvent,
    facts: &mut GameObservations,
) -> Result<(), EngineFault> {
    for assignment in &damage.assignments {
        // A permanent's identity is read. A spell's is read only by a rule
        // about what it dealt damage to, and the history follows the spell
        // when it leaves the stack.
        let source = match assignment.source {
            ObjectReference::Live(object)
                if state.objects().get(object).is_some_and(|object| {
                    matches!(object.role, ObjectRole::Permanent(_))
                        || (pack.records_spell_damage_sources()
                            && matches!(object.role, ObjectRole::Spell(_)))
                }) =>
            {
                Some(assignment.source.clone())
            }
            _ => None,
        };
        for recipient in &assignment.recipients {
            let (game, recipient, amount) = match *recipient {
                DamageRecipient::Player {
                    game,
                    player,
                    amount,
                } => (game, HistoryRecipient::Player(player), amount),
                DamageRecipient::Object { object, amount } => {
                    let Some(state) = state.objects().get(object) else {
                        continue;
                    };
                    (
                        state.game,
                        HistoryRecipient::Object(ObjectReference::Live(object)),
                        amount,
                    )
                }
            };
            if amount <= GameInt::ZERO {
                continue;
            }
            let Some(context) = state.active_or_enclosing_flow(game) else {
                continue;
            };
            let query = RulesQuery::for_flow(state, context.address(), pack, rules)
                .map_err(|_| EngineFault::ZoneTriggerRegion)?;
            let (flow, turn) = (query.address().flow, query.active_flow().turn.turn);
            let source_types = permanent_type_bits(query, &assignment.source);
            let recipient_types = match &recipient {
                HistoryRecipient::Object(object) => permanent_type_bits(query, object),
                HistoryRecipient::Player(_) => 0,
            };
            // The assignment is after prevention and redirection (rule 120.4).
            // A planeswalker can lose loyalty without any damage being marked.
            if !assignment.combat
                && pack.records_noncombat_damage()
                && let HistoryRecipient::Object(object) = &recipient
            {
                facts.push(
                    game,
                    observation(
                        flow,
                        turn,
                        HistoryObservationKind::Happened {
                            object: object.clone(),
                            happening: Happening::NoncombatDamaged,
                        },
                    ),
                );
            }
            if let (Some(source), HistoryRecipient::Object(object)) = (&source, &recipient) {
                let act = (source, object, assignment.combat);
                super::pair_history::damaged(state, pack, rules, game, act, facts)?;
            }
            facts.push(
                game,
                observation(
                    flow,
                    turn,
                    HistoryObservationKind::Damage {
                        source: source.clone(),
                        source_types,
                        recipient_types,
                        recipient,
                        amount,
                    },
                ),
            );
        }
    }
    Ok(())
}

/// The excess damage that a damage event deals to each damaged permanent.
pub(super) type Excess = std::collections::BTreeMap<vizier_core::ObjectId, i64>;

fn permanent_type_bits(query: RulesQuery<'_>, object: &ObjectReference) -> u8 {
    let bits_of = |card_types: &[vizier_content_magic::CardTypeId]| {
        let mut bits = 0;
        for kind in PermanentType::ALL {
            if query
                .pack
                .permanent_type_id(kind)
                .is_some_and(|id| card_types.contains(&id))
            {
                bits |= kind.runtime_bit();
            }
        }
        bits
    };
    match object {
        ObjectReference::Live(id) => {
            if let Some((face, _)) = query.plain_static_free_face(*id) {
                let fast = bits_of(&face.type_line.card_types);
                if crate::state::verifying_memos() {
                    let slow = query
                        .current_characteristics_shared(*id)
                        .map_or(0, |current| bits_of(&current.type_line.card_types));
                    assert_eq!(fast, slow, "fast static-free permanent_type_bits disagreed");
                }
                return fast;
            }
            query
                .current_characteristics_shared(*id)
                .map_or(0, |current| bits_of(&current.type_line.card_types))
        }
        ObjectReference::LastKnown(id) => query.last_known(*id).map_or(0, |known| {
            bits_of(&known.characteristics.type_line.card_types)
        }),
    }
}

fn death_facts(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
    changes: &ZoneChangeBatch,
    facts: &mut GameObservations,
) -> Result<(), EngineFault> {
    let game = changes.game;
    // A pack without creatures has no deaths to record.
    let (Some(creature), Some(context)) =
        (pack.creature_type(), state.active_or_enclosing_flow(game))
    else {
        return Ok(());
    };
    let query = RulesQuery::for_flow(state, context.address(), pack, rules)
        .map_err(|_| EngineFault::ZoneTriggerRegion)?;
    let (flow, turn) = (query.address().flow, query.active_flow().turn.turn);
    let battlefield = query.location(ZoneKind::Battlefield, None);
    for transition in &changes.transitions {
        if transition.from.location != battlefield
            || !transition
                .last_known
                .characteristics
                .type_line
                .card_types
                .contains(&creature)
        {
            continue;
        }
        let mut graveyard = transition
            .successors
            .iter()
            .filter(|successor| {
                successor.object.game == game
                    && query
                        .active_game()
                        .regions
                        .get(successor.to.location.region)
                        .is_some_and(|region| region.kind == ZoneKind::Graveyard)
            })
            .peekable();
        if graveyard.peek().is_none() {
            continue;
        }
        let arrivals = graveyard
            .filter(|successor| !successor.object.is_token())
            .map(|successor| ObjectReference::Live(successor.object.id))
            .collect();
        facts.push(
            game,
            observation(
                flow,
                turn,
                HistoryObservationKind::CreatureDied {
                    snapshot: ObjectReference::LastKnown(transition.last_known.id),
                    arrivals,
                },
            ),
        );
    }
    Ok(())
}

/// An activated ability put on the stack locks the objects chosen for its
/// cost; those still on the battlefield and tapped were tapped to pay it
/// (602.2h). A sacrificed or discarded one is no permanent now.
fn tapped_for_ability_facts(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
    object: &crate::state::ObjectState,
    facts: &mut GameObservations,
) -> Result<(), EngineFault> {
    let ObjectRole::StackAbility(ability) = &object.role else {
        return Ok(());
    };
    if ability.is_copy || ability.kind != crate::state::StackAbilityKind::Activated {
        return Ok(());
    }
    let Some(context) = state.active_or_enclosing_flow(object.game) else {
        return Ok(());
    };
    let (flow, turn) = (context.address().flow, context.flow().turn.turn);
    for chosen in &ability.choices.ordered_objects {
        let ObjectReference::Live(permanent) = chosen else {
            continue;
        };
        let tapped = state.objects().get(*permanent).is_some_and(
            |permanent| matches!(&permanent.role, ObjectRole::Permanent(state) if state.tapped),
        );
        if tapped {
            facts.push(
                object.game,
                observation(
                    flow,
                    turn,
                    HistoryObservationKind::AbilityCostTapped {
                        permanent: Some(chosen.clone()),
                        source: ability.source.clone(),
                    },
                ),
            );
            let act = (ability.as_ref(), chosen);
            super::pair_history::crewed(state, pack, rules, object.game, act, facts)?;
        }
    }
    Ok(())
}

/// The draws of `(game, player, cards)`, a `CardsDrawn` event's parts.
fn draw_facts(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
    (game, player, batch): (GameInstanceId, PlayerId, &ZoneChangeBatch),
    facts: &mut GameObservations,
) -> Result<(), EngineFault> {
    let Some(context) = state.active_or_enclosing_flow(game) else {
        return Ok(());
    };
    let query = RulesQuery::for_flow(state, context.address(), pack, rules)
        .map_err(|_| EngineFault::ZoneTriggerRegion)?;
    let (flow, turn) = (query.address().flow, query.active_flow().turn.turn);
    let hand = query.location(ZoneKind::Hand, Some(player));
    let successors = batch
        .transitions
        .iter()
        .flat_map(|transition| &transition.successors)
        .filter(|successor| successor.object.game == game && successor.to.location == hand);
    let cards = successors
        .map(|successor| Some(ObjectReference::Live(successor.object.id)))
        .collect::<Vec<_>>();
    if !cards.is_empty() {
        if pack.tracks_player_acts() {
            let drawn = i64::try_from(cards.len()).map_err(|_| EngineFault::ProgramEvaluation)?;
            let tally = HistoryObservationKind::Tallied {
                player,
                tally: PlayerTally::CardDrawn,
                amount: GameInt::new(drawn),
            };
            facts.push(game, observation(flow, turn, tally));
        }
        // A draw occurrence is one transition. Only a draw whose instruction
        // reads the arrival emits this private receipt. It expires with that
        // hand incarnation, even if the same card later returns (rule 400.7).
        let receipt = if let [transition] = batch.transitions.as_slice()
            && transition.reason == crate::state::ZoneMoveReason::RetainedDraw
            && let [Some(object)] = cards.as_slice()
        {
            Some(HistoryObservationKind::Happened {
                object: object.clone(),
                happening: Happening::RetainedDraw,
            })
        } else {
            None
        };
        facts.push(
            game,
            observation(
                flow,
                turn,
                HistoryObservationKind::CardsDrawn { player, cards },
            ),
        );
        if let Some(receipt) = receipt {
            facts.push(game, observation(flow, turn, receipt));
        }
    }
    Ok(())
}

/// The facts of the turn in progress in `query`'s flow.
pub(super) fn this_turn(query: RulesQuery<'_>) -> impl Iterator<Item = &HistoryFactKind> + Clone {
    let flow = query.address().flow;
    let turn = query.active_flow().turn.turn;
    history(query).facts.iter().filter_map(move |fact| {
        (fact.span == HistorySpan::Turn && fact.flow == flow && fact.turn == turn)
            .then_some(&fact.kind)
    })
}

/// The facts of the game so far in `query`'s flow.
pub(super) fn this_game(query: RulesQuery<'_>) -> impl Iterator<Item = &HistoryFactKind> {
    let flow = query.address().flow;
    history(query).facts.iter().filter_map(move |fact| {
        (fact.span == HistorySpan::Game && fact.flow == flow).then_some(&fact.kind)
    })
}

fn history(query: RulesQuery<'_>) -> &RulesHistory {
    &query.active_game().rules_history
}

/// A damage dealt to a player this turn.
pub(super) struct PlayerDamage<'a> {
    /// The source, when it was a permanent.
    pub source: Option<&'a ObjectReference>,
    pub player: PlayerId,
    pub amount: i64,
    /// The source's permanent types as it dealt the damage, as runtime bits.
    pub types: u8,
}

/// Each damage dealt to a player in this turn.
pub(super) fn player_damage_this_turn(
    query: RulesQuery<'_>,
) -> impl Iterator<Item = PlayerDamage<'_>> {
    this_turn(query).filter_map(|kind| match kind {
        HistoryFactKind::Damage {
            source,
            source_types,
            recipient: HistoryRecipient::Player(player),
            amount,
            ..
        } => Some(PlayerDamage {
            source: source.as_ref(),
            player: *player,
            amount: amount.get(),
            types: *source_types,
        }),
        _ => None,
    })
}

/// The excess damage dealt to this object this turn (rule 120.10), also
/// after it left (608.2h). An object that returned is a new one (400.7).
/// Work: one pass of the facts of the turn.
pub(super) fn excess_damage_of(query: RulesQuery<'_>, object: &ObjectReference) -> Option<i64> {
    let wanted = query.information_reference(object)?;
    let found = this_turn(query).find_map(|kind| {
        let HistoryFactKind::Happened {
            object: kept,
            happening: Happening::ExcessDamaged(amount),
        } = kind
        else {
            return None;
        };
        (query.information_reference(kept).as_ref() == Some(&wanted)).then_some(*amount)
    });
    Some(found.map_or(0, i64::from))
}

/// Whether `source`, or any source when it is `None`, dealt damage to
/// `subject` this turn.
pub(super) fn damaged_this_turn(
    query: RulesQuery<'_>,
    source: Option<&ObjectReference>,
    subject: &ObjectReference,
) -> bool {
    damaged_object_this_turn(query, source, subject, None)
}

pub(super) fn damaged_creature_this_turn(
    query: RulesQuery<'_>,
    source: &ObjectReference,
    subject: &ObjectReference,
) -> bool {
    damaged_object_this_turn(query, Some(source), subject, Some(PermanentType::Creature))
}

fn damaged_object_this_turn(
    query: RulesQuery<'_>,
    source: Option<&ObjectReference>,
    subject: &ObjectReference,
    recipient_type: Option<PermanentType>,
) -> bool {
    this_turn(query).any(|kind| {
        matches!(kind, HistoryFactKind::Damage {
            source: dealt_by,
            recipient_types,
            recipient: HistoryRecipient::Object(object),
            ..
        } if object == subject
            && (source.is_none() || dealt_by.as_ref() == source)
            && recipient_type.is_none_or(|kind| recipient_types & kind.runtime_bit() != 0))
    })
}

/// Each creature that died this turn, by its snapshot.
pub(super) fn deaths_this_turn(query: RulesQuery<'_>) -> impl Iterator<Item = &ObjectReference> {
    death_receipts_this_turn(query).map(|(creature, _)| creature)
}

/// The exact battlefield and surviving graveyard incarnations for each death.
pub(super) fn death_receipts_this_turn(
    query: RulesQuery<'_>,
) -> impl Iterator<Item = (&ObjectReference, &[ObjectReference])> {
    this_turn(query).filter_map(|kind| match kind {
        HistoryFactKind::Died { creature, arrivals } => Some((creature, arrivals.as_slice())),
        _ => None,
    })
}

pub(super) fn damage_death_receipts<'a>(
    query: RulesQuery<'a>,
    source: &'a ObjectReference,
) -> impl Iterator<Item = (&'a ObjectReference, &'a [ObjectReference])> + 'a {
    death_receipts_this_turn(query)
        .filter(move |(creature, _)| super::damage_history::matches(query, source, creature))
}

/// The cards `player` drew this turn that are still in their hand, with the
/// order they were drawn in.
pub(super) fn drawn_this_turn(
    query: RulesQuery<'_>,
    player: PlayerId,
) -> impl Iterator<Item = (u32, vizier_core::ObjectId)> + '_ {
    let hand = query.location(ZoneKind::Hand, Some(player));
    this_turn(query).filter_map(move |kind| match kind {
        HistoryFactKind::Drew {
            player: drew,
            card: Some(ObjectReference::Live(card)),
            ordinal,
        } if *drew == player
            && query
                .object(*card)
                .is_some_and(|object| object.location == hand) =>
        {
            Some((*ordinal, *card))
        }
        _ => None,
    })
}

/// The last card `player` drew this turn, while it is in their hand.
pub(super) fn last_drawn_this_turn(
    query: RulesQuery<'_>,
    player: PlayerId,
) -> Option<vizier_core::ObjectId> {
    let last = this_turn(query)
        .filter_map(|kind| match kind {
            HistoryFactKind::Drew {
                player: drew,
                card,
                ordinal,
            } if *drew == player => Some((*ordinal, card.as_ref())),
            _ => None,
        })
        .max_by_key(|(ordinal, _)| *ordinal)?;
    let ObjectReference::Live(card) = last.1? else {
        return None;
    };
    let hand = query.location(ZoneKind::Hand, Some(player));
    query
        .object(*card)
        .is_some_and(|object| object.location == hand)
        .then_some(*card)
}

/// Whether `permanent` was tapped this turn to pay the cost of an ability
/// of `source`, which may since have left: both are compared as objects.
pub(super) fn tapped_for_ability_this_turn(
    query: RulesQuery<'_>,
    permanent: vizier_core::ObjectId,
    source: &ObjectReference,
) -> bool {
    let Some(source) = query.reference_object(source).map(|object| object.id) else {
        return false;
    };
    this_turn(query).any(|kind| {
        matches!(kind, HistoryFactKind::TappedForAbility {
            permanent: Some(ObjectReference::Live(tapped)),
            source: paid_for,
        } if *tapped == permanent
            && query.reference_object(paid_for).is_some_and(|object| object.id == source))
    })
}

/// The turn `player` last completed in `query`'s flow.
pub(super) fn last_completed_turn(query: RulesQuery<'_>, player: PlayerId) -> Option<TurnId> {
    let flow = query.address().flow;
    history(query)
        .facts
        .iter()
        .find_map(|fact| match fact.kind {
            HistoryFactKind::TurnEnded { player: ended }
                if ended == player && fact.flow == flow =>
            {
                Some(fact.turn)
            }
            _ => None,
        })
}
