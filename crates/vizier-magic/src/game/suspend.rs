//! Suspend's hand special action and its typed printed cost.

use std::collections::BTreeMap;

use vizier_content_magic::{AbilityDefinition, SuspendDefinition};
use vizier_core::{CheckedI64, ObjectId, PlayerId};

use super::command::{BoundaryPlan, faulted, rejected};
use super::in_flight::{InFlightAction, InFlightStage};
use super::mana::{ManaSpendKind, spend_mana};
use super::query::RulesQuery;
use super::triggers::ObservedTrigger;
use super::{
    AbilityActivation, CommandRejection, MagicCommandMeta, MagicEngine, MagicOutcome,
    PendingVariable,
};
use crate::state::{
    CommittedEvent, MagicEventKind, ObjectReference, ObjectRole, RegionPlacement, RuleTag,
    RulesSource, TypedValue, VariableId, ZoneChangeRequest, ZoneKind,
};

pub(super) const SUSPEND_RULE: RuleTag = RuleTag(70_262);
pub(super) const LAST_REMOVED_RULE: RuleTag = RuleTag(70_263);
pub(super) use crate::state::SUSPEND_CAST;

/// The last-counter occurrence uses the printed upkeep definition, with a
/// distinct native marker selecting its continuation. Only that pinned
/// suspend producer can issue this public capture shape.
pub(super) fn last_counter_capture_valid(
    ability: &AbilityDefinition,
    catalog: &vizier_content_magic::DefinitionCatalog,
    captured: &[TypedValue],
) -> bool {
    let vizier_content_magic::AbilityOwner::Face(face) = ability.owner else {
        return false;
    };
    if catalog
        .registries
        .mechanics
        .id_for("internal.gained_suspend")
        == Some(ability.mechanic)
    {
        return captured == [TypedValue::Rule(LAST_REMOVED_RULE)];
    }
    captured == [TypedValue::Rule(LAST_REMOVED_RULE)]
        && catalog.registries.mechanics.id_for("casting.suspend") == Some(ability.mechanic)
        && catalog
            .face(face)
            .is_some_and(|face| face.suspend.is_some())
        && ability.active_zones.zones == [vizier_content_magic::AbilityZone::Exile]
        && ability.trigger.as_ref().is_some_and(|trigger| {
            trigger.event == vizier_content_magic::TriggerEventKind::StepOrPhase
                && trigger.additional_events.is_empty()
                && trigger.step == Some(vizier_content_magic::TriggerStep::Upkeep)
                && trigger.captures.is_empty()
                && trigger.controller_scope
                    == vizier_content_magic::TriggerControllerScope::SourceController
        })
}

pub(super) fn collect_last_removed(
    query: RulesQuery<'_>,
    events: &[CommittedEvent],
    output: &mut Vec<ObservedTrigger>,
) {
    for event in events {
        let MagicEventKind::ObjectCounterChanged {
            object,
            kind,
            before,
            after,
            ..
        } = &event.kind
        else {
            continue;
        };
        if *kind != super::TIME_COUNTER || before.get() <= 0 || after.get() != 0 {
            continue;
        }
        let Some(current) = query.object(*object) else {
            continue;
        };
        if current.location != query.location(ZoneKind::Exile, None) {
            continue;
        }
        super::gained_suspend::collect_last_removed(query, *object, event.sequence, output);
        let Some(definition) = query.card_definition(*object) else {
            continue;
        };
        if query
            .pack
            .default_face(definition)
            .is_none_or(|face| face.suspend.is_none())
        {
            continue;
        }
        let Some(mechanic) = query
            .pack
            .catalog()
            .registries
            .mechanics
            .id_for("casting.suspend")
        else {
            return;
        };
        let Some(owner) = query.owner(*object) else {
            continue;
        };
        let Some(ability) = query
            .pack
            .abilities(definition)
            .into_iter()
            .find(|ability| ability.mechanic == mechanic)
        else {
            continue;
        };
        output.push(ObservedTrigger {
            address: query.address(),
            ability: ability.clone(),
            source: ObjectReference::Live(*object),
            controller: owner,
            caused_by: event.sequence,
            captured: vec![TypedValue::Rule(LAST_REMOVED_RULE)],
        });
    }
}

pub(super) fn source_is_suspended(query: RulesQuery<'_>, object: ObjectId) -> bool {
    let Some(current) = query.object(object) else {
        return false;
    };
    if current.location != query.location(ZoneKind::Exile, None)
        || current
            .counters
            .get(&super::TIME_COUNTER)
            .is_none_or(|count| count.get() <= 0)
    {
        return false;
    }
    let printed = query
        .card_definition(object)
        .and_then(|definition| query.pack.default_face(definition))
        .is_some_and(|face| face.suspend.is_some());
    printed || super::gained_suspend::gained(query, object)
}

fn ability(engine: &MagicEngine, object: ObjectId) -> Option<&AbilityDefinition> {
    let definition = engine.card_definition(object)?;
    let mechanic = engine
        .pack
        .catalog()
        .registries
        .mechanics
        .id_for("casting.suspend")?;
    engine
        .pack
        .abilities(definition)
        .into_iter()
        .find(|ability| ability.mechanic == mechanic)
}

fn definition(engine: &MagicEngine, object: ObjectId) -> Option<SuspendDefinition> {
    let card = engine.card_definition(object)?;
    engine.pack.default_face(card)?.suspend
}

pub(super) fn is_suspend_action(engine: &MagicEngine, activation: AbilityActivation) -> bool {
    ability(engine, activation.source)
        .is_some_and(|ability| ability.ordinal == activation.ability_ordinal)
}

fn can_suspend(engine: &MagicEngine, object: ObjectId, player: PlayerId) -> bool {
    let Some(current) = engine.state.active_object(object) else {
        return false;
    };
    if current.location != engine.location(ZoneKind::Hand, Some(player))
        || engine.owner(object) != Some(player)
    {
        return false;
    }
    let Some(card) = engine.card_definition(object) else {
        return false;
    };
    definition(engine, object).is_some()
        && ability(engine, object).is_some()
        && engine.card_casting_restrictions_allow(player, card, None)
        && engine.original_expansion_action_allowed(card).ok() == Some(true)
        && (engine.pack.can_cast_at_instant_speed(card)
            || engine.flash_permitted(player, object, None)
            || engine.sorcery_timing(player))
}

fn payable(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
    x: Option<CheckedI64>,
) -> Option<(Vec<crate::state::ManaRequirement>, super::mana::ManaPayment)> {
    let suspend = definition(engine, object)?;
    let variables = x
        .map(|x| (VariableId(0), x))
        .into_iter()
        .collect::<BTreeMap<_, _>>();
    let options = engine
        .pack
        .locked_cost_options(suspend.cost, &variables, false)?;
    let pool = &engine.player(player)?.mana;
    let subject = super::in_flight::InFlightSubject::Cast(object);
    let permissions = engine.mana_spend_permissions_for_subject(player, subject);
    options.into_iter().find_map(|requirements| {
        spend_mana(
            pool,
            &requirements,
            &ManaSpendKind::Other,
            &permissions,
            engine.unlimited_mana_for(player),
        )
        .map(|payment| (requirements, payment))
    })
}

/// The least X of "Suspend X": the card states that X can't be 0.
const MINIMUM_X: i64 = 1;

/// The values of X that the player can pay from the mana pool now. A larger X
/// costs more mana, so the values are one interval, and the pool bounds it.
pub(super) fn variable_range(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
) -> Option<PendingVariable> {
    if !definition(engine, object)?.announces_x() {
        return None;
    }
    let pays = |x| payable(engine, object, player, Some(CheckedI64::new(x))).is_some();
    if !pays(MINIMUM_X) {
        return None;
    }
    let unlimited = engine.unlimited_mana_for(player);
    let assumed = if unlimited.every_kind || !unlimited.kinds.is_empty() {
        engine.assumed_mana_horizon()
    } else {
        0
    };
    let bound = engine
        .player(player)?
        .mana
        .iter()
        .fold(assumed, |total, unit| {
            total.saturating_add(unit.amount.get())
        });
    let maximum = (MINIMUM_X + 1..=bound)
        .take_while(|x| pays(*x))
        .last()
        .unwrap_or(MINIMUM_X);
    Some(PendingVariable {
        allowed_values: Vec::new(),
        id: VariableId(0),
        minimum: CheckedI64::new(MINIMUM_X),
        maximum: CheckedI64::new(maximum),
    })
}

/// Take the suspend action. "Suspend X" first announces X, as casting does
/// (rules 107.3a and 601.2b).
pub(super) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    activation: AbilityActivation,
) -> MagicOutcome {
    if !definition(engine, activation.source).is_some_and(SuspendDefinition::announces_x) {
        return execute(engine, meta, activation.source, None);
    }
    if engine.priority_holder() != Some(meta.player) {
        return rejected(CommandRejection::NoPriority);
    }
    if !can_suspend(engine, activation.source, meta.player) {
        return rejected(CommandRejection::CastTimingRestriction);
    }
    let Some(range) = variable_range(engine, activation.source, meta.player) else {
        return rejected(CommandRejection::CannotPay);
    };
    let cursor = match InFlightAction::for_activation_variables(
        &engine.state,
        meta,
        activation,
        vec![range],
    ) {
        Ok(cursor) => cursor,
        Err(error) => return faulted(error),
    };
    engine.in_flight = Some(cursor);
    let pending = engine
        .pending_variable_decision()
        .expect("validated variable decision");
    MagicOutcome::SuspendedVariables(pending)
}

/// Whether the cursor is the announcement of X for this suspend action.
pub(super) fn valid_cursor(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    activation: AbilityActivation,
) -> bool {
    matches!(cursor.stage, InFlightStage::Variables { .. })
        && cursor.decision_player == cursor.meta.player
        && is_suspend_action(engine, activation)
        && definition(engine, activation.source).is_some_and(SuspendDefinition::announces_x)
        && can_suspend(engine, activation.source, cursor.meta.player)
}

pub(super) fn execute(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    x: Option<CheckedI64>,
) -> MagicOutcome {
    if engine.priority_holder() != Some(meta.player) {
        return rejected(CommandRejection::NoPriority);
    }
    if !can_suspend(engine, object, meta.player) {
        return rejected(CommandRejection::CastTimingRestriction);
    }
    let Some(suspend) = definition(engine, object) else {
        return rejected(CommandRejection::UnknownAbility);
    };
    if suspend.announces_x() != x.is_some() {
        return rejected(CommandRejection::IllegalVariableDecision);
    }
    let Some((_, payment)) = payable(engine, object, meta.player, x) else {
        return rejected(CommandRejection::CannotPay);
    };
    let before_mana = engine
        .player(meta.player)
        .expect("priority player")
        .mana
        .clone();
    let time_counters = x.unwrap_or_else(|| CheckedI64::new(i64::from(suspend.time_counters)));
    let request = ZoneChangeRequest::move_to(
        object,
        engine.state.active_game_id(),
        engine.location(ZoneKind::Exile, None),
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    )
    .with_counters(BTreeMap::from([(super::TIME_COUNTER, time_counters)]));
    let mut plan = BoundaryPlan {
        before: vec![MagicEventKind::ManaChanged {
            game: engine.state.active_game_id(),
            player: meta.player,
            before: before_mana,
            after: payment.remaining,
        }],
        ..Default::default()
    };
    plan.zone_change_batches.push(vec![request]);
    engine.commit_with_state_based_plan(
        meta,
        RulesSource::Rule(SUSPEND_RULE),
        plan,
        engine.priority_starter(),
    )
}

pub(super) fn hand_action_ordinal(
    engine: &MagicEngine,
    viewer: PlayerId,
    object: ObjectId,
) -> Option<u32> {
    let ability = ability(engine, object)?;
    let least = definition(engine, object)?
        .announces_x()
        .then(|| CheckedI64::new(MINIMUM_X));
    if !can_suspend(engine, object, viewer) || payable(engine, object, viewer, least).is_none() {
        return None;
    }
    Some(ability.ordinal)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::{LAST_REMOVED_RULE, ability, collect_last_removed, definition, is_suspend_action};
    use crate::CardPack;
    use crate::game::{AbilityActivation, MagicEngine, PlayerId};
    use crate::state::{
        CauseRef, CommittedEvent, EventProvenance, MagicEventKind, RuleTag, RulesSource,
        TypedValue, VisibilityScope, ZoneKind,
    };
    use vizier_core::{CheckedI64, MatchId};

    pub(crate) fn suspension_does_not_require_casting_targets() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000007265","name":"Generic Suspended Removal","layout":"normal","mana_cost":"{3}{G}","type_line":"Instant","oracle_text":"Counter target spell.\nSuspend 1—{G}","keywords":["Suspend"]}"#;
        let pack = CardPack::from_json_lines(source).expect("suspend spell");
        let card = pack.id_for_name("Generic Suspended Removal").unwrap();
        let engine = MagicEngine::new_with_opening_hands(
            MatchId([24; 16]),
            [25; 32],
            pack,
            [(PlayerId(1), vec![card]), (PlayerId(2), vec![card])],
            1,
        )
        .unwrap();
        let object = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
        assert!(!super::super::delayed_free_cast::cast_has_completion(
            &engine,
            object,
            PlayerId(1)
        ));
        assert!(super::can_suspend(&engine, object, PlayerId(1)));
        assert!(!super::can_suspend(&engine, object, PlayerId(2)));
    }

    pub(crate) fn only_the_printed_suspend_ability_is_the_hand_action() {
        let sources = [
            r#"{"oracle_id":"00000000-0000-4000-8000-000000007262","name":"Generic Time Beast","layout":"normal","mana_cost":"{4}{G}{G}","type_line":"Creature — Beast","oracle_text":"Suspend 5—{G}","power":"5","toughness":"5","keywords":["Suspend"]}"#,
            r#"{"oracle_id":"00000000-0000-4000-8000-000000007263","name":"Generic Ordinary Beast","layout":"normal","mana_cost":"{4}{G}{G}","type_line":"Creature — Beast","oracle_text":"","power":"5","toughness":"5","keywords":[]}"#,
        ];
        let pack = CardPack::from_json_lines(&sources.join("\n")).expect("generic cards");
        let suspend = pack
            .id_for_oracle("00000000-0000-4000-8000-000000007262")
            .expect("suspend");
        let ordinary = pack
            .id_for_oracle("00000000-0000-4000-8000-000000007263")
            .expect("ordinary");
        let mut engine = MagicEngine::new_with_opening_hands(
            MatchId(*b"suspend-rule-001"),
            [23; 32],
            pack,
            [
                (PlayerId(1), vec![suspend, ordinary]),
                (PlayerId(2), vec![ordinary, ordinary]),
            ],
            2,
        )
        .expect("engine");
        let hand = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))));
        let suspend_object = hand
            .iter()
            .copied()
            .find(|object| engine.card_definition(*object) == Some(suspend))
            .expect("suspend in hand");
        let ordinary_object = hand
            .iter()
            .copied()
            .find(|object| engine.card_definition(*object) == Some(ordinary))
            .expect("ordinary in hand");
        assert_eq!(
            definition(&engine, suspend_object)
                .expect("suspend")
                .time_counters,
            5
        );
        assert!(definition(&engine, ordinary_object).is_none());
        let ordinal = ability(&engine, suspend_object)
            .expect("printed ability")
            .ordinal;
        assert!(is_suspend_action(
            &engine,
            AbilityActivation {
                source: suspend_object,
                ability_ordinal: ordinal
            }
        ));
        assert!(!is_suspend_action(
            &engine,
            AbilityActivation {
                source: ordinary_object,
                ability_ordinal: ordinal
            }
        ));
        assert!(!is_suspend_action(
            &engine,
            AbilityActivation {
                source: suspend_object,
                ability_ordinal: ordinal + 1
            }
        ));
        let exile = engine.location(ZoneKind::Exile, None);
        engine
            .state
            .objects_mut()
            .get_mut(suspend_object)
            .expect("suspend object")
            .location = exile;
        let event = |before: i64, after: i64| CommittedEvent {
            sequence: engine.state.next_event,
            provenance: EventProvenance {
                source: RulesSource::Rule(RuleTag(70262)),
                cause: CauseRef::Rule(RuleTag(70262)),
                parent: None,
                transaction: engine.state.next_transaction,
            },
            visibility: VisibilityScope::Private,
            kind: MagicEventKind::ObjectCounterChanged {
                object: suspend_object,
                kind: super::super::TIME_COUNTER,
                before: CheckedI64::new(before),
                after: CheckedI64::new(after),
                by: None,
            },
        };
        let mut observed = Vec::new();
        collect_last_removed(engine.rules_query(), &[event(2, 0)], &mut observed);
        assert_eq!(observed.len(), 1);
        assert_eq!(
            observed[0].captured,
            vec![TypedValue::Rule(LAST_REMOVED_RULE)]
        );
        collect_last_removed(engine.rules_query(), &[event(0, 0)], &mut observed);
        assert_eq!(observed.len(), 1);
    }
}
