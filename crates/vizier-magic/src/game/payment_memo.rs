//! Payment questions remembered for as long as a state's content lasts, by
//! the state's memo epoch: which mana abilities can pay for a subject, and
//! the pool after a set of activations. Both are asked by every projection
//! of a payment and again by every source paid.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use vizier_core::{ObjectId, PlayerId};

use super::effective_mana::ManaOffers;
use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use super::mana::ManaSpendPermissions;
use super::payment::ManaProductionQuery;
use super::turn::LiveStaticRestrictions;
use super::{EngineFault, MagicEngine, ManaAbilityActivation};
use crate::state::fast_hash::FastMap;
use crate::state::{FlowAddress, MagicState, ManaUnit};

#[derive(Default)]
struct Memo {
    payable: FastMap<(PlayerId, u64), Vec<ManaAbilityActivation>>,
    static_cost_sources: Option<Vec<ObjectId>>,
    record_holders: FastMap<PlayerId, Arc<RecordHolders>>,
    permission_sources: FastMap<PermissionKind, Arc<Vec<ObjectId>>>,
    land_mana_kinds: FastMap<
        (
            crate::state::FlowAddress,
            PlayerId,
            vizier_rules::LandManaScope,
        ),
        super::payment::qualification::ManaKinds,
    >,
    whole_tap_amounts: FastMap<(FlowAddress, ObjectId), Arc<[i64]>>,
    /// The static restrictions live on the battlefield, once asked.
    live_static_restrictions: Option<LiveStaticRestrictions>,
    activation_trigger_sources: Option<(FlowAddress, Arc<[ObjectId]>)>,
    spend_permissions: FastMap<PlayerId, ManaSpendPermissions>,
    structural_abilities: FastMap<(PlayerId, bool, bool), ManaOffers>,
}

#[derive(Default)]
struct CursorMemo {
    pools: FastMap<(PlayerId, u64), Option<Vec<ManaUnit>>>,
    units: FastMap<ManaAbilityActivation, Result<ManaProductionQuery, EngineFault>>,
}

#[derive(Default)]
struct Memos<T> {
    by_epoch: FastMap<u64, T>,
    order: VecDeque<u64>,
}

const KEPT_EPOCHS: usize = 256;

thread_local! {
    static MEMOS: RefCell<Memos<Memo>> = RefCell::new(Memos::default());
    // Units and pools contain event provenance, so cursor changes expire them.
    static CURSOR_MEMOS: RefCell<Memos<CursorMemo>> = RefCell::new(Memos::default());
}

fn with_memo<R>(state: &MagicState, read: impl FnOnce(&mut Memo) -> R) -> R {
    let epoch = state.memo_epoch.derived();
    MEMOS.with_borrow_mut(|memos| read(memos.ensure(epoch)))
}

fn with_cursor_memo<R>(state: &MagicState, read: impl FnOnce(&mut CursorMemo) -> R) -> R {
    let epoch = state.memo_epoch_value();
    CURSOR_MEMOS.with_borrow_mut(|memos| read(memos.ensure(epoch)))
}

/// Board answers share their epoch across cursor-only events. No ancestor
/// walk or copy is needed; every other mutation changes that epoch.
fn find<T>(state: &MagicState, get: impl FnOnce(&Memo) -> Option<T>) -> Option<T> {
    MEMOS.with_borrow(|memos| {
        memos
            .by_epoch
            .get(&state.memo_epoch.derived())
            .and_then(get)
    })
}

impl<T: Default> Memos<T> {
    fn ensure(&mut self, epoch: u64) -> &mut T {
        if !self.by_epoch.contains_key(&epoch) {
            while self.order.len() >= KEPT_EPOCHS {
                if let Some(oldest) = self.order.pop_front() {
                    self.by_epoch.remove(&oldest);
                }
            }
            self.order.push_back(epoch);
            self.by_epoch.insert(epoch, T::default());
        }
        self.by_epoch.get_mut(&epoch).expect("memo just inserted")
    }
}

/// Payment also reads choices and search assumptions outside `MagicState`.
/// They can change while the state's memo epoch stays the same.
pub(super) fn key_for(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    sources: &[ManaAbilityActivation],
) -> u64 {
    let additional_objects = match engine.in_flight.as_ref().map(|action| &action.stage) {
        Some(InFlightStage::Payment(choices)) => choices.ordered_objects.as_slice(),
        _ => &[],
    };
    let assumed_mana = engine
        .assumed_unbounded_mana
        .get(&player)
        .map(|assumption| assumption.kinds);
    // A declaration's payment keeps its attackers from paying for it, and
    // which those are is in the declaration, not the subject.
    let reserved = if subject == InFlightSubject::CombatDeclaration {
        super::combat_declaration_payment::reserved_sources(engine)
    } else {
        Vec::new()
    };
    // A preview can share the board epoch while electing a different form,
    // payment stage or resolution request. Those decisions change which
    // assistance is available. Include the complete current cursor fence;
    // a deferred search fence must be calculated before it is used as a key.
    let cursor = engine
        .in_flight
        .as_ref()
        .map(InFlightAction::resolved_resume_hash);
    let mut hasher = std::hash::DefaultHasher::new();
    (
        subject,
        sources,
        additional_objects,
        assumed_mana,
        reserved,
        cursor,
    )
        .hash(&mut hasher);
    if let Some(cursor) = engine.in_flight.as_ref()
        && cursor.subject == subject
        && cursor.decision_player == player
    {
        cursor.source_mana_rewards.hash(&mut hasher);
    }
    hasher.finish()
}

/// The sources whose permission names each card of an exile record.
pub(super) type RecordHolders = BTreeMap<ObjectId, Vec<ObjectId>>;

pub(super) fn record_holders(state: &MagicState, player: PlayerId) -> Option<Arc<RecordHolders>> {
    find(state, |memo| memo.record_holders.get(&player).cloned())
}

pub(super) fn remember_record_holders(
    state: &MagicState,
    player: PlayerId,
    holders: Arc<RecordHolders>,
) {
    with_memo(state, |memo| {
        memo.record_holders.insert(player, holders);
    });
}

/// The kinds of permission whose sources a state is scanned for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum PermissionKind {
    /// A static permission to play cards of a zone.
    Play,
    /// A limited permission to cast permanent spells from a graveyard.
    GraveyardSpell,
}

/// The permanents that can have a permission of this kind. The battlefield is
/// scanned once for each content of a state, not once for each card that asks.
pub(super) fn permission_sources(
    engine: &MagicEngine,
    kind: PermissionKind,
    scan: impl FnOnce() -> Vec<ObjectId>,
) -> Arc<Vec<ObjectId>> {
    if let Some(found) = find(&engine.state, |memo| {
        memo.permission_sources.get(&kind).cloned()
    }) {
        if crate::state::verifying_memos() {
            crate::state::check_memo("permission sources", &*found, &scan());
        }
        return found;
    }
    let sources = Arc::new(scan());
    with_memo(&engine.state, |memo| {
        memo.permission_sources.insert(kind, Arc::clone(&sources));
    });
    sources
}

pub(super) fn payable(
    state: &MagicState,
    player: PlayerId,
    key: u64,
) -> Option<Vec<ManaAbilityActivation>> {
    find(state, |memo| memo.payable.get(&(player, key)).cloned())
}

pub(super) fn remember_payable(
    state: &MagicState,
    player: PlayerId,
    key: u64,
    value: &[ManaAbilityActivation],
) {
    with_memo(state, |memo| {
        memo.payable.insert((player, key), value.to_vec());
    });
}

pub(in crate::game) fn qualified_land_mana_kinds(
    state: &MagicState,
    key: (
        crate::state::FlowAddress,
        PlayerId,
        vizier_rules::LandManaScope,
    ),
    compute: impl FnOnce() -> Result<
        std::collections::BTreeMap<
            super::payment::qualification::ScopeKey,
            super::payment::qualification::ManaKinds,
        >,
        EngineFault,
    >,
) -> Result<super::payment::qualification::ManaKinds, EngineFault> {
    let (address, controller, scope) = key;
    if let Some(kinds) = find(state, |memo| memo.land_mana_kinds.get(&key).copied()) {
        if crate::state::verifying_memos() {
            let fresh = compute()?;
            crate::state::check_memo("qualified land mana", &kinds, &fresh[&(controller, scope)]);
        }
        return Ok(kinds);
    }
    let all_kinds = compute()?;
    let result = all_kinds[&(controller, scope)];
    with_memo(state, |memo| {
        memo.land_mana_kinds.extend(
            all_kinds
                .into_iter()
                .map(|((player, selector), kinds)| ((address, player, selector), kinds)),
        );
    });
    Ok(result)
}

/// A source's multiplier products depend on the board, independently of
/// which outcome is being priced. Remember only complete, checked domains.
pub(super) fn whole_tap_amounts(
    state: &MagicState,
    key: (FlowAddress, ObjectId),
    compute: impl FnOnce() -> Result<Arc<[i64]>, EngineFault>,
) -> Result<Arc<[i64]>, EngineFault> {
    if let Some(amounts) = find(state, |memo| memo.whole_tap_amounts.get(&key).cloned()) {
        if crate::state::verifying_memos() {
            crate::state::check_memo("whole tap amounts", &amounts, &compute()?);
        }
        return Ok(amounts);
    }
    let amounts = compute()?;
    with_memo(state, |memo| {
        memo.whole_tap_amounts.insert(key, Arc::clone(&amounts));
    });
    Ok(amounts)
}

/// What one activation produces, once asked.
pub(super) fn unit(
    state: &MagicState,
    activation: ManaAbilityActivation,
) -> Remembered<Result<ManaProductionQuery, EngineFault>> {
    // A unit records the event that produced it, a cursor: it holds for
    // this epoch alone.
    with_cursor_memo(state, |memo| {
        memo.units
            .get(&activation)
            .map_or(Remembered::Unknown, |unit| Remembered::Known(unit.clone()))
    })
}

pub(super) fn remember_unit(
    state: &MagicState,
    activation: ManaAbilityActivation,
    unit: &Result<ManaProductionQuery, EngineFault>,
) {
    with_cursor_memo(state, |memo| {
        memo.units.insert(activation, unit.clone());
    });
}

/// The static restrictions live on the battlefield, once asked.
pub(super) fn live_static_restrictions(state: &MagicState) -> Option<LiveStaticRestrictions> {
    find(state, |memo| memo.live_static_restrictions.clone())
}

pub(super) fn has_live_static_restriction(
    state: &MagicState,
    restriction: &vizier_content_magic::StaticRestriction,
) -> Option<bool> {
    find(state, |memo| {
        memo.live_static_restrictions
            .as_ref()
            .map(|live| live.iter().any(|row| row.restriction == *restriction))
    })
}

pub(super) fn remember_live_static_restrictions(
    state: &MagicState,
    restrictions: LiveStaticRestrictions,
) {
    with_memo(state, |memo| {
        memo.live_static_restrictions = Some(restrictions);
    });
}

pub(in crate::game) fn activation_trigger_sources(
    state: &MagicState,
    address: FlowAddress,
    scan: impl FnOnce() -> Vec<ObjectId>,
) -> Arc<[ObjectId]> {
    if let Some((_, sources)) = find(state, |memo| memo.activation_trigger_sources.clone())
        .filter(|(cached, _)| *cached == address)
    {
        if crate::state::verifying_memos() {
            crate::state::check_memo("activation trigger sources", &sources.to_vec(), &scan());
        }
        return sources;
    }
    let sources: Arc<[ObjectId]> = scan().into();
    with_memo(state, |memo| {
        memo.activation_trigger_sources = Some((address, Arc::clone(&sources)));
    });
    sources
}

/// The permanents whose static abilities change costs, once asked.
pub(super) fn static_cost_sources(state: &MagicState) -> Option<Vec<ObjectId>> {
    find(state, |memo| memo.static_cost_sources.clone())
}

pub(super) fn remember_static_cost_sources(state: &MagicState, sources: &[ObjectId]) {
    with_memo(state, |memo| {
        memo.static_cost_sources = Some(sources.to_vec());
    });
}

/// The mana abilities a player's permanents offer, once asked.
pub(super) fn structural_abilities(
    state: &MagicState,
    player: PlayerId,
    sacrifice_costs: bool,
    check_count: bool,
) -> Option<ManaOffers> {
    find(state, |memo| {
        memo.structural_abilities
            .get(&(player, sacrifice_costs, check_count))
            .cloned()
    })
}

pub(super) fn remember_structural_abilities(
    state: &MagicState,
    player: PlayerId,
    sacrifice_costs: bool,
    check_count: bool,
    abilities: &ManaOffers,
) {
    with_memo(state, |memo| {
        memo.structural_abilities
            .insert((player, sacrifice_costs, check_count), abilities.clone());
    });
}

/// What a player may spend mana on, once asked.
pub(super) fn spend_permissions(
    state: &MagicState,
    player: PlayerId,
) -> Option<ManaSpendPermissions> {
    find(state, |memo| memo.spend_permissions.get(&player).cloned())
}

pub(super) fn remember_spend_permissions(
    state: &MagicState,
    player: PlayerId,
    permissions: &ManaSpendPermissions,
) {
    with_memo(state, |memo| {
        memo.spend_permissions.insert(player, permissions.clone());
    });
}

/// Whether a question was asked before, and its answer if so.
pub(super) enum Remembered<T> {
    Unknown,
    Known(T),
}

pub(super) fn pool(
    state: &MagicState,
    player: PlayerId,
    key: u64,
) -> Remembered<Option<Vec<ManaUnit>>> {
    // A pool's units record the events that produced them, cursors: it
    // holds for this epoch alone.
    with_cursor_memo(state, |memo| {
        memo.pools
            .get(&(player, key))
            .map_or(Remembered::Unknown, |pool| Remembered::Known(pool.clone()))
    })
}

pub(super) fn remember_pool(
    state: &MagicState,
    player: PlayerId,
    key: u64,
    value: Option<&[ManaUnit]>,
) {
    with_cursor_memo(state, |memo| {
        memo.pools
            .insert((player, key), value.map(<[ManaUnit]>::to_vec));
    });
}
