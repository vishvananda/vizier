//! CR 702.170: plotting is a special action; its permission belongs to one
//! exiled incarnation and cannot be used until a later turn at sorcery timing.
use super::command::{BoundaryPlan, faulted, rejected};
use super::query::RulesQuery;
use super::{
    AbilityActivation, CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome,
};
use crate::state::{
    Duration, EffectId, EffectKind, EffectState, MagicEventKind, ObjectReference, ObjectRole,
    RegionPlacement, RuleQueryEffect, RuleQueryKind, RuleTag, RulesSource, TypedValue,
    ZoneChangeRequest, ZoneKind,
};
use std::collections::BTreeMap;
use vizier_content_magic::{AbilityDefinition, ProgramId};
use vizier_core::{CheckedI64, ObjectId, PlayerId};
use vizier_rules::ActionKind;

pub(super) const PLOT_CAST: RuleTag = RuleTag(702_170);

pub(super) fn is_hand_action(ability: &AbilityDefinition) -> bool {
    ability.kind == vizier_content_magic::AbilityKind::Activated
        && ability.active_zones.zones == [vizier_content_magic::AbilityZone::Hand]
        && ability.targets.is_empty()
        && ability.additional_costs.is_empty()
        && ability.activation.as_ref().is_some_and(|activation| {
            activation.timing == vizier_content_magic::ActivationTiming::Sorcery
                && !activation.taps_source
        })
}

fn ability(engine: &MagicEngine, activation: AbilityActivation) -> Option<&AbilityDefinition> {
    let definition = engine.card_definition(activation.source)?;
    engine
        .pack
        .abilities(definition)
        .into_iter()
        .find(|ability| {
            ability.ordinal == activation.ability_ordinal
                && is_hand_action(ability)
                && ability
                    .programs
                    .resolution
                    .and_then(|id| engine.pack.catalog().program(id))
                    .is_some_and(|program| {
                        super::program_action::contains(&program.operations, ActionKind::PlotCard)
                    })
        })
}

pub(super) fn is_plot_action(engine: &MagicEngine, activation: AbilityActivation) -> bool {
    ability(engine, activation).is_some()
}

fn payable(
    engine: &MagicEngine,
    player: PlayerId,
    activation: AbilityActivation,
) -> Option<super::mana::ManaPayment> {
    let ability = ability(engine, activation)?;
    let cost = ability.activation.as_ref()?.mana_cost?;
    let mut options = engine
        .pack
        .locked_cost_options(cost, &BTreeMap::new(), false)?;
    // A cost change of plotting applies to this special action (rule 118.7).
    for requirements in &mut options {
        engine.apply_static_cost_modifiers(
            super::in_flight::InFlightSubject::ActivatedAbility(activation),
            &crate::state::StackChoices::default(),
            requirements,
        )?;
    }
    let pool = &engine.player(player)?.mana;
    let permissions = engine.mana_spend_permissions_for_subject(
        player,
        super::in_flight::InFlightSubject::ActivatedAbility(activation),
    );
    options.into_iter().find_map(|requirements| {
        super::mana::spend_mana(
            pool,
            &requirements,
            &super::mana::ManaSpendKind::Other,
            &permissions,
            engine.unlimited_mana_for(player),
        )
    })
}

fn can_plot(engine: &MagicEngine, player: PlayerId, activation: AbilityActivation) -> bool {
    engine.owner(activation.source) == Some(player)
        && engine.object_in_player_region(activation.source, ZoneKind::Hand, player)
        && engine.sorcery_timing(player)
        && ability(engine, activation).is_some()
}

pub(super) fn execute(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    activation: AbilityActivation,
) -> MagicOutcome {
    if engine.priority_holder() != Some(meta.player) {
        return rejected(CommandRejection::NoPriority);
    }
    if !can_plot(engine, meta.player, activation) {
        return rejected(CommandRejection::CastTimingRestriction);
    }
    let Some(payment) = payable(engine, meta.player, activation) else {
        return rejected(CommandRejection::CannotPay);
    };
    let program = ability(engine, activation)
        .and_then(|ability| ability.programs.resolution)
        .expect("plot program");
    let Some(id) = engine
        .state
        .effects()
        .next_ids_with_limit(1, super::MAXIMUM_LIVE_ARENA_ENTRIES)
        .ok()
        .and_then(|mut ids| ids.pop())
    else {
        return faulted(EngineFault::EffectIdentity);
    };
    let mut plan = BoundaryPlan {
        before: vec![MagicEventKind::ManaChanged {
            game: engine.state.active_game_id(),
            player: meta.player,
            before: engine.player(meta.player).expect("player").mana.clone(),
            after: payment.remaining,
        }],
        ..Default::default()
    };
    let (permission, request) = mark(engine.rules_query(), activation.source, program, id);
    plan.before.push(permission);
    plan.zone_change_batches.push(vec![request]);
    engine.commit_with_state_based_plan(meta, RulesSource::Rule(PLOT_CAST), plan, meta.player)
}

/// The shared owner used by the hand action and by an effect plotting a card.
pub(super) fn mark(
    query: RulesQuery<'_>,
    object: ObjectId,
    program: ProgramId,
    id: EffectId,
) -> (MagicEventKind, ZoneChangeRequest) {
    let source = ObjectReference::Live(object);
    let turn = query.active_flow().turn.turn.0;
    let permission = MagicEventKind::EffectCreated(Box::new(EffectState {
        id,
        game: query.address().game,
        flow: Some(query.address().flow),
        source: RulesSource::Object(source.clone()),
        controller: query.owner(object),
        created_at: query.next_timestamp(),
        duration: Duration::Permanent,
        program,
        kind: EffectKind::Query(RuleQueryEffect {
            kind: RuleQueryKind::Permission,
            query: PLOT_CAST,
            predicate: None,
            priority: 0,
        }),
        captured: vec![
            TypedValue::Object(source),
            TypedValue::Integer(CheckedI64::new(i64::try_from(turn).expect("bounded turn"))),
        ],
    }));
    let request = ZoneChangeRequest::move_to(
        object,
        query.address().game,
        query.location(ZoneKind::Exile, None),
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    );
    (permission, request)
}

pub(super) fn permission_card(query: RulesQuery<'_>, effect: &EffectState) -> Option<ObjectId> {
    let EffectKind::Query(rule) = &effect.kind else {
        return None;
    };
    if rule.query != PLOT_CAST
        || rule.kind != RuleQueryKind::Permission
        || effect.game != query.address().game
        || effect.flow != Some(query.address().flow)
    {
        return None;
    }
    let [TypedValue::Object(card), TypedValue::Integer(_)] = effect.captured.as_slice() else {
        return None;
    };
    match super::linked_exile_mana::current_exiled_card(query, card)? {
        ObjectReference::Live(card) => Some(card),
        ObjectReference::LastKnown(_) => None,
    }
}

pub(super) fn can_cast(engine: &MagicEngine, player: PlayerId, object: ObjectId) -> bool {
    let query = engine.rules_query();
    if !query.has_effects() || query.owner(object) != Some(player) || !engine.sorcery_timing(player)
    {
        return false;
    }
    query.effects().any(|(_, effect)| {
        permission_card(query, effect) == Some(object) && effect.controller == Some(player)
            && matches!(effect.captured.last(), Some(TypedValue::Integer(turn)) if u64::try_from(turn.get()).is_ok_and(|turn| turn < query.active_flow().turn.turn.0))
    })
}

pub(super) fn hand_action_ordinals(
    engine: &MagicEngine,
    viewer: PlayerId,
    object: ObjectId,
) -> Vec<u32> {
    let Some(definition) = engine.card_definition(object) else {
        return Vec::new();
    };
    engine
        .pack
        .abilities(definition)
        .into_iter()
        .filter_map(|ability| {
            let activation = AbilityActivation {
                source: object,
                ability_ordinal: ability.ordinal,
            };
            (is_plot_action(engine, activation)
                && can_plot(engine, viewer, activation)
                && payable(engine, viewer, activation).is_some())
            .then_some(ability.ordinal)
        })
        .collect()
}

/// A committed plot permission is the observation, so ordinary exile is not
/// confused with becoming plotted. Effect-created plotting uses the same event.
pub(super) fn collect_plotted(
    query: RulesQuery<'_>,
    events: &[crate::state::CommittedEvent],
    output: &mut Vec<super::triggers::ObservedTrigger>,
) {
    for event in events {
        let MagicEventKind::EffectCreated(created) = &event.kind else {
            continue;
        };
        let Some(effect) = query
            .effects()
            .find_map(|(id, effect)| (id == created.id).then_some(effect))
        else {
            continue;
        };
        let Some(card) = permission_card(query, effect) else {
            continue;
        };
        let Some(definition) = query.card_definition(card) else {
            continue;
        };
        let Some(controller) = query.owner(card) else {
            continue;
        };
        for ability in query.pack.abilities(definition) {
            if ability.trigger.as_ref().is_none_or(|trigger| {
                trigger.event != vizier_content_magic::TriggerEventKind::BecomesPlotted
                    || trigger.subject != vizier_content_magic::TriggerSubject::Source
            }) {
                continue;
            }
            output.push(super::triggers::ObservedTrigger {
                address: query.address(),
                ability: ability.clone(),
                source: ObjectReference::Live(card),
                controller,
                caused_by: event.sequence,
                captured: vec![TypedValue::Object(ObjectReference::Live(card))],
            });
        }
    }
}
