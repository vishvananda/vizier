//! `ObjectId`-native search enumeration and direct command decoding for
//! internal search tree nodes, bypassing `ViewerProjection` and `MagicView`
//! construction on settled static-free boards.

use std::collections::BTreeSet;
use std::hash::Hasher;

use smallvec::SmallVec;
use vizier_content_magic::NumberExpr;
use vizier_core::{Hash256, ObjectId, PlayerId};

use super::simulation_actions::{
    SimulationAction, SimulationActionKind, SimulationDamage, SimulationTarget,
};
use super::simulation_combat_actions::{
    Attacker, BlockOption, block_assignments, class_subsets, distributions,
};
use super::simulation_decisions::{
    SimpleManaCandidate, SimpleManaScratch, SimulationDecision, SimulationDecisionEdge,
    SimulationDecisions, pays_something_req, walk_simple_mana_deferred_into,
};
use super::{HypotheticalPosition, SimulationError};
use crate::state::{
    CardSubstrate, CombatStage, ComponentArrangement, ExecutionState, Layer7Anthem,
    Layer7AnthemSlice, Layer7PtEffect, MatchStatus, ObjectReference, ObjectRole, PriorityState,
    StackChoices, StepKind, TargetGroup, TargetOccurrenceId, TargetRef, TargetSpecId, ZoneKind,
};
use crate::{AnalysisHandle, BlockAssignment, MagicCommand, MagicEngine};

/// High bit tagging an [`AnalysisHandle`] that directly encodes an [`ObjectId`]
/// `(slot, generation)` for internal search tree nodes without a `ViewerProjection`.
const DIRECT_HANDLE_BIT: u64 = 1_u64 << 63;

#[inline]
pub(super) fn encode_direct_handle(object: ObjectId) -> Option<AnalysisHandle> {
    if object.slot >= (1_u32 << 31) || object.generation >= (1_u32 << 31) {
        return None;
    }
    Some(AnalysisHandle(
        DIRECT_HANDLE_BIT | (u64::from(object.slot) << 31) | u64::from(object.generation),
    ))
}

#[inline]
pub(super) fn decode_direct_handle(handle: AnalysisHandle) -> Option<ObjectId> {
    if handle.0 & DIRECT_HANDLE_BIT == 0 {
        return None;
    }
    let slot = ((handle.0 >> 31) & 0x7fff_ffff) as u32;
    let generation = (handle.0 & 0x7fff_ffff) as u32;
    ObjectId::try_from_parts(slot, generation).ok()
}

enum DirectHandleMapper {
    Direct,
    Context(std::sync::Arc<super::simulation_actions::Context>),
}

impl DirectHandleMapper {
    #[inline]
    fn encode(&self, object: ObjectId) -> Option<AnalysisHandle> {
        match self {
            Self::Direct => encode_direct_handle(object),
            Self::Context(ctx) => ctx.handle_for_object(object),
        }
    }
}

/// Translates a direct-handle [`SimulationAction`] (or any `Pass`) straight
/// into a [`MagicCommand`] without constructing `Context` or `MagicView`, both
/// at settled windows and for suspended in-flight target/payment prompts.
pub(super) fn try_direct_command(
    engine: &MagicEngine,
    action: &SimulationAction,
) -> Option<MagicCommand> {
    if let Some(in_flight) = engine.in_flight.as_ref() {
        use crate::game::in_flight::InFlightStage;
        if engine.decision_authority(in_flight.decision_player) != Some(action.player) {
            return None;
        }
        return match &action.kind {
            SimulationActionKind::ChooseTarget(target) => {
                let InFlightStage::Targets { groups, .. } = &in_flight.stage else {
                    return None;
                };
                let [group] = groups.as_slice() else {
                    return None;
                };
                let resolved = match target {
                    SimulationTarget::Player(player) => crate::Target::Player(*player),
                    SimulationTarget::Card(handle) => {
                        crate::Target::Object(decode_direct_handle(*handle)?)
                    }
                };
                Some(MagicCommand::ChooseTargets {
                    decision_id: in_flight.decision,
                    decision_revision: in_flight.decision_revision,
                    groups: vec![crate::TargetSelection {
                        group_id: group.id,
                        targets: vec![resolved],
                        divisions: Vec::new(),
                    }],
                })
            }
            SimulationActionKind::Pay(selection)
                if selection.assist_player.is_none()
                    && selection.assist_amount.is_none()
                    && selection.special_sources.is_empty()
                    && selection.triggered_mana.is_empty()
                    && selection.sacrifices.is_empty()
                    && selection.counters.is_empty() =>
            {
                let InFlightStage::Payment(_) = &in_flight.stage else {
                    return None;
                };
                let mut sources = Vec::with_capacity(selection.sources.len());
                for source in &selection.sources {
                    let object = decode_direct_handle(source.source)?;
                    let sacrifice = match source.sacrifice {
                        Some(handle) => Some(decode_direct_handle(handle)?),
                        None => None,
                    };
                    sources.push(crate::ManaAbilityActivation {
                        source: object,
                        ability_ordinal: source.ordinal,
                        mana_kind: source.mana,
                        sacrifice,
                        counters_removed: source.counters_removed,
                    });
                }
                Some(MagicCommand::ChoosePayment {
                    decision_id: in_flight.decision,
                    decision_revision: in_flight.decision_revision,
                    choice: crate::ManaPaymentChoice::Pay(crate::PaymentSelection {
                        triggered_mana: std::collections::BTreeMap::new(),
                        phyrexian_life: selection.phyrexian_life,
                        sources,
                        special_sources: Vec::new(),
                        floating: selection.floating.clone(),
                        floating_assignments: selection.floating_assignments.clone(),
                        sacrifices: Vec::new(),
                        counters: Vec::new(),
                    }),
                })
            }
            _ => None,
        };
    }
    match &action.kind {
        SimulationActionKind::Pass => Some(MagicCommand::PassPriority),
        SimulationActionKind::PlayLand(handle) => Some(MagicCommand::PlayLand {
            object: decode_direct_handle(*handle)?,
        }),
        SimulationActionKind::Cast(handle) => Some(MagicCommand::CastSpell {
            object: decode_direct_handle(*handle)?,
        }),
        SimulationActionKind::ActivateAbility { source, ordinal } => {
            Some(MagicCommand::ActivateAbility {
                activation: crate::AbilityActivation {
                    source: decode_direct_handle(*source)?,
                    ability_ordinal: *ordinal,
                },
            })
        }
        SimulationActionKind::Attack {
            attacker_defenders,
            attackers,
            defender,
        } if attacker_defenders.is_empty() => {
            let mut objs = Vec::with_capacity(attackers.len());
            for &h in attackers {
                objs.push(decode_direct_handle(h)?);
            }
            Some(MagicCommand::DeclareAttackers {
                attacker_defenders: Vec::new(),
                attackers: objs,
                defender: *defender,
                bands: Vec::new(),
            })
        }
        SimulationActionKind::Block(pairs) => {
            let mut blocks = Vec::with_capacity(pairs.len());
            for &(blocker, attacker) in pairs {
                blocks.push(BlockAssignment {
                    blocker: decode_direct_handle(blocker)?,
                    attacker: decode_direct_handle(attacker)?,
                });
            }
            Some(MagicCommand::DeclareBlockers { blocks })
        }
        SimulationActionKind::Damage(choices) => {
            let mut assignments = Vec::with_capacity(choices.len());
            for choice in choices {
                assignments.push(crate::CombatDamageChoice {
                    source: decode_direct_handle(choice.source)?,
                    recipient: match choice.target {
                        SimulationTarget::Card(h) => {
                            crate::CombatDamageTarget::Object(decode_direct_handle(h)?)
                        }
                        SimulationTarget::Player(p) => crate::CombatDamageTarget::Player(p),
                    },
                    amount: choice.amount,
                });
            }
            Some(MagicCommand::AssignCombatDamage { assignments })
        }
        _ => None,
    }
}

/// Fast O(1) proof that a vanilla-combat `DeclareAttackers` or
/// `DeclareBlockers` window has at least two legal declarations (empty + at
/// least one creature), avoiding `Context::new` inside `advance_forced`.
pub(super) fn vanilla_combat_choice_not_forced(engine: &MagicEngine) -> bool {
    if engine.in_flight.is_some()
        || !matches!(engine.active_flow().priority, PriorityState::Unavailable)
        || !engine.rules_query().has_vanilla_combat_battlefield()
    {
        return false;
    }
    let Some(combat) = engine.active_flow().combat.as_ref() else {
        return false;
    };
    let battlefield = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
    match (engine.active_flow().turn.step, combat.stage) {
        (Some(StepKind::DeclareAttackers), CombatStage::Beginning) => {
            let Some(active) = engine.active_player() else {
                return false;
            };
            battlefield
                .iter()
                .any(|&obj| engine.can_attack(obj, active))
        }
        (Some(StepKind::DeclareBlockers), CombatStage::AttackersDeclared) => {
            if combat.attackers.is_empty() || combat.defending_players.len() != 1 {
                return false;
            }
            let defender = combat.defending_players[0];
            if combat.declared_defenders.contains(&defender) {
                return false;
            }
            battlefield
                .iter()
                .any(|&obj| engine.can_block(obj, defender))
        }
        _ => false,
    }
}

/// Attempts `ObjectId`-native quiet decision enumeration (excluding
/// announcements) for search nodes past the horizon.
pub(super) fn try_enumerate_quiet_decisions_direct(
    position: &HypotheticalPosition,
    limit: usize,
) -> Option<SimulationDecisions> {
    let engine = &position.engine;
    if limit == 0
        || engine.execution_mode != crate::ExecutionMode::Search
        || engine.in_flight.is_some()
        || engine.boundary_work.is_some()
        || position.semantic_pending.is_some()
        || engine.cost_query_regions.is_some()
        || engine.state.instances.len() != 1
        || !matches!(engine.state.status, MatchStatus::InProgress)
        || !matches!(engine.active_game().execution, ExecutionState::Ready)
        || crate::game::opening_start::chooser(engine).is_some()
        || crate::game::turn::opening_hands_pending(&engine.state)
    {
        return None;
    }
    let query = engine.rules_query();
    if !query.has_static_free_battlefield() {
        return None;
    }
    let actor = position.actor();
    let mut seats = engine.seats_of(actor);
    if seats.next() != Some(actor) || seats.next().is_some() {
        return None;
    }
    if engine.priority_holder() == Some(actor) {
        if has_extra_playable_or_face_down(engine, actor, true) {
            return None;
        }
        return Some(SimulationDecisions {
            edges: vec![SimulationDecisionEdge {
                decision: SimulationDecision {
                    steps: vec![SimulationAction {
                        player: actor,
                        kind: SimulationActionKind::Pass,
                    }],
                },
                position: None,
                work_used: 0,
            }],
            complete: true,
            exhaustive: true,
        });
    }
    try_enumerate_decisions_direct(position, limit, true)
}

/// Attempts analytical search decision enumeration on settled static-free
/// boards, encoding handles directly on internal tree nodes
/// (`position.direct_handles == true`) or through a single cached root
/// `Context` at the root (`position.direct_handles == false`).
pub(super) fn try_enumerate_decisions_direct(
    position: &HypotheticalPosition,
    limit: usize,
    skip_mana: bool,
) -> Option<SimulationDecisions> {
    let _span = crate::state::profile::span("direct_enumerate");
    let engine = &position.engine;
    if limit == 0
        || engine.execution_mode != crate::ExecutionMode::Search
        || engine.in_flight.is_some()
        || engine.boundary_work.is_some()
        || position.semantic_pending.is_some()
        || engine.cost_query_regions.is_some()
        || engine.state.instances.len() != 1
        || !matches!(engine.state.status, MatchStatus::InProgress)
        || !matches!(engine.active_game().execution, ExecutionState::Ready)
        || crate::game::opening_start::chooser(engine).is_some()
        || crate::game::turn::opening_hands_pending(&engine.state)
    {
        return None;
    }
    let query = engine.rules_query();
    if !query.has_static_free_battlefield() {
        return None;
    }
    let actor = position.actor();
    let mut seats = engine.seats_of(actor);
    if seats.next() != Some(actor) || seats.next().is_some() {
        return None;
    }
    if engine.priority_holder() == Some(actor) {
        if !skip_mana {
            return None;
        }
        let handles = if position.direct_handles {
            DirectHandleMapper::Direct
        } else {
            DirectHandleMapper::Context(
                super::simulation_actions::Context::new(position, actor).ok()?,
            )
        };
        return try_enumerate_direct_priority(position, actor, limit, &handles);
    }
    if !matches!(engine.active_flow().priority, PriorityState::Unavailable)
        || !query.has_vanilla_combat_battlefield()
    {
        return None;
    }
    let combat = engine.active_flow().combat.as_ref()?;
    let handles = if position.direct_handles {
        DirectHandleMapper::Direct
    } else {
        DirectHandleMapper::Context(super::simulation_actions::Context::new(position, actor).ok()?)
    };
    match (engine.active_flow().turn.step, combat.stage) {
        (Some(StepKind::DeclareAttackers), CombatStage::Beginning)
            if engine.active_player() == Some(actor) && combat.defending_players.len() == 1 =>
        {
            try_enumerate_direct_attackers(
                engine,
                actor,
                combat.defending_players[0],
                limit,
                &handles,
            )
        }
        (Some(StepKind::DeclareBlockers), CombatStage::AttackersDeclared)
            if combat.defending_players.as_slice() == [actor]
                && !combat.declared_defenders.contains(&actor) =>
        {
            try_enumerate_direct_blockers(engine, actor, combat, limit, &handles)
        }
        (Some(StepKind::FirstStrikeCombatDamage | StepKind::CombatDamage), CombatStage::Damage) => {
            try_enumerate_direct_damage(engine, actor, combat, limit, &handles)
        }
        _ => None,
    }
}

pub(super) fn direct_creature_pt(
    engine: &MagicEngine,
    object: ObjectId,
    anthems: &[Layer7Anthem],
    pt_effects: &[Layer7PtEffect],
) -> Option<(i64, i64)> {
    let state = engine.state.objects().get(object)?;
    let ObjectRole::Permanent(perm) = &state.role else {
        return None;
    };
    let card = state.representation.card_like()?;
    if card.copy.is_some() || card.face.face_down.is_some() {
        return None;
    }
    let face = engine.pack.catalog().face(card.face.face)?;
    if !engine
        .pack
        .face_spell_info(card.face.face)?
        .has_printed_characteristics
    {
        return None;
    }
    let (Some(NumberExpr::Constant(p)), Some(NumberExpr::Constant(t))) =
        (&face.power, &face.toughness)
    else {
        return None;
    };
    let mut power = *p;
    let mut toughness = *t;
    for anthem in anthems {
        if anthem.matches(object, perm.base_controller, &face.type_line, face.colors) {
            power = power.checked_add(anthem.dp)?;
            toughness = toughness.checked_add(anthem.dt)?;
        }
    }
    for eff in pt_effects {
        if eff.target == object {
            power = power.checked_add(eff.dp)?;
            toughness = toughness.checked_add(eff.dt)?;
        }
    }
    Some((power, toughness))
}

pub(super) fn collect_stack_named(engine: &MagicEngine) -> SmallVec<[ObjectId; 8]> {
    let mut named = SmallVec::new();
    for &stack_obj in engine.stack_objects() {
        let Some(state) = engine.state.objects().get(stack_obj) else {
            continue;
        };
        let choices = match &state.role {
            ObjectRole::Spell(spell) => &spell.choices,
            ObjectRole::StackAbility(ability) => {
                if let ObjectReference::Live(src) = ability.source
                    && !named.contains(&src)
                {
                    named.push(src);
                }
                &ability.choices
            }
            _ => continue,
        };
        for group in &choices.target_groups {
            for target in &group.targets {
                if let TargetRef::Object(obj) = target
                    && !named.contains(obj)
                {
                    named.push(*obj);
                }
            }
        }
    }
    named
}

#[inline]
fn feed_u64(
    h0: &mut crate::state::fast_hash::FastHasher,
    h1: &mut crate::state::fast_hash::FastHasher,
    v: u64,
) {
    h0.write_u64(v);
    h1.write_u64(v.rotate_left(17));
}

#[inline(always)]
fn hash_typed_value(
    h0: &mut crate::state::fast_hash::FastHasher,
    h1: &mut crate::state::fast_hash::FastHasher,
    value: &crate::state::TypedValue,
) {
    use crate::state::TypedValue;
    let (tag, payload) = match value {
        TypedValue::Bool(v) => (1, u64::from(*v)),
        TypedValue::Integer(v) => (2, v.get().cast_unsigned()),
        TypedValue::Player(p) => (3, u64::from(p.0)),
        TypedValue::Rule(tag) => (4, u64::from(tag.0)),
        TypedValue::Color(c) => (5, u64::from(*c as u8)),
        TypedValue::BasicLandType(l) => (6, u64::from(*l as u8)),
        TypedValue::AbilityDefinition(id) => (7, u64::from(id.index())),
        TypedValue::CardDefinition(id) => (8, u64::from(id.index())),
        TypedValue::CardName(id) => (9, u64::from(id.index())),
        TypedValue::CreatureType(id) => (10, u64::from(id.index())),
        TypedValue::CardType(id) => (11, u64::from(id.index())),
        TypedValue::KeywordAbility(id) => (12, u64::from(id.index())),
        TypedValue::Object(ObjectReference::Live(id)) => {
            (13, (u64::from(id.slot) << 32) | u64::from(id.generation))
        }
        TypedValue::Object(ObjectReference::LastKnown(id)) => (14, u64::from(id.index())),
        TypedValue::Component(id) => (15, u64::from(id.index())),
    };
    feed_u64(h0, h1, tag);
    feed_u64(h0, h1, payload);
}

#[inline]
pub(super) fn collect_turn_starts(
    map: &std::collections::BTreeMap<PlayerId, crate::state::Timestamp>,
) -> SmallVec<[(PlayerId, crate::state::Timestamp); 4]> {
    let mut out = SmallVec::with_capacity(map.len());
    for (&player, &ts) in map {
        out.push((player, ts));
    }
    out
}

#[inline]
pub(super) fn lookup_turn_start(
    turn_starts: &[(PlayerId, crate::state::Timestamp)],
    player: PlayerId,
) -> Option<crate::state::Timestamp> {
    turn_starts
        .iter()
        .find_map(|&(p, ts)| (p == player).then_some(ts))
}

pub(super) fn direct_permanent_class(
    engine: &MagicEngine,
    object: ObjectId,
    anthems: &[Layer7Anthem],
    pt_effects: &[Layer7PtEffect],
    stack_named: &[ObjectId],
    turn_starts: &[(PlayerId, crate::state::Timestamp)],
) -> Option<Hash256> {
    if stack_named.contains(&object) || pt_effects.iter().any(|eff| eff.target == object) {
        return None;
    }
    let state = engine.state.objects().get(object)?;
    let ObjectRole::Permanent(perm) = &state.role else {
        return None;
    };
    if perm.phased_out || !perm.damage.deathtouch_sources.is_empty() || !state.counters.is_empty() {
        return None;
    }
    let card = state.representation.card_like()?;
    if card.copy.is_some() || card.face.face_down.is_some() {
        return None;
    }
    let CardSubstrate::Components {
        definition,
        arrangement: ComponentArrangement::Single { component },
        ..
    } = &card.substrate
    else {
        return None;
    };
    let face = engine.pack.catalog().face(card.face.face)?;
    let pt = match (&face.power, &face.toughness) {
        (Some(NumberExpr::Constant(p)), Some(NumberExpr::Constant(t))) => {
            let mut power = *p;
            let mut toughness = *t;
            for anthem in anthems {
                if anthem.matches(object, perm.base_controller, &face.type_line, face.colors) {
                    power = power.checked_add(anthem.dp)?;
                    toughness = toughness.checked_add(anthem.dt)?;
                }
            }
            for eff in pt_effects {
                if eff.target == object {
                    power = power.checked_add(eff.dp)?;
                    toughness = toughness.checked_add(eff.dt)?;
                }
            }
            Some((power, toughness))
        }
        (None, None) => None,
        _ => return None,
    };
    let owner = engine
        .state
        .components
        .get(*component)
        .and_then(|c| match c.owner {
            crate::state::ComponentOwner::Player(player) => Some(player),
            crate::state::ComponentOwner::Binding(binding) => engine
                .state
                .owner_bindings
                .get(binding)
                .map(|b| b.effective_owner),
        })
        .map_or(u64::MAX, |p| u64::from(p.0));
    let controlled_since_turn = lookup_turn_start(turn_starts, perm.base_controller)
        .is_some_and(|turn_start| perm.controlled_since <= turn_start);
    let mut h0 = crate::state::fast_hash::FastHasher::new(0x517c_c1b7_2722_0a95);
    let mut h1 = crate::state::fast_hash::FastHasher::new(0x2545_f491_4f6c_dd1d);
    feed_u64(&mut h0, &mut h1, u64::from(definition.index()));
    feed_u64(&mut h0, &mut h1, u64::from(card.face.face.index()));
    feed_u64(&mut h0, &mut h1, u64::from(perm.base_controller.0));
    feed_u64(&mut h0, &mut h1, owner);
    feed_u64(&mut h0, &mut h1, u64::from(perm.tapped));
    feed_u64(&mut h0, &mut h1, u64::from(controlled_since_turn));
    feed_u64(&mut h0, &mut h1, perm.damage.marked.get().cast_unsigned());
    match perm.last_declared_attacker_turn {
        Some(turn) => {
            feed_u64(&mut h0, &mut h1, 1);
            feed_u64(&mut h0, &mut h1, turn.0);
        }
        None => feed_u64(&mut h0, &mut h1, 0),
    }
    if let Some((p, t)) = pt {
        feed_u64(&mut h0, &mut h1, 1);
        feed_u64(&mut h0, &mut h1, p.cast_unsigned());
        feed_u64(&mut h0, &mut h1, t.cast_unsigned());
    } else {
        feed_u64(&mut h0, &mut h1, 0);
    }
    feed_u64(&mut h0, &mut h1, state.designations.len() as u64);
    for d in &state.designations {
        if !engine.characteristic_rules.history_only(d.kind) {
            return None;
        }
        feed_u64(&mut h0, &mut h1, u64::from(d.kind.0));
        feed_u64(&mut h0, &mut h1, u64::from(d.slot));
        match &d.duration {
            crate::state::Duration::Permanent => feed_u64(&mut h0, &mut h1, 1),
            crate::state::Duration::UntilEndOfTurn(t) => {
                feed_u64(&mut h0, &mut h1, 2);
                feed_u64(&mut h0, &mut h1, t.turn.0);
            }
            crate::state::Duration::UntilEndOfCombat(t) => {
                feed_u64(&mut h0, &mut h1, 3);
                feed_u64(&mut h0, &mut h1, t.turn.0);
            }
            _ => return None,
        }
        hash_typed_value(&mut h0, &mut h1, &d.value);
    }
    let a = h0.finish();
    let b = h1.finish();
    let mut out = [0_u8; 32];
    out[..8].copy_from_slice(&a.to_le_bytes());
    out[8..16].copy_from_slice(&b.to_le_bytes());
    out[16..24].copy_from_slice(&(a ^ b.rotate_left(29)).to_le_bytes());
    out[24..].copy_from_slice(&(b ^ a.rotate_left(13)).to_le_bytes());
    Some(Hash256(out))
}

fn try_enumerate_direct_attackers(
    engine: &MagicEngine,
    actor: PlayerId,
    defender: PlayerId,
    limit: usize,
    handles: &DirectHandleMapper,
) -> Option<SimulationDecisions> {
    let game = engine.state.active_game_id();
    let battlefield = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
    let pt_effects = crate::state::summarize_pure_layer7_pt_effects(
        &engine.state,
        game,
        &engine.characteristic_rules,
    )?;
    // If defender controls any planeswalker or battle, fall back to full defender targeting.
    let pw = engine.pack.planeswalker_type();
    let battle = engine.pack.damageable_types()[2];
    if pw.is_some() || battle.is_some() {
        for &obj in battlefield {
            if let Some(st) = engine.state.objects().get(obj)
                && let ObjectRole::Permanent(perm) = &st.role
                && perm.base_controller == defender
                && let Some(card) = st.representation.card_like()
                && let Some(face) = engine.pack.catalog().face(card.face.face)
                && (pw.is_some_and(|t| face.type_line.card_types.contains(&t))
                    || battle.is_some_and(|t| face.type_line.card_types.contains(&t)))
            {
                return None;
            }
        }
    }
    let anthems = engine.state.layer7_anthems_slice(
        game,
        engine.pack.catalog(),
        &engine.characteristic_rules,
    )?;
    let anthems_slice = anthems.as_slice();
    let stack_named = collect_stack_named(engine);
    let turn_starts = collect_turn_starts(&engine.active_flow().turn.player_turn_starts);
    let turn_start = lookup_turn_start(&turn_starts, actor);
    let mut classes: Vec<(Option<Hash256>, Vec<AnalysisHandle>)> = Vec::new();
    for &obj in battlefield {
        let Some(st) = engine.state.objects().get(obj) else {
            continue;
        };
        let ObjectRole::Permanent(perm) = &st.role else {
            continue;
        };
        if perm.phased_out
            || perm.tapped
            || perm.base_controller != actor
            || turn_start.is_none_or(|ts| perm.controlled_since > ts)
        {
            continue;
        }
        let Some(card) = st.representation.card_like() else {
            continue;
        };
        let CardSubstrate::Components { definition, .. } = &card.substrate else {
            continue;
        };
        if !engine.pack.is_creature(*definition) {
            continue;
        }
        let handle = handles.encode(obj)?;
        let class = direct_permanent_class(
            engine,
            obj,
            anthems_slice,
            &pt_effects,
            &stack_named,
            &turn_starts,
        );
        match classes
            .iter_mut()
            .find(|(key, _)| key.is_some() && *key == class)
        {
            Some((_, members)) => members.push(handle),
            None => classes.push((class, vec![handle])),
        }
    }
    for (_, members) in &mut classes {
        members.sort_unstable();
    }
    classes.sort_by_key(|(_, members)| members[0]);
    let grouped: Vec<Vec<AnalysisHandle>> = classes.into_iter().map(|(_, m)| m).collect();
    let mut edges = Vec::new();
    let exhaustive = class_subsets(&grouped, limit, |attackers| {
        edges.push(SimulationDecisionEdge {
            decision: SimulationDecision {
                steps: vec![SimulationAction {
                    player: actor,
                    kind: SimulationActionKind::Attack {
                        attacker_defenders: Vec::new(),
                        attackers,
                        defender,
                    },
                }],
            },
            position: None,
            work_used: 0,
        });
    });
    Some(SimulationDecisions {
        edges,
        complete: exhaustive,
        exhaustive,
    })
}

fn try_enumerate_direct_blockers(
    engine: &MagicEngine,
    actor: PlayerId,
    combat: &crate::state::CombatState,
    limit: usize,
    handles: &DirectHandleMapper,
) -> Option<SimulationDecisions> {
    let game = engine.state.active_game_id();
    let battlefield = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
    let pt_effects = crate::state::summarize_pure_layer7_pt_effects(
        &engine.state,
        game,
        &engine.characteristic_rules,
    )?;
    let anthems = engine.state.layer7_anthems_slice(
        game,
        engine.pack.catalog(),
        &engine.characteristic_rules,
    )?;
    let anthems_slice = anthems.as_slice();
    let stack_named = collect_stack_named(engine);
    let turn_starts = collect_turn_starts(&engine.active_flow().turn.player_turn_starts);
    let mut attackers = Vec::with_capacity(combat.attackers.len());
    let mut all_attacker_handles = Vec::with_capacity(combat.attackers.len());
    for assignment in &combat.attackers {
        if assignment.band.is_some() || assignment.defending_player != actor {
            return None;
        }
        let handle = handles.encode(assignment.attacker)?;
        let (power, _) =
            direct_creature_pt(engine, assignment.attacker, anthems_slice, &pt_effects)?;
        let class = direct_permanent_class(
            engine,
            assignment.attacker,
            anthems_slice,
            &pt_effects,
            &stack_named,
            &turn_starts,
        );
        all_attacker_handles.push(handle);
        attackers.push(Attacker {
            handle,
            class,
            power,
        });
    }
    all_attacker_handles.sort_unstable();
    all_attacker_handles.dedup();
    attackers.sort_by_key(|a| (std::cmp::Reverse(a.power), a.handle));

    let mut options = Vec::with_capacity(battlefield.len().min(16));
    for &obj in battlefield {
        let Some(st) = engine.state.objects().get(obj) else {
            continue;
        };
        let ObjectRole::Permanent(perm) = &st.role else {
            continue;
        };
        if perm.phased_out || perm.tapped || perm.base_controller != actor {
            continue;
        }
        let Some(card) = st.representation.card_like() else {
            continue;
        };
        let CardSubstrate::Components { definition, .. } = &card.substrate else {
            continue;
        };
        if !engine.pack.is_creature(*definition) {
            continue;
        }
        let blocker = handles.encode(obj)?;
        let class = direct_permanent_class(
            engine,
            obj,
            anthems_slice,
            &pt_effects,
            &stack_named,
            &turn_starts,
        );
        options.push(BlockOption {
            blocker,
            attackers: std::borrow::Cow::Borrowed(&all_attacker_handles),
            required: false,
            class,
        });
    }
    options.sort_by_key(|o| o.blocker);
    let mut edges = Vec::new();
    let exhaustive = block_assignments(&options, &attackers, limit, |assignments| {
        edges.push(SimulationDecisionEdge {
            decision: SimulationDecision {
                steps: vec![SimulationAction {
                    player: actor,
                    kind: SimulationActionKind::Block(assignments),
                }],
            },
            position: None,
            work_used: 0,
        });
    });
    Some(SimulationDecisions {
        edges,
        complete: exhaustive,
        exhaustive,
    })
}

pub(super) fn has_extra_playable_or_face_down(
    engine: &MagicEngine,
    actor: PlayerId,
    static_free: bool,
) -> bool {
    has_extra_playable_or_face_down_inner(engine, actor, static_free)
}

pub(super) fn stack_all_plain_hand_spells(engine: &MagicEngine) -> bool {
    engine.stack_objects().iter().all(|&obj| {
        engine.state.objects().get(obj).is_some_and(|st| {
            matches!(
                st.role,
                ObjectRole::StackAbility(_) | ObjectRole::InherentAbility(_)
            ) || st.representation.card_like().is_some_and(|card| {
                card.copy.is_none()
                    && card.face.face_down.is_none()
                    && engine
                        .pack
                        .face_spell_info(card.face.face)
                        .is_some_and(|info| info.is_plain_hand_spell)
            })
        })
    })
}

fn mana_kind_matches_color(kind: crate::state::ManaKind, color: crate::state::Color) -> bool {
    matches!(
        (kind, color),
        (crate::state::ManaKind::White, crate::state::Color::White)
            | (crate::state::ManaKind::Blue, crate::state::Color::Blue)
            | (crate::state::ManaKind::Black, crate::state::Color::Black)
            | (crate::state::ManaKind::Red, crate::state::Color::Red)
            | (crate::state::ManaKind::Green, crate::state::Color::Green)
    )
}

pub(super) fn mana_pool_can_possibly_pay(
    pool: &[SimpleManaCandidate],
    requirements: &[crate::state::ManaRequirement],
) -> bool {
    use crate::state::ManaRequirement;
    let mut total_needed = 0_usize;
    for req in requirements {
        let count = match req {
            ManaRequirement::Generic(n)
            | ManaRequirement::Colored(_, n)
            | ManaRequirement::Hybrid(_, _, n)
            | ManaRequirement::Colorless(n)
            | ManaRequirement::Snow(n) => usize::try_from(n.get().max(0)).unwrap_or(usize::MAX),
        };
        total_needed = total_needed.saturating_add(count);
        if pool.len() < total_needed {
            return false;
        }
        match req {
            ManaRequirement::Generic(_) => {}
            ManaRequirement::Colored(color, _) => {
                if pool
                    .iter()
                    .filter(|c| mana_kind_matches_color(c.unit.kind, *color))
                    .count()
                    < count
                {
                    return false;
                }
            }
            ManaRequirement::Hybrid(a, b, _) => {
                if pool
                    .iter()
                    .filter(|c| {
                        mana_kind_matches_color(c.unit.kind, *a)
                            || mana_kind_matches_color(c.unit.kind, *b)
                    })
                    .count()
                    < count
                {
                    return false;
                }
            }
            ManaRequirement::Colorless(_) => {
                if pool
                    .iter()
                    .filter(|c| c.unit.kind == crate::state::ManaKind::Colorless)
                    .count()
                    < count
                {
                    return false;
                }
            }
            ManaRequirement::Snow(_) => {
                if pool.iter().filter(|c| c.unit.snow).count() < count {
                    return false;
                }
            }
        }
    }
    true
}

pub(super) fn card_has_non_battlefield_activated_ability(
    engine: &MagicEngine,
    face_id: vizier_content_magic::FaceDefId,
) -> bool {
    let Some(face) = engine.pack.catalog().face(face_id) else {
        return true;
    };
    face.abilities.iter().any(|id| {
        engine.pack.catalog().ability(*id).is_none_or(|ability| {
            ability.kind == vizier_content_magic::AbilityKind::Activated
                && ability
                    .active_zones
                    .zones
                    .iter()
                    .any(|zone| *zone != vizier_content_magic::AbilityZone::Battlefield)
        })
    })
}

/// Fast path for [`MagicEngine::priority_offers`] when `priority_mana_offer`
/// already returned `false` (no priority mana abilities available). Returns
/// `Some(true)` if passing priority is the only legal move, `Some(false)` if a
/// plain land play is offered, or `None` to fall back to `project_actions`.
pub(in crate::game) fn try_direct_priority_only_pass(
    engine: &MagicEngine,
    viewer: PlayerId,
) -> Option<bool> {
    try_direct_priority_only_pass_inner(engine, viewer, true)
}

/// Fast path for [`MagicEngine::priority_only_pass_ignoring_mana`] without
/// building a `ViewerProjection`. Returns `Some(true)` if passing priority is
/// the only non-mana move, `Some(false)` if a plain land play is offered, or
/// `None` to fall back to `project_priority_actions_inner`.
pub(in crate::game) fn try_direct_priority_only_pass_ignoring_mana(
    engine: &MagicEngine,
    viewer: PlayerId,
) -> Option<bool> {
    try_direct_priority_only_pass_inner(engine, viewer, false)
}

fn try_direct_priority_only_pass_inner(
    engine: &MagicEngine,
    viewer: PlayerId,
    assume_no_mana: bool,
) -> Option<bool> {
    if !matches!(engine.state.status, MatchStatus::InProgress)
        || engine.in_flight.is_some()
        || engine.cost_query_regions.is_some()
        || engine.state.instances.len() != 1
        || !matches!(engine.active_game().execution, ExecutionState::Ready)
        || crate::game::opening_start::chooser(engine).is_some()
        || crate::game::turn::opening_hands_pending(&engine.state)
        || engine.priority_holder() != Some(viewer)
        || !engine.rules_query().has_static_free_battlefield()
        || !engine.player(viewer).is_some_and(|p| p.mana.is_empty())
        || !engine
            .prohibited_original_expansions()
            .is_ok_and(|p| p.is_empty())
        || !stack_all_plain_hand_spells(engine)
    {
        return None;
    }
    let mut seats = engine.seats_of(viewer);
    if seats.next() != Some(viewer) || seats.next().is_some() {
        return None;
    }
    if has_extra_playable_or_face_down(engine, viewer, true) {
        return None;
    }
    for &obj in engine.objects_in(engine.location(ZoneKind::Graveyard, Some(viewer))) {
        let st = engine.state.active_object(obj)?;
        let card = st.representation.card_like()?;
        let CardSubstrate::Components { definition, .. } = &card.substrate else {
            return None;
        };
        if engine
            .pack
            .card_may_have_non_mana_activated_ability(*definition)
            && card_has_non_battlefield_activated_ability(engine, card.face.face)
        {
            return None;
        }
    }
    let sorcery = engine.sorcery_timing(viewer);
    let lands_allowed = sorcery
        && engine.land_play_allowed(viewer)
        && engine.players_can_play_lands().unwrap_or(false)
        && engine.lands_can_enter_battlefield().unwrap_or(false);
    let mut no_mana_offer: Option<bool> = assume_no_mana.then_some(true);
    for &obj in engine.objects_in(engine.location(ZoneKind::Hand, Some(viewer))) {
        let st = engine.state.active_object(obj)?;
        if !st.counters.is_empty()
            || st
                .designations
                .iter()
                .any(|d| !engine.characteristic_rules.history_only(d.kind))
        {
            return None;
        }
        let card = st.representation.card_like()?;
        if card.copy.is_some() || card.face.face_down.is_some() {
            return None;
        }
        let CardSubstrate::Components {
            definition,
            arrangement: ComponentArrangement::Single { .. },
            ..
        } = &card.substrate
        else {
            return None;
        };
        let face_info = engine.pack.face_spell_info(card.face.face)?;
        if face_info.is_plain_land {
            if lands_allowed {
                return Some(false);
            }
            if engine
                .pack
                .card_may_have_non_mana_activated_ability(*definition)
                && card_has_non_battlefield_activated_ability(engine, card.face.face)
            {
                return None;
            }
            continue;
        }
        if face_info.is_plain_hand_spell
            && !crate::game::controlled_play::is_instructed_cast(
                engine,
                crate::game::in_flight::InFlightSubject::Cast(obj),
            )
            && !engine
                .pack
                .card_may_have_non_mana_activated_ability(*definition)
        {
            if !sorcery && !face_info.can_cast_at_instant_speed {
                continue;
            }
            if face_info.has_fixed_mana_cost
                && *no_mana_offer.get_or_insert_with(|| !engine.priority_mana_offer(viewer))
            {
                continue;
            }
        }
        return None;
    }
    if engine.rules_query().has_no_activated_permanents() {
        return Some(true);
    }
    if !assume_no_mana {
        return None;
    }
    for &obj in engine.objects_in(engine.location(ZoneKind::Battlefield, None)) {
        let Some(st) = engine.state.objects().get(obj) else {
            continue;
        };
        let ObjectRole::Permanent(perm) = &st.role else {
            continue;
        };
        if perm.phased_out {
            continue;
        }
        let card = st.representation.card_like()?;
        let CardSubstrate::Components {
            definition,
            arrangement: ComponentArrangement::Single { .. },
            ..
        } = &card.substrate
        else {
            return None;
        };
        if !engine
            .pack
            .card_may_have_non_mana_activated_ability(*definition)
        {
            continue;
        }
        if perm.base_controller != viewer {
            let face = engine.pack.catalog().face(card.face.face)?;
            let controller_only = face.abilities.iter().all(|id| {
                engine.pack.catalog().ability(*id).is_some_and(|a| {
                    a.activation.as_ref().is_none_or(|act| {
                        act.authority == vizier_content_magic::ActivationAuthority::Controller
                    })
                })
            });
            if controller_only {
                continue;
            }
            return None;
        }
        let abilities = engine.effective_activated_abilities(obj)?;
        for (ordinal, ability) in abilities {
            let activation = crate::AbilityActivation {
                source: obj,
                ability_ordinal: ordinal,
            };
            if engine.activation_source_can_pay(viewer, activation, ability) {
                if engine
                    .prepare_simple_activated_ability(viewer, activation)
                    .is_some_and(|spec| spec.free)
                {
                    return Some(false);
                }
                return None;
            }
        }
    }
    Some(true)
}

fn has_extra_playable_or_face_down_inner(
    engine: &MagicEngine,
    actor: PlayerId,
    static_free: bool,
) -> bool {
    let active_objects = engine.state.objects();
    let skip_battlefield_face_down = engine.rules_query().has_vanilla_combat_battlefield();
    let skip_library_top = static_free && !crate::state::verifying_memos();
    for region in engine.active_game().regions.values() {
        match (region.kind, region.scope) {
            (ZoneKind::Exile | ZoneKind::Command, crate::state::RegionScope::Shared) => {
                if !region.loose_objects.is_empty() {
                    return true;
                }
            }
            (ZoneKind::Library, crate::state::RegionScope::Player(owner))
                if owner == actor && !skip_library_top =>
            {
                if region.loose_objects.last().is_some_and(|&top| {
                    crate::game::library_top_permission::can_play_land(engine, actor, top)
                        || crate::game::library_top_permission::can_cast(engine, actor, top, false)
                        || crate::game::library_top_permission::can_cast(engine, actor, top, true)
                }) {
                    return true;
                }
            }
            (ZoneKind::Graveyard, crate::state::RegionScope::Player(owner)) if owner == actor => {
                for &obj in &region.loose_objects {
                    let Some(st) = active_objects.get(obj) else {
                        return true;
                    };
                    let Some(card) = st.representation.card_like() else {
                        return true;
                    };
                    if !engine
                        .pack
                        .face_spell_info(card.face.face)
                        .is_some_and(|info| {
                            !info.has_play_permission
                                && (info.is_plain_hand_spell || info.is_plain_land)
                        })
                    {
                        return true;
                    }
                }
            }
            (ZoneKind::Battlefield, crate::state::RegionScope::Shared)
                if !skip_battlefield_face_down =>
            {
                for &obj in &region.loose_objects {
                    if let Some(st) = active_objects.get(obj)
                        && let Some(card) = st.representation.card_like()
                        && card.face.face_down.is_some()
                    {
                        return true;
                    }
                }
            }
            _ => {}
        }
    }
    false
}

/// Collects `actor`'s simple zero-cost single-unit tap mana pool ONCE per
/// priority node so every plain hand spell shares one battlefield scan.
fn collect_direct_simple_mana_pool(
    engine: &MagicEngine,
    actor: PlayerId,
    group_basics: bool,
    handles: &DirectHandleMapper,
) -> Option<Vec<SimpleManaCandidate>> {
    let query = engine.rules_query();
    let battlefield = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
    let mut candidates = Vec::with_capacity(battlefield.len().min(8));
    let mut basic_groups: SmallVec<[(vizier_content_magic::CardDefId, crate::state::ManaKind); 8]> =
        SmallVec::new();
    for &obj in battlefield {
        let state = engine.state.objects().get(obj)?;
        let ObjectRole::Permanent(perm) = &state.role else {
            continue;
        };
        if perm.phased_out || perm.base_controller != actor {
            continue;
        }
        let card = state.representation.card_like()?;
        if card.copy.is_some() || card.face.face_down.is_some() {
            return None;
        }
        let CardSubstrate::Components {
            definition,
            arrangement: ComponentArrangement::Single { .. },
            ..
        } = &card.substrate
        else {
            return None;
        };
        if !engine.pack.card_may_have_mana_ability(*definition) {
            continue;
        }
        if !state.counters.is_empty()
            || state
                .designations
                .iter()
                .any(|d| !engine.characteristic_rules.history_only(d.kind))
        {
            return None;
        }
        let face_info = engine.pack.face_spell_info(card.face.face)?;
        let tap = face_info.simple_tap_mana?;
        if tap.amount != 1 {
            return None;
        }
        if perm.tapped {
            continue;
        }
        if tap.is_creature && !query.continuously_controlled_since_controllers_turn(obj, actor) {
            continue;
        }
        let handle = handles.encode(obj)?;
        let activation = crate::ManaAbilityActivation {
            source: obj,
            ability_ordinal: tap.ordinal,
            mana_kind: None,
            sacrifice: None,
            counters_removed: None,
        };
        let restrictions = if engine.pack.marks_mana_producers() {
            crate::game::mana_unit_restrictions::simple_producer_restrictions(
                tap.is_basic_land,
                tap.is_creature,
            )?
        } else {
            Vec::new()
        };
        let unit = crate::state::ManaUnit {
            kind: tap.kind,
            amount: crate::state::GameInt::new(tap.amount),
            source: ObjectReference::Live(obj),
            produced_by: engine.state.next_event,
            restrictions,
            cast_only: None,
            riders: Vec::new(),
            snow: tap.is_snow,
            expires: crate::state::ManaExpiry::Step,
        };
        let group = if group_basics
            && tap.is_basic_land
            && !engine
                .pack
                .card_may_have_non_mana_activated_ability(*definition)
        {
            let key = (*definition, tap.kind);
            if let Some(pos) = basic_groups.iter().position(|k| *k == key) {
                Some(pos)
            } else if basic_groups.len() < 64 {
                let pos = basic_groups.len();
                basic_groups.push(key);
                Some(pos)
            } else {
                return None;
            }
        } else {
            None
        };
        candidates.push(SimpleManaCandidate {
            handle,
            object: obj,
            activation,
            unit,
            group,
        });
    }
    if !candidates.windows(2).all(|w| {
        (
            w[0].handle,
            w[0].activation.ability_ordinal,
            w[0].activation.mana_kind,
        ) <= (
            w[1].handle,
            w[1].activation.ability_ordinal,
            w[1].activation.mana_kind,
        )
    }) {
        candidates.sort_by(|a, b| {
            (
                a.handle,
                a.activation.ability_ordinal,
                a.activation.mana_kind,
            )
                .cmp(&(
                    b.handle,
                    b.activation.ability_ordinal,
                    b.activation.mana_kind,
                ))
        });
    }
    Some(candidates)
}

#[expect(
    clippy::too_many_arguments,
    reason = "shares precomputed anthem, P/T effect, and stack-named summaries"
)]
fn select_direct_target_branches(
    position: &HypotheticalPosition,
    actor: PlayerId,
    subject: crate::game::in_flight::InFlightSubject,
    group: &crate::game::PendingTargetGroup,
    unique_source: Option<ObjectId>,
    anthems: &[Layer7Anthem],
    pt_effects: &[Layer7PtEffect],
    stack_named: &[ObjectId],
    handles: &DirectHandleMapper,
) -> Option<Vec<(SimulationTarget, crate::Target)>> {
    let engine = &position.engine;
    let outcomes = if position.prune_targets {
        super::simulation_target_outcome::target_outcomes_for_subject(
            engine,
            actor,
            subject,
            std::slice::from_ref(group),
        )
    } else {
        std::collections::BTreeMap::new()
    };
    let wasted_on_own = match outcomes.get(&group.id) {
        Some(super::simulation_target_outcome::TargetOutcome::Harms) => Some(true),
        Some(super::simulation_target_outcome::TargetOutcome::Helps) => Some(false),
        Some(super::simulation_target_outcome::TargetOutcome::Either) | None => None,
    };
    let mut mapped = Vec::with_capacity(group.legal_targets.len());
    for &raw_target in &group.legal_targets {
        let sim_target = match raw_target {
            crate::Target::Player(p) => SimulationTarget::Player(p),
            crate::Target::Object(obj) => SimulationTarget::Card(handles.encode(obj)?),
        };
        mapped.push((raw_target, sim_target));
    }
    let surviving: Vec<(crate::Target, SimulationTarget)> = if let Some(wasted) = wasted_on_own {
        let query = engine.rules_query();
        let kept: Vec<_> = mapped
            .iter()
            .filter(|(raw, _)| {
                let controller = match *raw {
                    crate::Target::Player(p) => Some(p),
                    crate::Target::Object(obj) => query.controller(obj),
                };
                controller.is_none_or(|ctrl| (ctrl == actor) != wasted)
            })
            .cloned()
            .collect();
        if kept.is_empty() { mapped } else { kept }
    } else {
        mapped
    };
    let turn_starts = collect_turn_starts(&engine.active_flow().turn.player_turn_starts);
    let mut seen_classes = BTreeSet::new();
    let mut chosen = Vec::with_capacity(surviving.len());
    for (raw, sim) in surviving {
        let keep = match raw {
            crate::Target::Object(obj) if unique_source == Some(obj) => true,
            crate::Target::Object(obj) if group.legal_targets.len() > 1 => {
                direct_permanent_class(engine, obj, anthems, pt_effects, stack_named, &turn_starts)
                    .is_none_or(|class| seen_classes.insert(class))
            }
            _ => true,
        };
        if keep {
            chosen.push((sim, raw));
        }
    }
    chosen.sort_by(|left, right| left.0.cmp(&right.0));
    Some(chosen)
}

pub(super) fn direct_lands_allowed_static_free(
    engine: &MagicEngine,
    actor: PlayerId,
    sorcery: bool,
) -> bool {
    if !sorcery {
        return false;
    }
    let fast_allowed = engine
        .player(actor)
        .is_some_and(|p| p.turn_usage.lands_played.get() < 1)
        && engine.players_can_play_lands().unwrap_or(false)
        && engine.lands_can_enter_battlefield().unwrap_or(false);
    if crate::state::verifying_memos() {
        let ref_allowed = engine.land_play_allowed(actor)
            && engine.players_can_play_lands().unwrap_or(false)
            && engine.lands_can_enter_battlefield().unwrap_or(false);
        assert_eq!(
            fast_allowed, ref_allowed,
            "static-free fast land_play_allowed disagreed with full check"
        );
    }
    fast_allowed
}

#[expect(
    clippy::too_many_arguments,
    reason = "appends direct cast edges for one verified plain hand spell using lazy caches"
)]
fn append_direct_hand_spell_edges(
    position: &HypotheticalPosition,
    actor: PlayerId,
    obj: ObjectId,
    info: crate::cardpack::runtime_index::FaceSpellInfo,
    limit: usize,
    mana_pool: &[SimpleManaCandidate],
    anthems_cache: &mut Option<Layer7AnthemSlice>,
    stack_named_cache: &mut Option<SmallVec<[ObjectId; 8]>>,
    pt_effects: &[Layer7PtEffect],
    handles: &DirectHandleMapper,
    empty: &StackChoices,
    scratch: &mut SimpleManaScratch,
    edges: &mut Vec<SimulationDecisionEdge>,
    exhaustive: &mut bool,
) -> Option<()> {
    let engine = &position.engine;
    let game = engine.state.active_game_id();
    let subject = crate::game::in_flight::InFlightSubject::Cast(obj);
    let cost_ctx = engine.simple_cast_payment_cost_context(actor, subject, empty)?;
    let initial = cost_ctx.remaining(&[]);
    if initial.is_empty()
        || !mana_pool_can_possibly_pay(mana_pool, &initial)
        || !mana_pool
            .iter()
            .any(|c| pays_something_req(c.unit.kind, &initial))
    {
        return Some(());
    }
    let handle = handles.encode(obj)?;
    let cast_step = SimulationAction {
        player: actor,
        kind: SimulationActionKind::Cast(handle),
    };
    if info.has_spell_targets {
        let groups = engine.legal_target_groups_for_subject_with_choices(subject, empty);
        let [group] = groups.as_slice() else {
            return None;
        };
        if group.legal_targets.is_empty() {
            return Some(());
        }
        if group.minimum != 1
            || group.maximum != 1
            || group.ordered
            || group.allow_repeated
            || !group.candidate_partitions.is_empty()
            || !group.relations.is_empty()
            || engine.target_division_total(subject, empty).is_some()
        {
            return None;
        }
        let anthems = match anthems_cache {
            Some(a) => a.as_slice(),
            None => anthems_cache
                .insert(engine.state.layer7_anthems_slice(
                    game,
                    engine.pack.catalog(),
                    &engine.characteristic_rules,
                )?)
                .as_slice(),
        };
        let stack_named = stack_named_cache
            .get_or_insert_with(|| collect_stack_named(engine))
            .as_slice();
        let chosen = select_direct_target_branches(
            position,
            actor,
            subject,
            group,
            None,
            anthems,
            pt_effects,
            stack_named,
            handles,
        )?;
        for (sim_target, _raw_target) in chosen {
            let base_steps = [
                cast_step.clone(),
                SimulationAction {
                    player: actor,
                    kind: SimulationActionKind::ChooseTarget(sim_target),
                },
            ];
            walk_simple_mana_deferred_into(
                limit,
                exhaustive,
                actor,
                &cost_ctx,
                mana_pool,
                &base_steps,
                &initial,
                AnalysisHandle(0),
                scratch,
                edges,
            );
        }
    } else {
        let base_steps = [cast_step];
        walk_simple_mana_deferred_into(
            limit,
            exhaustive,
            actor,
            &cost_ctx,
            mana_pool,
            &base_steps,
            &initial,
            AnalysisHandle(0),
            scratch,
            edges,
        );
    }
    Some(())
}

fn try_enumerate_direct_priority(
    position: &HypotheticalPosition,
    actor: PlayerId,
    limit: usize,
    handles: &DirectHandleMapper,
) -> Option<SimulationDecisions> {
    let engine = &position.engine;
    let stack_empty = engine.stack_objects().is_empty();
    if !engine.player(actor).is_some_and(|p| p.mana.is_empty())
        || has_extra_playable_or_face_down(engine, actor, true)
        || !engine
            .prohibited_original_expansions()
            .is_ok_and(|p| p.is_empty())
        || (!stack_empty && !stack_all_plain_hand_spells(engine))
    {
        return None;
    }
    let game = engine.state.active_game_id();
    let pt_effects = crate::state::summarize_pure_layer7_pt_effects(
        &engine.state,
        game,
        &engine.characteristic_rules,
    )?;
    let group_basics = super::simulation_payment_groups::certified(position);
    let mut mana_pool_cache: Option<Vec<SimpleManaCandidate>> = None;
    let mut stack_named_cache: Option<SmallVec<[ObjectId; 8]>> = stack_empty.then(SmallVec::new);
    let mut anthems_cache: Option<Layer7AnthemSlice> = None;
    let sorcery = stack_empty && engine.sorcery_timing(actor);
    let mut lands_allowed_cache: Option<bool> = None;
    let spells_allowed = crate::game::spell_casting_prohibition::allowed(engine.rules_query())
        && crate::game::spell_casting_prohibition::within_spell_limit(engine, actor);

    let mut edges = Vec::with_capacity(4);
    edges.push(SimulationDecisionEdge {
        decision: SimulationDecision {
            steps: vec![SimulationAction {
                player: actor,
                kind: SimulationActionKind::Pass,
            }],
        },
        position: None,
        work_used: 0,
    });
    let mut exhaustive = true;
    let mut seen_defs: SmallVec<[vizier_content_magic::CardDefId; 8]> = SmallVec::new();
    let mut scratch = SimpleManaScratch::default();
    let hand = engine.objects_in(engine.location(ZoneKind::Hand, Some(actor)));
    let empty = StackChoices::default();
    for &obj in hand {
        let state = engine.state.active_object(obj)?;
        let card = state.representation.card_like()?;
        if card.copy.is_some() || card.face.face_down.is_some() {
            return None;
        }
        let CardSubstrate::Components {
            definition,
            arrangement: ComponentArrangement::Single { .. },
            ..
        } = &card.substrate
        else {
            return None;
        };
        if seen_defs.contains(definition) {
            continue;
        }
        seen_defs.push(*definition);
        let face_info = engine.pack.face_spell_info(card.face.face)?;
        if face_info.is_plain_land {
            let lands_allowed = *lands_allowed_cache
                .get_or_insert_with(|| direct_lands_allowed_static_free(engine, actor, sorcery));
            if lands_allowed {
                if edges.len() >= limit {
                    exhaustive = false;
                    continue;
                }
                let handle = handles.encode(obj)?;
                edges.push(SimulationDecisionEdge {
                    decision: SimulationDecision {
                        steps: vec![SimulationAction {
                            player: actor,
                            kind: SimulationActionKind::PlayLand(handle),
                        }],
                    },
                    position: None,
                    work_used: 0,
                });
            }
            continue;
        }
        if position.inert_hand == Some(actor) {
            continue;
        }
        let info = engine.plain_hand_spell_info(Some(actor), obj)?;
        if !info.has_fixed_mana_cost
            || !engine
                .pack
                .get(info.card)
                .is_some_and(|c| c.casting_restrictions.is_empty())
            || crate::game::offered_cost::declined(engine, obj)
        {
            return None;
        }
        if !spells_allowed || (!sorcery && !info.can_cast_at_instant_speed) {
            continue;
        }
        let mana_pool = match &mana_pool_cache {
            Some(pool) => pool.as_slice(),
            None => mana_pool_cache
                .insert(collect_direct_simple_mana_pool(
                    engine,
                    actor,
                    group_basics,
                    handles,
                )?)
                .as_slice(),
        };
        if mana_pool.is_empty() {
            continue;
        }
        append_direct_hand_spell_edges(
            position,
            actor,
            obj,
            info,
            limit,
            mana_pool,
            &mut anthems_cache,
            &mut stack_named_cache,
            &pt_effects,
            handles,
            &empty,
            &mut scratch,
            &mut edges,
            &mut exhaustive,
        )?;
    }
    // Non-mana battlefield activated abilities (e.g., Strip Mine on triggers).
    if !engine.rules_query().has_no_activated_permanents() {
        let anthems = match &anthems_cache {
            Some(a) => a.as_slice(),
            None => anthems_cache
                .insert(engine.state.layer7_anthems_slice(
                    game,
                    engine.pack.catalog(),
                    &engine.characteristic_rules,
                )?)
                .as_slice(),
        };
        let stack_named = stack_named_cache
            .get_or_insert_with(|| collect_stack_named(engine))
            .as_slice();
        if !append_direct_activated_abilities(
            position,
            actor,
            limit,
            group_basics,
            &mut mana_pool_cache,
            anthems,
            &pt_effects,
            stack_named,
            handles,
            &mut scratch,
            &mut edges,
            &mut exhaustive,
        ) {
            return None;
        }
    }
    Some(SimulationDecisions {
        edges,
        complete: true,
        exhaustive,
    })
}

#[expect(
    clippy::too_many_arguments,
    reason = "shares precomputed priority mana pool and anthem summaries"
)]
fn append_direct_activated_abilities(
    position: &HypotheticalPosition,
    actor: PlayerId,
    limit: usize,
    group_basics: bool,
    mana_pool_cache: &mut Option<Vec<SimpleManaCandidate>>,
    anthems: &[Layer7Anthem],
    pt_effects: &[Layer7PtEffect],
    stack_named: &[ObjectId],
    handles: &DirectHandleMapper,
    scratch: &mut SimpleManaScratch,
    edges: &mut Vec<SimulationDecisionEdge>,
    exhaustive: &mut bool,
) -> bool {
    let engine = &position.engine;
    let battlefield = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
    for &obj in battlefield {
        let Some(state) = engine.state.objects().get(obj) else {
            continue;
        };
        let ObjectRole::Permanent(perm) = &state.role else {
            continue;
        };
        if perm.phased_out {
            continue;
        }
        let Some(card) = state.representation.card_like() else {
            return false;
        };
        let CardSubstrate::Components {
            definition,
            arrangement: ComponentArrangement::Single { .. },
            ..
        } = &card.substrate
        else {
            return false;
        };
        if !engine
            .pack
            .card_may_have_non_mana_activated_ability(*definition)
        {
            continue;
        }
        let Some(abilities) = engine.effective_activated_abilities(obj) else {
            return false;
        };
        for (ordinal, ability) in abilities {
            let activation = crate::AbilityActivation {
                source: obj,
                ability_ordinal: ordinal,
            };
            if !engine.activation_source_can_pay(actor, activation, ability) {
                continue;
            }
            let Some(spec) =
                engine.prepare_simple_activated_ability_with_def(actor, activation, ability, true)
            else {
                return false;
            };
            let Some(source_handle) = handles.encode(obj) else {
                return false;
            };
            let act_step = SimulationAction {
                player: actor,
                kind: SimulationActionKind::ActivateAbility {
                    source: source_handle,
                    ordinal,
                },
            };
            if let Some(group) = &spec.target_group {
                let Some(chosen) = select_direct_target_branches(
                    position,
                    actor,
                    spec.subject,
                    group,
                    Some(obj),
                    anthems,
                    pt_effects,
                    stack_named,
                    handles,
                ) else {
                    return false;
                };
                let empty_choices = StackChoices::default();
                if engine
                    .validate_in_flight_variables(spec.subject, actor, &empty_choices)
                    .is_err()
                    || engine
                        .validate_in_flight_modes(spec.subject, &empty_choices)
                        .is_err()
                {
                    return false;
                }
                for (sim_target, raw_target) in chosen {
                    let mut choices = StackChoices::default();
                    choices.target_groups.push(TargetGroup {
                        occurrence: TargetOccurrenceId(u64::from(group.id)),
                        restriction: TargetSpecId(group.id),
                        targets: vec![match raw_target {
                            crate::Target::Player(p) => TargetRef::Player(p),
                            crate::Target::Object(o) => TargetRef::Object(o),
                        }],
                    });
                    if engine.flagbearer_target_selection_is_legal(
                        spec.subject,
                        actor,
                        actor,
                        std::slice::from_ref(group),
                        &choices,
                    ) != Ok(true)
                    {
                        return false;
                    }
                    if crate::state::verifying_memos() {
                        assert!(
                            engine
                                .validate_in_flight_choices(spec.subject, actor, &choices)
                                .is_ok(),
                            "direct activated ability fast choice validation disagreed with full validation"
                        );
                    }
                    if spec.free {
                        let skip_free_recheck = !crate::state::verifying_memos()
                            && ability.activation.as_ref().is_some_and(|a| {
                                a.mana_cost.is_none()
                                    && a.dynamic_mana_cost.is_none()
                                    && a.variable_mana_cost_counter.is_none()
                            })
                            && ability.additional_costs.is_empty()
                            && ability.target_count_cost_increase.is_none();
                        if !skip_free_recheck
                            && !engine.subject_cost_is_free(actor, spec.subject, &choices)
                        {
                            return false;
                        }
                        if edges.len() >= limit {
                            *exhaustive = false;
                            break;
                        }
                        edges.push(SimulationDecisionEdge {
                            decision: SimulationDecision {
                                steps: vec![
                                    act_step.clone(),
                                    SimulationAction {
                                        player: actor,
                                        kind: SimulationActionKind::ChooseTarget(sim_target),
                                    },
                                ],
                            },
                            position: None,
                            work_used: 0,
                        });
                    } else {
                        let base_steps = [
                            act_step.clone(),
                            SimulationAction {
                                player: actor,
                                kind: SimulationActionKind::ChooseTarget(sim_target),
                            },
                        ];
                        if !append_direct_paid_activation(
                            engine,
                            actor,
                            spec.subject,
                            &choices,
                            &base_steps,
                            limit,
                            group_basics,
                            mana_pool_cache,
                            handles,
                            scratch,
                            edges,
                            exhaustive,
                        ) {
                            return false;
                        }
                    }
                }
            } else if spec.free {
                if edges.len() >= limit {
                    *exhaustive = false;
                    break;
                }
                edges.push(SimulationDecisionEdge {
                    decision: SimulationDecision {
                        steps: vec![act_step],
                    },
                    position: None,
                    work_used: 0,
                });
            } else {
                let empty = StackChoices::default();
                let base_steps = [act_step];
                if !append_direct_paid_activation(
                    engine,
                    actor,
                    spec.subject,
                    &empty,
                    &base_steps,
                    limit,
                    group_basics,
                    mana_pool_cache,
                    handles,
                    scratch,
                    edges,
                    exhaustive,
                ) {
                    return false;
                }
            }
        }
    }
    true
}

#[expect(
    clippy::too_many_arguments,
    reason = "walks deferred mana payment edges for one non-free activated ability"
)]
fn append_direct_paid_activation(
    engine: &MagicEngine,
    actor: PlayerId,
    subject: crate::game::in_flight::InFlightSubject,
    choices: &StackChoices,
    base_steps: &[SimulationAction],
    limit: usize,
    group_basics: bool,
    mana_pool_cache: &mut Option<Vec<SimpleManaCandidate>>,
    handles: &DirectHandleMapper,
    scratch: &mut SimpleManaScratch,
    edges: &mut Vec<SimulationDecisionEdge>,
    exhaustive: &mut bool,
) -> bool {
    let Some(mana_pool) = (match mana_pool_cache {
        Some(pool) => Some(pool.as_slice()),
        None => collect_direct_simple_mana_pool(engine, actor, group_basics, handles)
            .map(|pool| mana_pool_cache.insert(pool).as_slice()),
    }) else {
        return false;
    };
    let Some(cost_ctx) = engine.simple_activation_payment_cost_context(actor, subject, choices)
    else {
        return false;
    };
    let initial = cost_ctx.remaining(&[]);
    if initial.is_empty()
        || !mana_pool
            .iter()
            .any(|c| pays_something_req(c.unit.kind, &initial))
    {
        return true;
    }
    walk_simple_mana_deferred_into(
        limit,
        exhaustive,
        actor,
        &cost_ctx,
        mana_pool,
        base_steps,
        &initial,
        AnalysisHandle(0),
        scratch,
        edges,
    );
    true
}

fn try_enumerate_direct_damage(
    engine: &MagicEngine,
    actor: PlayerId,
    combat: &crate::state::CombatState,
    limit: usize,
    handles: &DirectHandleMapper,
) -> Option<SimulationDecisions> {
    let sources = engine.remaining_combat_damage_sources(combat, actor).ok()?;
    if sources.is_empty() {
        return None;
    }
    let game = engine.state.active_game_id();
    let pt_effects = crate::state::summarize_pure_layer7_pt_effects(
        &engine.state,
        game,
        &engine.characteristic_rules,
    )?;
    let anthems = engine.state.layer7_anthems_slice(
        game,
        engine.pack.catalog(),
        &engine.characteristic_rules,
    )?;
    let anthems_slice = anthems.as_slice();
    let mut edges = Vec::new();
    let mut exhaustive = true;
    for source in sources {
        let remaining_limit = limit.saturating_sub(edges.len());
        if remaining_limit == 0 {
            exhaustive = false;
            break;
        }
        let source_handle = handles.encode(source)?;
        let (power, _) = direct_creature_pt(engine, source, anthems_slice, &pt_effects)?;
        let (obj_recipients, player_recipients) = engine.combat_damage_recipients(combat, source);
        let mut recipients: Vec<(SimulationTarget, i64)> =
            Vec::with_capacity(obj_recipients.len() + player_recipients.len());
        for obj in obj_recipients {
            let state = engine.state.objects().get(obj)?;
            let ObjectRole::Permanent(perm) = &state.role else {
                return None;
            };
            let (_, toughness) = direct_creature_pt(engine, obj, anthems_slice, &pt_effects)?;
            let lethal = toughness.saturating_sub(perm.damage.marked.get()).max(0);
            recipients.push((SimulationTarget::Card(handles.encode(obj)?), lethal));
        }
        for player in player_recipients {
            recipients.push((SimulationTarget::Player(player), 0));
        }
        recipients.sort();
        if recipients.is_empty() {
            return None;
        }
        let mut rem = remaining_limit;
        let mut amounts = vec![0_i64; recipients.len()];
        exhaustive &= distributions(power, &mut amounts, 0, &mut rem, &mut |amounts| {
            let tramples = recipients.iter().zip(amounts).any(|((target, _), amount)| {
                matches!(target, SimulationTarget::Player(_)) && *amount > 0
            });
            let blockers_lethal =
                recipients
                    .iter()
                    .zip(amounts)
                    .all(|((target, lethal), amount)| {
                        matches!(target, SimulationTarget::Player(_)) || amount >= lethal
                    });
            if tramples && !blockers_lethal {
                return false;
            }
            edges.push(SimulationDecisionEdge {
                decision: SimulationDecision {
                    steps: vec![SimulationAction {
                        player: actor,
                        kind: SimulationActionKind::Damage(
                            recipients
                                .iter()
                                .zip(amounts)
                                .map(|((target, _), amount)| SimulationDamage {
                                    source: source_handle,
                                    target: target.clone(),
                                    amount: *amount,
                                })
                                .collect(),
                        ),
                    }],
                },
                position: None,
                work_used: 0,
            });
            true
        });
    }
    Some(SimulationDecisions {
        edges,
        complete: exhaustive,
        exhaustive,
    })
}

/// Cross-checks direct-enumerated decisions against standard `ViewerProjection`
/// enumeration under `verifying_memos()` by comparing canonicalized action
/// signatures (mapping handles to card definitions / object roles).
pub(super) fn verify_direct_decisions_against_reference(
    position: &HypotheticalPosition,
    direct: &SimulationDecisions,
    limit: usize,
    work_budget: u32,
    skip_mana: bool,
) -> Result<(), SimulationError> {
    let ref_limit = if skip_mana && position.engine.priority_holder().is_some() {
        super::MAX_SIMULATION_ACTIONS
    } else {
        limit
    };
    let mut reference = position.decisions_for_search_via_projection(ref_limit, work_budget)?;
    if skip_mana
        && reference.edges.iter().any(|edge| {
            !matches!(
                edge.decision.steps.first().map(|s| &s.kind),
                Some(SimulationActionKind::ActivateMana { .. })
            )
        })
    {
        reference.edges.retain(|edge| {
            !matches!(
                edge.decision.steps.first().map(|s| &s.kind),
                Some(SimulationActionKind::ActivateMana { .. })
            )
        });
    }
    if reference.edges.len() > limit {
        reference.edges.truncate(limit);
        reference.exhaustive = false;
    }
    if direct.edges.len() != reference.edges.len() {
        let step = position.engine.active_flow().turn.step;
        let phase = position.engine.active_flow().turn.phase;
        let d_kinds: Vec<_> = direct
            .edges
            .iter()
            .map(|e| format!("{:?}", e.decision.steps))
            .collect();
        let r_kinds: Vec<_> = reference
            .edges
            .iter()
            .map(|e| format!("{:?}", e.decision.steps))
            .collect();
        panic!(
            "direct ObjectId enumeration edge count disagreed with ViewerProjection (direct={}, ref={}, limit={}, phase={:?}, step={:?})\nDIRECT:\n{}\nREF:\n{}",
            direct.edges.len(),
            reference.edges.len(),
            limit,
            phase,
            step,
            d_kinds.join("\n"),
            r_kinds.join("\n"),
        );
    }
    assert_eq!(
        (direct.complete, direct.exhaustive),
        (reference.complete, reference.exhaustive),
        "direct ObjectId enumeration flags disagreed with ViewerProjection"
    );
    Ok(())
}
