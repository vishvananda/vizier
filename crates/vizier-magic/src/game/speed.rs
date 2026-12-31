//! Start your engines!: speed is player state, not a counter or card fact.
use super::query::RulesQuery;
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::CardPack;
use crate::state::{
    CharacteristicQuery, CharacteristicRules, CommittedEvent, GameInt, InherentAbilityKind,
    InherentAbilityState, MagicEventKind, MagicState, ObjectProvenance, ObjectRole, ObjectState,
    PendingTrigger, PendingTriggerOrigin, PlayerSpeed, Representation, RuleTag, RulesSource,
    TriggerPlacement, ZoneChangeRequest, ZoneKind,
};
use std::collections::{BTreeMap, BTreeSet};
use vizier_core::{ObjectId, PlayerId};

pub(super) const RULE: RuleTag = RuleTag(702_179);

pub(super) fn starting_mutations(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    checked: bool,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let Some(keyword) = pack
        .catalog()
        .registries
        .keywords
        .id_for("Start your engines!")
    else {
        return Ok(Vec::new());
    };
    let mut query = CharacteristicQuery::cached(state, pack.catalog(), rules, checked);
    let mut players = BTreeSet::new();
    for object in super::query::objects_in(
        state,
        super::query::location(state, ZoneKind::Battlefield, None),
    ) {
        let Some(ObjectRole::Permanent(permanent)) = state.objects().get(*object).map(|v| &v.role)
        else {
            continue;
        };
        if permanent.phased_out {
            continue;
        }
        let characteristics = query
            .derive(*object)
            .map_err(|_| EngineFault::Characteristics)?;
        if characteristics.keywords.contains(&keyword)
            && let Some(player) = characteristics.controller
        {
            players.insert(player);
        }
    }
    let game = state.active_instance();
    Ok(players
        .into_iter()
        .filter_map(|player| {
            let before = game.players.get(&player)?.speed;
            (before.value == 0).then_some(MagicEventKind::SpeedChanged {
                game: state.active_game_id(),
                player,
                before,
                after: PlayerSpeed {
                    value: 1,
                    triggered_turn: None,
                },
            })
        })
        .collect())
}

/// The flag is committed when the trigger is raised, so countering it does not
/// allow another trigger this turn. Multiple opponents in one damage event
/// produce just one inherent ability for each eligible player.
pub(super) fn after_event(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    event: &CommittedEvent,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let mut losses = Vec::new();
    match &event.kind {
        MagicEventKind::LifeChanged {
            game,
            player,
            before,
            after,
        } if after < before => losses.push((*game, *player)),
        MagicEventKind::DamageDealt(damage) => {
            for recipient in damage
                .assignments
                .iter()
                .filter(|assignment| {
                    assignment
                        .infect
                        .as_ref()
                        .is_none_or(|damage| damage.creatures_only)
                })
                .flat_map(|assignment| &assignment.recipients)
            {
                if let crate::state::DamageRecipient::Player {
                    game,
                    player,
                    amount,
                } = recipient
                    && *amount > GameInt::ZERO
                {
                    losses.push((*game, *player));
                }
            }
        }
        _ => return Ok(Vec::new()),
    }
    let mut address = state.active_flow_address();
    let mut mutations = Vec::new();
    let mut next_trigger = state.next_trigger.0;
    loop {
        let query = RulesQuery::for_flow(state, address, pack, rules)
            .map_err(|_| EngineFault::InvalidInFlightCursor)?;
        let active = query.active_flow().turn.player.id();
        let turn = query.active_flow().turn.turn;
        if let Some(player) = query.player(active) {
            let before = player.speed;
            if matches!(
                query.active_game().status,
                crate::state::GameInstanceStatus::Running
            ) && crate::state::player_is_playing(state, address.game, active)
                && before.value > 0
                && before.value < 4
                && before.triggered_turn != Some(turn)
                && losses.iter().any(|(game, opponent)| {
                    *game == address.game && query.players_are_opponents(active, *opponent)
                })
            {
                let after = PlayerSpeed {
                    triggered_turn: Some(turn),
                    ..before
                };
                mutations.push(MagicEventKind::SpeedChanged {
                    game: address.game,
                    player: active,
                    before,
                    after,
                });
                let before = query.active_flow().pending_triggers.clone();
                let mut after = before.clone();
                after.push_back(PendingTrigger {
                    id: crate::state::TriggerId(next_trigger),
                    origin: PendingTriggerOrigin::Inherent(InherentAbilityKind::IncreaseSpeed),
                    placement: TriggerPlacement::Waiting,
                    controller: active,
                    caused_by: event.sequence,
                    captured: Vec::new(),
                });
                next_trigger = next_trigger.checked_add(1).ok_or(EngineFault::Arena)?;
                mutations.push(MagicEventKind::PendingTriggersChanged {
                    game: address.game,
                    flow: address.flow,
                    before,
                    after,
                });
            }
        }
        let Some(parent) = &query.active_game().parent else {
            break;
        };
        address = crate::state::FlowAddress {
            game: parent.game,
            flow: parent.flow,
        };
    }
    Ok(mutations)
}

pub(super) fn stack_object(
    state: &MagicState,
    id: ObjectId,
    trigger: &PendingTrigger,
    kind: InherentAbilityKind,
) -> ObjectState {
    let ability = InherentAbilityState {
        controller: trigger.controller,
        trigger: trigger.id,
        kind,
        created_by: state.next_event,
        subject: match trigger.captured.as_slice() {
            [crate::state::TypedValue::Object(subject)]
                if kind == InherentAbilityKind::MonarchTransfer =>
            {
                Some(subject.clone())
            }
            _ => None,
        },
    };
    ObjectState {
        id,
        game: state.active_game_id(),
        location: super::query::location(state, ZoneKind::Stack, None),
        representation: Representation::InherentAbility(ability.clone()),
        role: ObjectRole::InherentAbility(ability),
        keyword_counter_stamps: None,
        counters: BTreeMap::new(),
        designations: crate::state::SharedDesignationSet::new(),
        provenance: ObjectProvenance::created(id, state.next_event),
        created_at: state.next_timestamp,
        entered_location_at: state.next_timestamp,
    }
}

/// A floor cannot start an engine or raise a player's speed. Retain the
/// once-per-turn record when a player drops below maximum speed.
fn reduced(before: PlayerSpeed, amount: i64, floor: i64) -> Option<PlayerSpeed> {
    let current = i64::from(before.value);
    let next = current.saturating_sub(amount).max(floor).max(1);
    (next < current).then(|| PlayerSpeed {
        value: u8::try_from(next).expect("positive speed below the previous u8"),
        ..before
    })
}

pub(super) fn reduce_event(
    query: RulesQuery<'_>,
    player: PlayerId,
    amount: i64,
    floor: i64,
) -> Option<MagicEventKind> {
    let before = query.player(player)?.speed;
    Some(MagicEventKind::SpeedChanged {
        game: query.address().game,
        player,
        before,
        after: reduced(before, amount, floor)?,
    })
}

pub(super) fn increase_event(query: RulesQuery<'_>, player: PlayerId) -> Option<MagicEventKind> {
    let before = query.player(player)?.speed;
    (before.value > 0 && before.value < 4).then_some(MagicEventKind::SpeedChanged {
        game: query.address().game,
        player,
        before,
        after: PlayerSpeed {
            value: before.value + 1,
            ..before
        },
    })
}

pub(super) fn resolve(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    ability: &InherentAbilityState,
) -> MagicOutcome {
    let program = match ability.kind {
        InherentAbilityKind::IncreaseSpeed => vizier_content_magic::speed_program::increase(),
        InherentAbilityKind::MonarchDraw | InherentAbilityKind::MonarchTransfer => {
            return super::monarch::resolve(engine, meta, object, ability);
        }
        InherentAbilityKind::TakeInitiative(_) | InherentAbilityKind::VentureIntoUndercity => {
            return super::initiative::resolve(engine, meta, object, ability);
        }
        InherentAbilityKind::Radiation => {
            return super::radiation::resolve(engine, meta, object, ability);
        }
        InherentAbilityKind::Planeswalking => {
            return super::planar_die::resolve(engine, meta, object, ability);
        }
    };
    let result = (|| {
        let report = engine
            .pack
            .ruleset()
            .verify(&program)
            .map_err(|_| EngineFault::ProgramEvaluation)?;
        let effects = super::evaluator::evaluate_verified(
            &engine.rules_query(),
            engine.pack.ruleset(),
            &program,
            report,
            vec![super::evaluator::RuntimeValue::Player(ability.controller)],
        )
        .map_err(|_| EngineFault::ProgramEvaluation)?;
        let mut mutations = vec![super::resolve::start_resolving(engine, object)];
        for effect in effects {
            let super::evaluator::ProgramEffect::CoreAction(
                super::evaluator::CoreActionEffect::IncreaseSpeed { player },
            ) = effect
            else {
                return Err(EngineFault::ProgramEvaluation);
            };
            mutations.extend(increase_event(engine.rules_query(), player));
        }
        mutations.push(MagicEventKind::InherentAbilityRemoved {
            object: Box::new(
                engine
                    .rules_query()
                    .object(object)
                    .ok_or(EngineFault::StackObject)?
                    .clone(),
            ),
        });
        Ok(super::command::BoundaryPlan {
            before: mutations,
            zone_change_batches: Vec::new(),
            after: vec![super::resolve::stop_resolving(engine, object)],
            ..Default::default()
        })
    })();
    match result {
        Ok(plan) => engine.commit_with_state_based_plan(
            meta,
            RulesSource::Rule(RULE),
            plan,
            engine.priority_starter(),
        ),
        Err(error) => super::command::faulted(error),
    }
}

pub(super) fn visible_text(kind: InherentAbilityKind) -> Vec<crate::VisibleRulesTextBlock> {
    let text = match kind {
        InherentAbilityKind::MonarchDraw => "At the beginning of your end step, draw a card.",
        InherentAbilityKind::MonarchTransfer => {
            "Whenever a creature deals combat damage to you, its controller becomes the monarch."
        }
        InherentAbilityKind::TakeInitiative(_) => {
            "Whenever one or more creatures a player controls deal combat damage to the player who has the initiative, the controller of those creatures takes the initiative."
        }
        InherentAbilityKind::VentureIntoUndercity => "Venture into Undercity.",
        InherentAbilityKind::Radiation => super::radiation::RULES_TEXT,
        InherentAbilityKind::Planeswalking => super::planar_die::RULES_TEXT,
        InherentAbilityKind::IncreaseSpeed => {
            "Whenever one or more opponents lose life during your turn, if your speed is less than 4, increase your speed by 1. This ability triggers only once each turn."
        }
    };
    vec![crate::VisibleRulesTextBlock {
        tokens: vec![crate::VisibleRulesTextToken {
            kind: crate::VisibleRulesTextTokenKind::Text,
            text: text.to_owned(),
        }],
        provenance: crate::VisibleRulesTextProvenance::Granted,
        ability: None,
    }]
}

pub(super) fn retirement_events(
    state: &MagicState,
    requests: &mut Vec<ZoneChangeRequest>,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    if !has_inherent_ability(state, requests) {
        return Ok(Vec::new());
    }
    retirement_events_slow(state, requests)
}

pub(super) fn retirement_events_cow(
    state: &MagicState,
    requests: &mut std::borrow::Cow<'_, [ZoneChangeRequest]>,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    if !has_inherent_ability(state, requests) {
        return Ok(Vec::new());
    }
    retirement_events_slow(state, requests.to_mut())
}

fn has_inherent_ability(state: &MagicState, requests: &[ZoneChangeRequest]) -> bool {
    requests.iter().any(|request| {
        state
            .objects()
            .get(request.object)
            .is_some_and(|object| matches!(object.role, ObjectRole::InherentAbility(_)))
    })
}

#[cold]
#[inline(never)]
fn retirement_events_slow(
    state: &MagicState,
    requests: &mut Vec<ZoneChangeRequest>,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let mut events = Vec::new();
    let mut kept = Vec::new();
    for request in requests.drain(..) {
        if let Some(object) = state.objects().get(request.object)
            && matches!(object.role, ObjectRole::InherentAbility(_))
        {
            if request.destination != crate::state::ZoneDestination::Retire {
                return Err(EngineFault::ZoneChange);
            }
            events.push(MagicEventKind::InherentAbilityRemoved {
                object: Box::new(object.clone()),
            });
        } else {
            kept.push(request);
        }
    }
    *requests = kept;
    Ok(events)
}

#[cfg(test)]
mod reduction_tests {
    use super::{PlayerSpeed, reduced};
    use crate::state::TurnId;

    #[test]
    fn reduction_preserves_trigger_and_respects_lower_bound() {
        let before = PlayerSpeed {
            value: 4,
            triggered_turn: Some(TurnId(7)),
        };
        assert_eq!(
            reduced(before, 1, 1),
            Some(PlayerSpeed { value: 3, ..before })
        );
        assert_eq!(
            reduced(before, i64::MAX, 2),
            Some(PlayerSpeed { value: 2, ..before })
        );
        assert_eq!(reduced(before, 0, 1), None);
        assert_eq!(reduced(before, 4, 5), None);
        assert_eq!(reduced(PlayerSpeed::default(), 1, 1), None);
        let one = PlayerSpeed { value: 1, ..before };
        assert_eq!(reduced(one, 1, 1), None);
    }
}
