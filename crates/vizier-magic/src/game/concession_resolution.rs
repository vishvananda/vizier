//! Stage departure and retain or finish the interrupted resolution.

use super::{EngineFault, MagicCommandMeta, MagicEngine};
use crate::game::command::{BoundaryPlan, BoundaryPreparation, InitialPlan, initial_mutations};
use crate::game::in_flight::{InFlightStage, InFlightSubject, PlayerChoicePurpose};
use crate::game::resolution_opponent_control::upkeep;
use crate::game::resolution_payment_stage;
use crate::state::{MagicEventKind, ObjectRole, ResolutionMutation, RulesSource};
use vizier_core::PlayerId;

pub(super) enum ResolutionPlan {
    Boundary {
        source: RulesSource,
        plan: Box<BoundaryPlan>,
        next: ResolutionNext,
    },
    Ordered {
        source: RulesSource,
        initial: InitialPlan,
        next: ResolutionNext,
    },
    CompletedDeparture {
        source: RulesSource,
        departure: Vec<MagicEventKind>,
        initial: InitialPlan,
        priority: PlayerId,
    },
}

pub(in crate::game) enum ResolutionNext {
    Complete(PlayerId),
    Decision(Box<crate::game::command::ResolutionDecision>),
}

impl ResolutionPlan {
    pub(super) fn boundary(source: RulesSource, plan: BoundaryPlan, next: ResolutionNext) -> Self {
        Self::Boundary {
            source,
            plan: Box::new(plan),
            next,
        }
    }

    pub(super) fn ordered(source: RulesSource, plan: InitialPlan, next: ResolutionNext) -> Self {
        Self::Ordered {
            source,
            initial: plan,
            next,
        }
    }

    pub(super) fn commit(
        self,
        engine: &mut MagicEngine,
        meta: MagicCommandMeta,
    ) -> crate::MagicOutcome {
        match self {
            Self::Boundary { source, plan, next } => match next {
                ResolutionNext::Complete(player) => {
                    engine.commit_prepared_plan(meta, source, *plan, Some(player))
                }
                ResolutionNext::Decision(decision) => {
                    engine.commit_resolution_pause(meta, source, *plan, *decision)
                }
            },
            Self::Ordered {
                source,
                initial,
                next,
            } => match next {
                ResolutionNext::Complete(player) => {
                    engine.commit_prepared_initial(meta, source, initial, Some(player))
                }
                ResolutionNext::Decision(decision) => {
                    engine.commit_resolution_pause_initial(meta, source, initial, *decision)
                }
            },
            Self::CompletedDeparture {
                source,
                departure,
                initial,
                priority,
            } => engine.commit_prepared_initial_with_prefixes(
                meta,
                source,
                vec![vec![ResolutionMutation::Events(departure)]],
                initial,
                Some(priority),
            ),
        }
    }
}

#[path = "concession_resolution_choice.rs"]
mod choice;

#[path = "concession_resolution_refresh.rs"]
mod decision;

#[path = "concession_multiplayer_group.rs"]
pub(in crate::game) mod multiplayer;

pub(super) fn prepare(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    departure: &[MagicEventKind],
) -> Result<Option<ResolutionPlan>, EngineFault> {
    if engine
        .in_flight
        .as_ref()
        .is_some_and(|cursor| cursor.address != engine.state.active_flow_address())
    {
        return Ok(None);
    }
    if let Some(plan) = continued(engine, meta, departure)? {
        return Ok(Some(plan));
    }
    // Nothing answers in the place of the leaving player. Their spell or
    // ability leaves the game, and the resolution ends with it. Rule 608.2m
    // would carry out the instructions after the question. The question of
    // another player has to stay open, so that concession is refused.
    let own_wait = engine
        .in_flight
        .as_ref()
        .is_some_and(|cursor| cursor.decision_player == meta.player);
    leaving_resolution(engine, meta.player)
        .filter(|_| own_wait)
        .map(|object| leaves_with_its_player(engine, meta, departure, object))
        .transpose()
}

/// The resolution that goes on after the departure, when one of the waits
/// knows how to.
fn continued(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    departure: &[MagicEventKind],
) -> Result<Option<ResolutionPlan>, EngineFault> {
    if let Some(plan) = choice::prepare(engine, meta, departure)? {
        return Ok(Some(plan));
    }
    if let Some(plan) = multiplayer::prepare(engine, meta, departure)? {
        return Ok(Some(plan));
    }
    let Some(cursor) = &engine.in_flight else {
        return Ok(None);
    };
    let InFlightSubject::ResolutionAbility(object) = cursor.subject else {
        return Ok(None);
    };
    // The "may" of an ability is open and another player leaves.
    if cursor.decision_player != meta.player
        && crate::game::optional_resolution::is_pending(engine, object)
    {
        return optional_prompt(engine, meta, departure, cursor.clone());
    }
    if crate::game::resolution_each_player_ante::is_pending(engine, cursor) {
        return each_player_ante(engine, meta, departure, object).map(Some);
    }
    if let InFlightStage::Payment(choices) = &cursor.stage
        && crate::game::triggers::each_player_damage_payment::current_payer(engine, object, choices)
            == Some(cursor.decision_player)
    {
        return each_player_damage_payment(engine, meta, departure, cursor.clone());
    }
    let Some(ability) = engine.rules_query().resolution_ability(object) else {
        return Ok(None);
    };
    let definition = engine
        .pack
        .catalog()
        .ability(ability.definition)
        .ok_or(EngineFault::AbilityDefinition)?;
    let Some(payment) = &definition.resolution_payment else {
        return number_choice(engine, meta, departure);
    };
    let mandatory_group = matches!(
        &cursor.stage,
        InFlightStage::ObjectGroupChoice {
            kind: crate::ObjectGroupChoiceKind::CostPayment,
            ..
        } if crate::game::resolution_object_payment::mandatory(engine.rules_query(), object)
    );
    let choices = match &cursor.stage {
        InFlightStage::ObjectGroupChoice { .. } if mandatory_group => {
            crate::state::StackChoices::default()
        }
        InFlightStage::Payment(choices) => choices.clone(),
        InFlightStage::ObjectChoice { candidates, chosen }
            if matches!(
                payment.cost,
                vizier_content_magic::ResolutionPaymentCost::FixedPlayerCounters { .. }
                    | vizier_content_magic::ResolutionPaymentCost::Life { .. }
                    | vizier_content_magic::ResolutionPaymentCost::SourceCounters { .. }
            ) && chosen.is_empty()
                && crate::game::resolution_resource_payment::current_candidates(
                    engine.rules_query(),
                    object,
                )
                .as_ref()
                    == Some(candidates) =>
        {
            crate::state::StackChoices::default()
        }
        InFlightStage::Variables { choices, .. }
            if matches!(
                (&payment.cost, &definition.resolution_number_choice),
                (
                    vizier_content_magic::ResolutionPaymentCost::AnyAmount
                        | vizier_content_magic::ResolutionPaymentCost::AnyLife { .. }
                        | vizier_content_magic::ResolutionPaymentCost::PlayerCounters { .. },
                    None
                ) | (
                    vizier_content_magic::ResolutionPaymentCost::SourceCounters { .. },
                    Some(_)
                )
            ) =>
        {
            choices.clone()
        }
        _ => return Ok(None),
    };
    let player = cursor.decision_player;
    let upkeep_control = upkeep::supports(engine.rules_query(), &ability);
    let sequential_opponents =
        payment.payer == vizier_content_magic::TriggerPlayer::FirstWillingOpponent;
    let payer_matches = if sequential_opponents {
        resolution_payment_stage::mana_payer_matches(&*engine, object, player) == Some(true)
    } else {
        crate::game::triggers::resolution_trigger_player(
            engine.rules_query(),
            &ability,
            payment.payer,
        ) == Some(player)
    };
    if !payer_matches {
        return Ok(None);
    }
    let next = (sequential_opponents && player == meta.player)
        .then(|| {
            resolution_payment_stage::next_opponent_payer(
                engine.rules_query(),
                ability.controller,
                player,
            )
        })
        .flatten();
    let mut cursor = cursor.clone();
    let (source, mut prefix, staged) = staged_departure(engine, meta, departure, object)?;
    let prepared = engine.query_staged_state(staged, |query| {
        if mandatory_group && !query.rules_query().player_is_playing(player) {
            return Ok(Some((
                BoundaryPlan {
                    after: vec![crate::game::resolve::stop_resolving(query, object)],
                    ..BoundaryPlan::default()
                },
                ResolutionNext::Complete(query.priority_starter()),
            )));
        }
        let payable = !mandatory_group
            || crate::game::resolution_object_payment::current_choice(query, object)
                .is_some_and(|(_, group)| group.minimum <= group.maximum);
        if payable && (player != meta.player || next.is_some()) {
            if let Some(next) = next {
                cursor.clear_mana_sources();
                cursor.activated_special_mana.clear();
                cursor.begin_payment_for_player(next, crate::state::StackChoices::default())?;
            }
            return decision::refresh(query, meta, cursor).map(|decision| {
                decision.map(|decision| {
                    (
                        BoundaryPlan::default(),
                        ResolutionNext::Decision(Box::new(decision)),
                    )
                })
            });
        }
        if !payable && upkeep_control {
            let (_, plan, decision) = upkeep::unpaid_plan(
                query,
                meta,
                object,
                crate::game::triggers::ResolutionPaymentContext {
                    choices,
                    source_plan: crate::game::payment::ManaSourcePaymentPlan::default(),
                    payment_change: Vec::new(),
                    zone_change_requests: Vec::new(),
                },
            )?;
            if let Some(decision) = decision {
                return Ok(Some((plan, ResolutionNext::Decision(Box::new(decision)))));
            }
            let BoundaryPreparation::Ready(plan) = query.prepare_boundary_plan(plan)? else {
                return Ok(None);
            };
            return Ok(Some((
                *plan,
                ResolutionNext::Complete(query.priority_starter()),
            )));
        }
        let reference = query
            .active_flow()
            .stack
            .resolving
            .as_ref()
            .filter(|reference| {
                crate::state::object_information::incarnation(&query.state, reference)
                    == Some(object)
            })
            .ok_or(EngineFault::StackObject)?
            .clone();
        let Some(plan) = query.declined_resolution_plan(&reference, choices)? else {
            return Ok(None);
        };
        let BoundaryPreparation::Ready(plan) = query.prepare_boundary_plan(plan)? else {
            // A new choice needs a retained resolution continuation. Do not
            // silently answer it, or publish only the first half of this command.
            return Ok(None);
        };
        Ok(Some((
            *plan,
            ResolutionNext::Complete(query.priority_starter()),
        )))
    })?;
    let Some((mut plan, next)) = prepared else {
        return Ok(None);
    };
    if let ResolutionNext::Complete(priority) = next {
        // The resolution plan reads the departed position after observers
        // flush control changes at the end of the departure prefix.
        return Ok(Some(ResolutionPlan::CompletedDeparture {
            source,
            departure: prefix,
            initial: initial_mutations(plan),
            priority,
        }));
    }
    prefix.append(&mut plan.before);
    plan.before = prefix;
    Ok(Some(ResolutionPlan::boundary(source, plan, next)))
}

/// The spell or ability that waits for an answer, of any player, and that
/// the leaving player controls. A spell whose resolution has not started is
/// named by the cursor.
pub(in crate::game) fn leaving_resolution(
    engine: &MagicEngine,
    player: PlayerId,
) -> Option<vizier_core::ObjectId> {
    let cursor = engine.in_flight.as_ref()?;
    let object = engine
        .active_flow()
        .stack
        .live_resolving()
        .or(match cursor.subject {
            InFlightSubject::ResolutionAbility(object)
            | InFlightSubject::ResolutionSpell(object) => Some(object),
            InFlightSubject::Cast(_)
            | InFlightSubject::CastBack(_)
            | InFlightSubject::PlayLand(_)
            | InFlightSubject::ActivatedAbility(_)
            | InFlightSubject::ReturnEntry(_)
            | InFlightSubject::SpecialAction(_)
            | InFlightSubject::TurnUntap(_)
            | InFlightSubject::CombatDamage
            | InFlightSubject::CombatDamageAssignment
            | InFlightSubject::CombatDeclaration
            | InFlightSubject::TurnBoundary
            | InFlightSubject::TriggerPlacement(_)
            | InFlightSubject::OpeningHand => None,
        })?;
    (engine.rules_query().controller(object) == Some(player)).then_some(object)
}

/// The object leaves with its player (rule 800.4a), and so does the question,
/// with every choice that its resolution had not finished. The game goes on.
fn leaves_with_its_player(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    departure: &[MagicEventKind],
    object: vizier_core::ObjectId,
) -> Result<ResolutionPlan, EngineFault> {
    // A departed card has no row, so the object must not still name the
    // cards that it had picked out.
    let release = engine
        .rules_query()
        .object(object)
        .and_then(|row| match &row.role {
            ObjectRole::StackAbility(ability) => Some(&ability.choices),
            ObjectRole::Spell(spell) => Some(&spell.choices),
            ObjectRole::ZoneCard
            | ObjectRole::Permanent(_)
            | ObjectRole::InherentAbility(_)
            | ObjectRole::Emblem { .. } => None,
        })
        .filter(|choices| !choices.ordered_objects.is_empty())
        .map(|choices| {
            let before = choices.clone();
            let mut after = before.clone();
            after.ordered_objects.clear();
            MagicEventKind::StackChoicesChanged {
                object,
                before: Box::new(before),
                after: Box::new(after),
            }
        });
    let departure: Vec<_> = release
        .into_iter()
        .chain(departure.iter().cloned())
        .collect();
    let (source, mut prefix, staged) = staged_departure(engine, meta, &departure, object)?;
    let priority = engine.query_staged_state(staged, |query| Ok(query.priority_starter()))?;
    // The object is gone, so nothing resolves any more. Another object can
    // start to resolve only then.
    prefix.push(crate::game::resolve::stop_resolving(engine, object));
    Ok(ResolutionPlan::CompletedDeparture {
        source,
        departure: prefix,
        initial: InitialPlan::default(),
        priority,
    })
}

fn optional_prompt(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    departure: &[MagicEventKind],
    cursor: crate::game::in_flight::InFlightAction,
) -> Result<Option<ResolutionPlan>, EngineFault> {
    let (source, before, staged) =
        staged_departure(engine, meta, departure, cursor.subject.object())?;
    let renewed =
        engine.query_staged_state(staged, |query| decision::refresh(query, meta, cursor))?;
    Ok(renewed.map(|decision| {
        let plan = BoundaryPlan {
            before,
            ..BoundaryPlan::default()
        };
        let next = ResolutionNext::Decision(Box::new(decision));
        ResolutionPlan::boundary(source, plan, next)
    }))
}

fn each_player_ante(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    departure: &[MagicEventKind],
    object: vizier_core::ObjectId,
) -> Result<ResolutionPlan, EngineFault> {
    let (source, mut prefix, staged) = staged_departure(engine, meta, departure, object)?;
    let (mut plan, next) = engine.query_staged_state(staged, |staged| {
        let (plan, choice) =
            crate::game::resolution_each_player_ante::after_departure(staged, object)?;
        let Some(decision) = choice else {
            let BoundaryPreparation::Ready(plan) = staged.prepare_boundary_plan(plan)? else {
                return Err(EngineFault::InvalidResolutionEffect);
            };
            return Ok((*plan, ResolutionNext::Complete(staged.priority_starter())));
        };
        Ok((plan, ResolutionNext::Decision(Box::new(decision))))
    })?;
    prefix.append(&mut plan.before);
    plan.before = prefix;
    Ok(ResolutionPlan::boundary(source, plan, next))
}

fn each_player_damage_payment(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    departure: &[MagicEventKind],
    mut cursor: crate::game::in_flight::InFlightAction,
) -> Result<Option<ResolutionPlan>, EngineFault> {
    use crate::game::triggers::each_player_damage_payment as payment;

    let object = cursor.subject.object();
    let InFlightStage::Payment(choices) = cursor.stage.clone() else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let (source, mut prefix, staged) = staged_departure(engine, meta, departure, object)?;
    let (mut plan, next) = engine.query_staged_state(staged, |staged| {
        if staged.rules_query().resolution_ability(object).is_none() {
            return Ok((
                BoundaryPlan::default(),
                ResolutionNext::Complete(staged.priority_starter()),
            ));
        }
        if let Some(next) = payment::departure_decision(staged, object, &choices)? {
            let next = if next.player == cursor.decision_player {
                cursor.stage = next.stage;
                decision::refresh(staged, meta, cursor)?
                    .ok_or(EngineFault::InvalidInFlightCursor)?
            } else {
                next
            };
            return Ok((
                BoundaryPlan::default(),
                ResolutionNext::Decision(Box::new(next)),
            ));
        }
        let (plan, damage_choice) = payment::departure_damage(staged, object)?;
        let next = damage_choice.map_or_else(
            || ResolutionNext::Complete(staged.priority_starter()),
            |decision| ResolutionNext::Decision(Box::new(decision)),
        );
        Ok((plan, next))
    })?;
    prefix.append(&mut plan.before);
    plan.before = prefix;
    Ok(Some(ResolutionPlan::boundary(source, plan, next)))
}

fn number_choice(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    departure: &[MagicEventKind],
) -> Result<Option<ResolutionPlan>, EngineFault> {
    let Some(cursor) = &engine.in_flight else {
        return Ok(None);
    };
    let choices = match &cursor.stage {
        InFlightStage::Variables { choices, .. }
        | InFlightStage::PlayerChoice {
            purpose: PlayerChoicePurpose::ResolutionNumber(choices),
            ..
        } => choices.clone(),
        _ => return Ok(None),
    };
    if engine
        .resolution_effect_variable(cursor.subject.object())?
        .is_none()
    {
        return Ok(None);
    }
    let mut cursor = cursor.clone();
    let (source, prefix, staged) =
        staged_departure(engine, meta, departure, cursor.subject.object())?;
    let renewed = engine.query_staged_state(staged, |query| {
        if !query
            .rules_query()
            .player_is_playing(cursor.decision_player)
            || matches!(cursor.stage, InFlightStage::PlayerChoice { .. })
        {
            let Some((player, candidates)) =
                crate::game::resolution_number_player::replacement(query, cursor.subject)
            else {
                return Ok(None);
            };
            cursor.decision_player = player;
            cursor.stage = InFlightStage::PlayerChoice {
                candidates,
                purpose: PlayerChoicePurpose::ResolutionNumber(choices),
            };
        }
        decision::refresh(query, meta, cursor)
    })?;
    Ok(renewed.map(|decision| {
        ResolutionPlan::boundary(
            source,
            BoundaryPlan {
                before: prefix,
                ..BoundaryPlan::default()
            },
            ResolutionNext::Decision(Box::new(decision)),
        )
    }))
}

fn staged_departure(
    engine: &MagicEngine,
    meta: MagicCommandMeta,
    departure: &[MagicEventKind],
    object: vizier_core::ObjectId,
) -> Result<(RulesSource, Vec<MagicEventKind>, crate::state::MagicState), EngineFault> {
    let source = RulesSource::Object(
        engine
            .rules_query()
            .resolution_reference(object)
            .ok_or(EngineFault::StackObject)?,
    );
    let mut prefix = Vec::new();
    if engine.active_flow().stack.resolving.is_none() {
        prefix.push(crate::game::resolve::start_resolving(engine, object));
    }
    prefix.extend_from_slice(departure);
    let address = engine.state.active_flow_address();
    let priority = departure
        .iter()
        .rev()
        .find_map(|event| match event {
            MagicEventKind::PriorityChanged {
                game, flow, after, ..
            } if *game == address.game && *flow == address.flow => Some(after),
            _ => None,
        })
        .unwrap_or(&engine.active_flow().priority);
    if *priority != crate::state::PriorityState::Unavailable {
        prefix.push(MagicEventKind::PriorityChanged {
            game: address.game,
            flow: address.flow,
            before: priority.clone(),
            after: crate::state::PriorityState::Unavailable,
        });
    }
    let staged = engine.preview_boundary_prefix(
        meta,
        source.clone(),
        BoundaryPlan {
            before: prefix.clone(),
            ..BoundaryPlan::default()
        },
    )?;
    Ok((source, prefix, staged))
}
