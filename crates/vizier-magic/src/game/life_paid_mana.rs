use vizier_core::{CheckedI64, ObjectId, PlayerId};

use super::command::{BoundaryPlan, rejected};
use super::{CommandRejection, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    EffectId, EffectKind, EffectState, GameInstanceId, GameInt, MagicEventKind, ManaExpiry,
    ManaKind, ManaUnit, ObjectReference, RuleQueryEffect, RuleQueryKind, RuleTag, RulesSource,
    StackChoices, TypedValue, VariableId,
};

pub(super) const LIFE_PAID_MANA_ACTION_RULE: RuleTag = RuleTag(116_003);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct LifePaidManaPermission {
    pub source: RulesSource,
    pub controller: PlayerId,
    pub life_cost: u32,
    pub mana_kind: ManaKind,
    pub mana_amount: u32,
}

#[derive(Clone)]
pub(super) struct LifePaidManaPermissionRequest {
    pub player: PlayerId,
    pub life_cost: u32,
    pub mana_kind: ManaKind,
    pub mana_amount: u32,
    pub duration: vizier_rules::DurationKind,
}

pub(super) fn permission<'a>(
    engine: impl Into<super::query::RulesQuery<'a>>,
    effect_id: EffectId,
) -> Option<LifePaidManaPermission> {
    let engine = engine.into();
    let effect = engine.effect(effect_id)?;
    let EffectKind::Query(query) = &effect.kind else {
        return None;
    };
    let [
        TypedValue::Integer(life_cost),
        TypedValue::Integer(mana_kind),
        TypedValue::Integer(mana_amount),
    ] = effect.captured.as_slice()
    else {
        return None;
    };
    let life_cost = positive_u32(life_cost.get())?;
    let mana_kind = super::mana::mana_kind_from_tag(mana_kind.get())?;
    let mana_amount = positive_u32(mana_amount.get())?;
    if query.kind != RuleQueryKind::Permission
        || query.query != LIFE_PAID_MANA_ACTION_RULE
        || !engine.duration_active(&effect.duration)
    {
        return None;
    }
    Some(LifePaidManaPermission {
        source: effect.source.clone(),
        controller: effect.controller?,
        life_cost,
        mana_kind,
        mana_amount,
    })
}

pub(super) fn permission_event<'a>(
    engine: impl Into<super::query::RulesQuery<'a>>,
    id: EffectId,
    source: vizier_core::ObjectId,
    spell: &crate::state::SpellState,
    request: LifePaidManaPermissionRequest,
) -> MagicEventKind {
    let engine = engine.into();
    let source = ObjectReference::Live(source);
    MagicEventKind::EffectCreated(Box::new(EffectState {
        id,
        game: engine.address().game,
        flow: Some(engine.active_flow_id()),
        source: RulesSource::Object(source.clone()),
        controller: Some(request.player),
        created_at: engine.next_timestamp(),
        duration: super::effect_creation::effect_duration(
            engine,
            request.duration,
            &source,
            request.player,
        ),
        program: spell.program,
        kind: EffectKind::Query(RuleQueryEffect {
            kind: RuleQueryKind::Permission,
            query: LIFE_PAID_MANA_ACTION_RULE,
            predicate: None,
            priority: 0,
        }),
        captured: vec![
            TypedValue::Integer(CheckedI64::new(i64::from(request.life_cost))),
            TypedValue::Integer(CheckedI64::new(super::mana::mana_kind_tag(
                request.mana_kind,
            ))),
            TypedValue::Integer(CheckedI64::new(i64::from(request.mana_amount))),
        ],
    }))
}

pub(super) fn can_pay_life<'a>(
    engine: impl Into<super::query::RulesQuery<'a>>,
    player: PlayerId,
    cost: u64,
) -> bool {
    let engine = engine.into();
    (cost == 0
        || !super::rule_query_effect::player_has_rule(
            engine,
            player,
            super::rule_query_effect::PLAYER_LIFE_TOTAL_LOCKED,
        ))
        && engine
            .player(player)
            .is_some_and(|state| life_covers_cost(state.life.get(), cost))
}

/// CR 119.4b allows a zero life payment even at a negative life total.
pub(in crate::game) fn life_covers_cost(life: i64, cost: u64) -> bool {
    u64::try_from(life.max(0)).is_ok_and(|life| life >= cost)
}

pub(super) fn payment_event(
    game: GameInstanceId,
    player: PlayerId,
    before: GameInt,
    cost: u64,
) -> MagicEventKind {
    let cost = i64::try_from(cost).expect("payable life cost fits the life domain");
    let after = before
        .checked_sub(GameInt::from(cost))
        .expect("payable cumulative life cost");
    MagicEventKind::LifeChanged {
        game,
        player,
        before,
        after,
    }
}

pub(super) enum CumulativeLifePaymentError {
    Definition,
    CannotPay,
}

pub(super) fn cumulative_life_cost(
    engine: &MagicEngine,
    object: ObjectId,
    choices: &StackChoices,
) -> Result<Option<u64>, CumulativeLifePaymentError> {
    let life = engine
        .rules_query()
        .resolution_ability(object)
        .and_then(|ability| engine.pack.catalog().ability(ability.definition))
        .and_then(|ability| ability.resolution_payment.as_ref())
        .and_then(|payment| match payment.cost {
            vizier_content_magic::ResolutionPaymentCost::PerSourceCounterAndLife {
                life, ..
            } => Some(life),
            _ => None,
        });
    life.map(|life| {
        choices
            .variables
            .get(&VariableId(0))
            .and_then(|count| u64::try_from(count.get()).ok())
            .and_then(|count| count.checked_mul(u64::from(life)))
            .ok_or(CumulativeLifePaymentError::Definition)
    })
    .transpose()
}

pub(super) fn append_cumulative_payment(
    engine: &MagicEngine,
    object: ObjectId,
    choices: &StackChoices,
    player: PlayerId,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), CumulativeLifePaymentError> {
    let Some(cost) = cumulative_life_cost(engine, object, choices)? else {
        return Ok(());
    };
    if !can_pay_life(engine.rules_query(), player, cost) {
        return Err(CumulativeLifePaymentError::CannotPay);
    }
    let before = engine
        .player(player)
        .ok_or(CumulativeLifePaymentError::Definition)?
        .life;
    mutations.push(payment_event(
        engine.state.active_game_id(),
        player,
        before,
        cost,
    ));
    Ok(())
}

pub(super) fn payment_sources<'a>(
    engine: impl Into<super::query::RulesQuery<'a>>,
    player: PlayerId,
    selected: &[EffectId],
) -> Vec<EffectId> {
    let engine = engine.into();
    let Some(selected_cost) = selected.iter().try_fold(0_u64, |total, effect| {
        let permission = permission(engine, *effect)?;
        if permission.controller != player {
            return None;
        }
        total.checked_add(u64::from(permission.life_cost))
    }) else {
        return Vec::new();
    };
    engine
        .effects()
        .filter_map(|(effect, _)| {
            let permission = permission(engine, effect)?;
            (permission.controller == player
                && selected_cost
                    .checked_add(u64::from(permission.life_cost))
                    .is_some_and(|cost| can_pay_life(engine, player, cost)))
            .then_some(effect)
        })
        .collect()
}

pub(super) fn selected_payment_cost(
    engine: &MagicEngine,
    player: PlayerId,
    selected: &[EffectId],
) -> Option<u64> {
    selected.iter().try_fold(0_u64, |total, effect| {
        let permission = permission(engine, *effect)?;
        (permission.controller == player)
            .then_some(())
            .and_then(|()| total.checked_add(u64::from(permission.life_cost)))
    })
}

pub(super) fn extend_payment_sources(
    engine: &MagicEngine,
    player: PlayerId,
    sources: &[EffectId],
    mana: &mut Vec<ManaUnit>,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), CommandRejection> {
    let Some(player_state) = engine.player(player) else {
        return Err(CommandRejection::UnknownPlayer);
    };
    let mut before = player_state.life;
    for (ordinal, effect) in sources.iter().copied().enumerate() {
        let Some(permission) =
            permission(engine, effect).filter(|permission| permission.controller == player)
        else {
            return Err(CommandRejection::UnknownPaymentSource);
        };
        let after = before
            .checked_sub(CheckedI64::new(i64::from(permission.life_cost)))
            .map_err(|_| CommandRejection::CannotPay)?;
        if after.get() < 0 {
            return Err(CommandRejection::CannotPay);
        }
        mutations.push(MagicEventKind::LifeChanged {
            game: engine.state.active_game_id(),
            player,
            before,
            after,
        });
        mana.push(mana_unit(engine, effect, ordinal).ok_or(CommandRejection::CannotPay)?);
        before = after;
    }
    Ok(())
}

pub(super) fn mana_unit(
    engine: &MagicEngine,
    effect_id: EffectId,
    ordinal: usize,
) -> Option<ManaUnit> {
    let permission = permission(engine, effect_id)?;
    let source = match permission.source {
        RulesSource::Object(source) => source,
        RulesSource::Ability(_) | RulesSource::Rule(_) | RulesSource::Format(_) => return None,
    };
    let produced_by = engine
        .state
        .next_event
        .0
        .checked_add(u64::try_from(ordinal).ok()?)
        .map(vizier_core::EventSeq)?;
    Some(ManaUnit {
        kind: permission.mana_kind,
        amount: CheckedI64::new(i64::from(permission.mana_amount)),
        source,
        produced_by,
        restrictions: Vec::new(),
        riders: Vec::new(),
        snow: false,
        cast_only: None,
        expires: ManaExpiry::Step,
    })
}

pub(super) fn activate(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    effect: EffectId,
) -> MagicOutcome {
    if engine.priority_holder() != Some(meta.player) {
        return rejected(CommandRejection::NoPriority);
    }
    let Some(permission) = permission(engine.rules_query(), effect) else {
        return rejected(CommandRejection::UnknownAbility);
    };
    if permission.controller != meta.player
        || !can_pay_life(
            engine.rules_query(),
            meta.player,
            u64::from(permission.life_cost),
        )
    {
        return rejected(CommandRejection::CannotPay);
    }
    let player = engine.player(meta.player).expect("validated player");
    let before_life = player.life;
    let after_life = before_life
        .checked_sub(CheckedI64::new(i64::from(permission.life_cost)))
        .expect("permission life cost is payable");
    let before_mana = player.mana.clone();
    let Some(unit) = mana_unit(engine, effect, 0) else {
        return rejected(CommandRejection::UnknownAbility);
    };
    let mut after_mana = before_mana.clone();
    after_mana.push(unit);
    engine.commit_plan(
        meta,
        permission.source,
        BoundaryPlan {
            lifelink: None,
            reveal_grants: Vec::new(),
            payment_prefix: Vec::new(),
            before: Vec::new(),
            before_zone_change_batches: Vec::new(),
            middle: Vec::new(),
            middle_zone_change_batches: Vec::new(),
            post_middle: Vec::new(),
            conditional_zone_moves: Vec::new(),
            library_edits: Vec::new(),
            ordered_draws: Vec::new(),
            draws: Vec::new(),
            random_discards: Vec::new(),
            zone_change_batches: Vec::new(),
            post_zone_change_library_edits: Vec::new(),
            after: vec![
                MagicEventKind::LifeChanged {
                    game: engine.state.active_game_id(),
                    player: meta.player,
                    before: before_life,
                    after: after_life,
                },
                MagicEventKind::ManaChanged {
                    game: engine.state.active_game_id(),
                    player: meta.player,
                    before: before_mana,
                    after: after_mana,
                },
                engine.reset_priority_mutation(meta.player),
            ],
            mana_activations: Vec::new(),
        },
    )
}

pub(super) fn ability_label() -> &'static str {
    "Life-paid mana"
}

pub(super) fn cost_label(permission: &LifePaidManaPermission) -> String {
    format!("Pay {} life", permission.life_cost)
}

pub(super) fn output_label(permission: &LifePaidManaPermission) -> String {
    let symbol = mana_symbol(permission.mana_kind);
    if permission.mana_amount == 1 {
        symbol.to_owned()
    } else {
        format!("{symbol} × {}", permission.mana_amount)
    }
}

pub(super) fn action_label(permission: &LifePaidManaPermission) -> String {
    format!(
        "{}: Add {}",
        cost_label(permission),
        output_label(permission)
    )
}

fn positive_u32(value: i64) -> Option<u32> {
    match u32::try_from(value) {
        Ok(value) if value > 0 => Some(value),
        Ok(_) | Err(_) => None,
    }
}

const fn mana_symbol(value: ManaKind) -> &'static str {
    match value {
        ManaKind::White => "{W}",
        ManaKind::Blue => "{U}",
        ManaKind::Black => "{B}",
        ManaKind::Red => "{R}",
        ManaKind::Green => "{G}",
        ManaKind::Colorless => "{C}",
    }
}
