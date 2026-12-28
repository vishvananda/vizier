use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use vizier_core::{ObjectId, ValidateDomain};

use super::{
    CardComponentId, CardSubstrate, ComponentArrangement, ComponentOwner, FlowAddress, FlowStatus,
    GameInstanceId, MTG_EVENT_CODEC_VERSION, MTG_STATE_CODEC_VERSION, MTG_STATE_HASH_PROFILE,
    MagicState, ObjectLocation, ObjectRole, PlayerRegions, RegionScope, RelationEndpoint,
    Representation, ZoneKind,
};

#[path = "validate_combat.rs"]
mod combat;
#[path = "validate_effects.rs"]
mod effects;
#[path = "validate_knowledge.rs"]
mod knowledge;

pub(super) use combat::*;
pub use effects::validate_duration;
pub(super) use effects::*;
pub(super) use knowledge::*;

impl ValidateDomain for MagicState {
    type Error = StateValidationError;

    fn validate(&self) -> Result<(), Self::Error> {
        #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
        super::profile::record_full_validation();
        let root = self
            .instances
            .get(self.root_game)
            .ok_or(StateValidationError::MissingRoot)?;
        validate_header(self)?;
        self.relations().validate()?;
        self.effects().validate()?;
        self.objects().validate()?;
        self.records().validate()?;
        validate_participants(self, root)?;
        validate_instances(self)?;
        validate_membership(self)?;
        validate_components(self)?;
        super::graph_validation::validate_graph(self)?;
        validate_scheduler(self)?;
        validate_effects_and_relations(self)?;
        if !self
            .validate_characteristic_effect_index()
            .map_err(|_| StateValidationError::InvalidCharacteristicEffectIndex)?
        {
            return Err(StateValidationError::InvalidCharacteristicEffectIndex);
        }
        if !self.validate_conditional_duration_effect_index() {
            return Err(StateValidationError::InvalidConditionalDurationEffectIndex);
        }
        if !self.validate_created_watcher_index() {
            return Err(StateValidationError::InvalidCreatedWatcherIndex);
        }
        validate_last_known_and_records(self)
    }
}

fn validate_header(state: &MagicState) -> Result<(), StateValidationError> {
    let header = &state.header;
    if state.next_trigger.0 == 0
        || header.root_game != state.root_game
        || header.state_codec_version != MTG_STATE_CODEC_VERSION
        || header.event_codec_version != MTG_EVENT_CODEC_VERSION
        || header.state_hash_profile != MTG_STATE_HASH_PROFILE
        || header.rng_algorithm != state.rng.algorithm()
        || !header
            .extension_hashes
            .windows(2)
            .all(|pair| pair[0] < pair[1])
    {
        return Err(StateValidationError::InvalidMatchHeader);
    }
    Ok(())
}

fn validate_participants(
    state: &MagicState,
    root: &super::GameInstanceState,
) -> Result<(), StateValidationError> {
    let mut seats = BTreeSet::new();
    let mut players = BTreeSet::new();
    let mut previous_seat = None;
    for binding in &state.participants.seats {
        if previous_seat.is_some_and(|seat| seat >= binding.seat)
            || !seats.insert(binding.seat)
            || !players.insert(binding.player)
        {
            return Err(StateValidationError::InvalidParticipants);
        }
        previous_seat = Some(binding.seat);
    }
    if players != root.players.keys().copied().collect() {
        return Err(StateValidationError::InvalidParticipants);
    }
    Ok(())
}

fn validate_instances(state: &MagicState) -> Result<(), StateValidationError> {
    for (game_id, game) in state.instances.iter() {
        if game.id != game_id {
            return Err(StateValidationError::IdMismatch("game instance"));
        }
        if !game.commander_history.is_valid(state, game) {
            return Err(StateValidationError::InvalidPlayerState);
        }
        super::initiative::holder_in_game(game)
            .map_err(|_| StateValidationError::InvalidPlayerState)?;
        validate_player_ring(game)?;
        validate_teams_and_authority(game)?;
        validate_player_regions(game)?;
        if game
            .players
            .values()
            .any(|player| player.starting_life.get() <= 0 || !player.opening_hand.is_valid())
        {
            return Err(StateValidationError::InvalidPlayerState);
        }
        validate_knowledge(state, game_id, game)?;
        for (flow_id, flow) in game.flows.iter() {
            if flow.id != flow_id {
                return Err(StateValidationError::IdMismatch("game flow"));
            }
            let stack = game
                .regions
                .get(flow.stack.region)
                .ok_or(StateValidationError::MissingRegion)?;
            if stack.kind != ZoneKind::Stack || stack.scope != RegionScope::Flow(flow_id) {
                return Err(StateValidationError::InvalidStackRegion);
            }
            if !stack.containers.is_empty() {
                return Err(StateValidationError::StackHasContainer);
            }
            if flow.stack.resolving.is_some() != flow.stack.resolving_since.is_some()
                || flow.stack.resolving.is_some() != flow.stack.resolving_draw_floor.is_some()
                || flow.stack.resolving.is_none() && !flow.stack.illegal_slots.is_empty()
                || flow
                    .stack
                    .resolving_since
                    .is_some_and(|start| start > state.next_timestamp)
            {
                return Err(StateValidationError::InvalidStackRegion);
            }
            validate_stack(
                state,
                game_id,
                stack,
                flow.stack.resolving.as_ref(),
                &flow.priority,
            )?;
            validate_combat(state, game_id, game, flow)?;
        }
    }
    Ok(())
}

fn validate_teams_and_authority(
    game: &super::GameInstanceState,
) -> Result<(), StateValidationError> {
    let mut ring = BTreeSet::new();
    for team in &game.team_ring {
        if !game.teams.contains_key(team) || !ring.insert(*team) {
            return Err(StateValidationError::InvalidTeamRing);
        }
    }
    if ring.len() != game.teams.len() {
        return Err(StateValidationError::InvalidTeamRing);
    }
    let mut members = BTreeSet::new();
    for (id, team) in &game.teams {
        let unique = team.members.iter().copied().collect::<BTreeSet<_>>();
        if team.id != *id
            || team
                .starting_shared_life
                .is_some_and(|life| life.get() <= 0)
            || team.starting_shared_life.is_some() != team.shared_life.is_some()
            || unique.len() != team.members.len()
            || unique.is_empty()
            || unique
                .iter()
                .any(|member| !game.players.contains_key(member))
            || unique.iter().any(|member| !members.insert(*member))
        {
            return Err(StateValidationError::InvalidTeam);
        }
    }
    if game.decision_authority.len() != game.players.len()
        || game
            .decision_authority
            .keys()
            .any(|player| !game.players.contains_key(player))
        || game.decision_authority.values().any(|authority| {
            matches!(
                authority,
                super::DecisionAuthority::ControlledBy { player, .. }
                    if !game.players.contains_key(player)
            )
        })
    {
        return Err(StateValidationError::InvalidDecisionAuthority);
    }
    Ok(())
}

fn validate_player_ring(game: &super::GameInstanceState) -> Result<(), StateValidationError> {
    let mut seen = BTreeSet::new();
    for player in &game.player_ring {
        if !game.players.contains_key(player) || !seen.insert(*player) {
            return Err(StateValidationError::InvalidPlayerRing);
        }
    }
    if seen.len() != game.players.len() {
        return Err(StateValidationError::InvalidPlayerRing);
    }
    for (id, player) in &game.players {
        if player.id != *id {
            return Err(StateValidationError::IdMismatch("player"));
        }
    }
    Ok(())
}

fn validate_player_regions(game: &super::GameInstanceState) -> Result<(), StateValidationError> {
    for (player, state) in &game.players {
        for (region, kind) in region_kinds(state.regions) {
            let value = game
                .regions
                .get(region)
                .ok_or(StateValidationError::MissingRegion)?;
            if value.kind != kind || value.scope != RegionScope::Player(*player) {
                return Err(StateValidationError::InvalidPlayerRegion);
            }
        }
    }
    Ok(())
}

fn validate_membership(state: &MagicState) -> Result<(), StateValidationError> {
    let mut seen = BTreeSet::new();
    for (game_id, game) in state.instances.iter() {
        for (region_id, region) in game.regions.iter() {
            if region.id != region_id {
                return Err(StateValidationError::IdMismatch("region"));
            }
            for object in &region.loose_objects {
                check_membership(state, game_id, region_id, None, *object, &mut seen)?;
            }
            for (container_id, container) in region.containers.iter() {
                if container.id != container_id {
                    return Err(StateValidationError::IdMismatch("region container"));
                }
                for object in &container.objects {
                    check_membership(
                        state,
                        game_id,
                        region_id,
                        Some(container_id),
                        *object,
                        &mut seen,
                    )?;
                }
            }
        }
    }
    if seen.len() != state.objects().len() {
        return Err(StateValidationError::OrphanObject);
    }
    Ok(())
}

fn check_membership(
    state: &MagicState,
    game: GameInstanceId,
    region: super::RegionId,
    container: Option<super::RegionContainerId>,
    object_id: ObjectId,
    seen: &mut BTreeSet<ObjectId>,
) -> Result<(), StateValidationError> {
    if !seen.insert(object_id) {
        return Err(StateValidationError::DuplicateMembership);
    }
    let object = state
        .objects()
        .get(object_id)
        .ok_or(StateValidationError::MissingObject)?;
    if object.id != object_id
        || object.game != game
        || object.location != (ObjectLocation { region, container })
    {
        return Err(StateValidationError::LocationMismatch);
    }
    Ok(())
}

fn validate_components(state: &MagicState) -> Result<(), StateValidationError> {
    let mut represented = BTreeMap::<CardComponentId, ObjectId>::new();
    for (object_id, object) in state.objects().iter() {
        validate_object_shape(object)?;
        if let Representation::CardLike(card_like) = &object.representation
            && let CardSubstrate::Components { components, .. } = &card_like.substrate
        {
            for component in components.iter() {
                if state.components.get(*component).is_none()
                    || represented.insert(*component, object_id).is_some()
                {
                    return Err(StateValidationError::InvalidComponentLink);
                }
            }
        }
    }
    for (component_id, component) in state.components.iter() {
        if component.id != component_id
            || component.current_object != represented.get(&component_id).copied()
        {
            return Err(StateValidationError::InvalidComponentLink);
        }
        if let ComponentOwner::Binding(binding) = component.owner {
            let value = state
                .owner_bindings
                .get(binding)
                .ok_or(StateValidationError::MissingOwnerBinding)?;
            if value.retired_at.is_some() {
                return Err(StateValidationError::MissingOwnerBinding);
            }
        }
    }
    for (binding_id, binding) in state.owner_bindings.iter() {
        if binding.id != binding_id || state.instances.record(binding.game).is_none() {
            return Err(StateValidationError::InvalidOwnerBinding);
        }
    }
    Ok(())
}

fn validate_object_shape(object: &super::ObjectState) -> Result<(), StateValidationError> {
    match (&object.representation, &object.role) {
        (Representation::CardLike(card_like), role)
            if matches!(
                role,
                ObjectRole::ZoneCard | ObjectRole::Permanent(_) | ObjectRole::Spell(_)
            ) =>
        {
            validate_card_like(card_like)?;
            if let ObjectRole::Spell(spell) = role {
                validate_stack_choices(&spell.choices)?;
                validate_locked_cost(&spell.cost, &spell.payment)?;
            }
        }
        (Representation::Ability { .. }, ObjectRole::StackAbility(ability)) => {
            validate_stack_choices(&ability.choices)?;
            if ability.choices.empty_modes_selected
                && !matches!(
                    ability.kind,
                    super::StackAbilityKind::Triggered { .. }
                        | super::StackAbilityKind::ReflexiveTriggered { .. }
                )
            {
                return Err(StateValidationError::InvalidTargets);
            }
            if let Some(cost) = &ability.activation_cost {
                validate_locked_cost(cost, &ability.payment)?;
            } else if !ability.payment.payments.is_empty() {
                return Err(StateValidationError::InvalidCost);
            }
        }
        (Representation::InherentAbility(value), ObjectRole::InherentAbility(ability))
            if value == ability => {}
        (
            Representation::Emblem {
                owner,
                source: None,
                ..
            },
            ObjectRole::Emblem { controller },
        ) if owner == controller => {}
        _ => return Err(StateValidationError::InvalidObjectShape),
    }
    Ok(())
}

pub fn validate_card_like<O, C: Copy + Ord, T, E>(
    card_like: &super::CardLikeRepresentation<O, C, T, E>,
) -> Result<(), StateValidationError> {
    if matches!(card_like.substrate, CardSubstrate::Opaque { .. })
        && (card_like.face.face_down.is_none() || card_like.copy.is_some())
    {
        return Err(StateValidationError::InvalidObjectShape);
    }
    if let CardSubstrate::Components {
        components,
        arrangement,
        ..
    } = &card_like.substrate
    {
        let unique = components.iter().copied().collect::<BTreeSet<_>>();
        let valid_arrangement = match arrangement {
            ComponentArrangement::Single { component } => components.as_slice() == [*component],
            ComponentArrangement::Merged { top } => components.len() > 1 && unique.contains(top),
            ComponentArrangement::Melded { .. } => components.len() == 2,
            ComponentArrangement::Mutated { parts, mutations } => {
                let flat = parts
                    .iter()
                    .flat_map(super::CardLikeRepresentation::components)
                    .copied()
                    .collect::<Vec<_>>();
                parts.len() >= 2
                    && *mutations > 0
                    && flat == **components
                    && parts.iter().all(|part| validate_card_like(part).is_ok())
            }
        };
        if (components.is_empty() && !matches!(arrangement, ComponentArrangement::Mutated { .. }))
            || unique.len() != components.len()
            || !valid_arrangement
        {
            return Err(StateValidationError::InvalidComponentArrangement);
        }
    }
    Ok(())
}

pub fn validate_stack_choices(choices: &super::StackChoices) -> Result<(), StateValidationError> {
    if choices.empty_modes_selected
        && (!choices.modes.is_empty()
            || !choices.target_groups.is_empty()
            || !choices.divisions.is_empty())
    {
        return Err(StateValidationError::InvalidTargets);
    }
    if !super::sneak_choices::valid_shape(choices) {
        return Err(StateValidationError::InvalidTargets);
    }
    if choices.replicate_payments().len() > 32
        || choices
            .replicate_payments()
            .values()
            .any(|count| *count == 0 || *count > u32::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS))
    {
        return Err(StateValidationError::InvalidTargets);
    }
    let mut occurrences = BTreeMap::new();
    for group in &choices.target_groups {
        if occurrences
            .insert(group.occurrence, group.targets.len())
            .is_some()
        {
            return Err(StateValidationError::InvalidTargets);
        }
    }
    let mut divided_targets = BTreeSet::new();
    for division in &choices.divisions {
        let Some(target_count) = occurrences.get(&division.occurrence) else {
            return Err(StateValidationError::InvalidTargets);
        };
        if usize::from(division.target_index) >= *target_count
            || division.amount.get() < 0
            || !divided_targets.insert((division.occurrence, division.target_index))
        {
            return Err(StateValidationError::InvalidTargets);
        }
    }
    Ok(())
}

pub fn validate_locked_cost<S, E>(
    cost: &super::LockedCost<S>,
    payment: &super::PaymentRecord<S, E>,
) -> Result<(), StateValidationError> {
    let ids = cost
        .components
        .iter()
        .map(|component| component.id)
        .collect::<BTreeSet<_>>();
    if ids.len() != cost.components.len()
        || cost
            .selected_alternative
            .is_some_and(|selected| !cost.alternatives.iter().any(|item| item.id == selected))
        || payment.payments.iter().any(|entry| {
            !ids.contains(&entry.requirement)
                || entry.amount.get() <= 0
                // A payment carries applied riders alone, which have no
                // condition.
                || entry.riders.iter().any(|rider| {
                    rider.definition().is_none_or(|rider| rider.spell.is_some())
                })
                || !strictly_unique(&entry.riders)
                || entry
                    .restrictions
                    .iter()
                    .any(|restriction| restriction.definition().is_none())
                || !strictly_unique(&entry.restrictions)
        })
    {
        return Err(StateValidationError::InvalidCost);
    }
    Ok(())
}

fn validate_scheduler(state: &MagicState) -> Result<(), StateValidationError> {
    let active = resolve_flow(state, state.scheduler.active)?;
    if matches!(active.status, FlowStatus::SuspendedBySubgame { .. }) {
        return Err(StateValidationError::InvalidScheduledFlow);
    }
    let mut queued = BTreeSet::new();
    let mut previous_ticket = None;
    for address in &state.scheduler.runnable {
        if !queued.insert(*address) {
            return Err(StateValidationError::DuplicateScheduledFlow);
        }
        let flow = resolve_flow(state, *address)?;
        let FlowStatus::Runnable { ticket } = flow.status else {
            return Err(StateValidationError::InvalidScheduledFlow);
        };
        if previous_ticket.is_some_and(|previous| previous >= ticket) {
            return Err(StateValidationError::InvalidSchedulerOrder);
        }
        previous_ticket = Some(ticket);
    }
    for (game_id, game) in state.instances.iter() {
        for (flow_id, flow) in game.flows.iter() {
            let address = FlowAddress {
                game: game_id,
                flow: flow_id,
            };
            let scheduled = queued.contains(&address) || state.scheduler.current == Some(address);
            if matches!(flow.status, FlowStatus::Runnable { .. }) != scheduled {
                return Err(StateValidationError::InvalidScheduledFlow);
            }
        }
    }
    if let Some(current) = state.scheduler.current {
        let flow = resolve_flow(state, current)?;
        if queued.contains(&current) || !matches!(flow.status, FlowStatus::Runnable { .. }) {
            return Err(StateValidationError::DuplicateScheduledFlow);
        }
    }
    let largest_ticket = state
        .instances
        .iter()
        .flat_map(|(_, game)| game.flows.iter())
        .filter_map(|(_, flow)| match flow.status {
            FlowStatus::Runnable { ticket } => Some(ticket),
            _ => None,
        })
        .max()
        .unwrap_or(0);
    if state.scheduler.next_ticket <= largest_ticket {
        return Err(StateValidationError::InvalidSchedulerOrder);
    }
    Ok(())
}

fn resolve_flow(
    state: &MagicState,
    address: FlowAddress,
) -> Result<&super::GameFlowState, StateValidationError> {
    state
        .instances
        .get(address.game)
        .and_then(|game| game.flows.get(address.flow))
        .ok_or(StateValidationError::MissingFlow)
}

fn validate_last_known_and_records(state: &MagicState) -> Result<(), StateValidationError> {
    for (lki_id, lki) in state.last_known.iter() {
        if lki.id != lki_id
            || lki.object.game != lki.game
            || state.instances.record(lki.game).is_none()
            || validate_object_shape(&lki.object).is_err()
        {
            return Err(StateValidationError::InvalidLastKnown);
        }
    }
    super::record_validation::validate_records(state)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateValidationError {
    DuplicateMembership,
    DuplicateScheduledFlow,
    IdMismatch(&'static str),
    InvalidComponentArrangement,
    InvalidComponentLink,
    InvalidCharacteristicEffectIndex,
    InvalidConditionalDurationEffectIndex,
    InvalidCreatedWatcherIndex,
    InvalidCombat,
    InvalidCounterBag,
    InvalidCost,
    InvalidExecution,
    InvalidGameStatus,
    InvalidGameTree,
    InvalidDuration,
    InvalidEffect,
    InvalidKnowledge,
    InvalidRulesHistory,
    InvalidLastKnown,
    InvalidMatchHeader,
    InvalidObjectShape,
    InvalidObjectOwner,
    InvalidObjectReference,
    InvalidObjectZone,
    InvalidOwnerBinding,
    InvalidParticipants,
    InvalidPlayerRegion,
    InvalidPlayerRing,
    InvalidPlayerState,
    InvalidRecordOwner,
    InvalidRecordSchema,
    InvalidRecordValue,
    InvalidRelation,
    InvalidRelationEndpoint,
    InvalidRelationKind,
    InvalidRegion,
    InvalidResolvingObject,
    InvalidScheduledFlow,
    InvalidSchedulerOrder,
    InvalidStackRegion,
    InvalidStackRole,
    InvalidTeam,
    InvalidTeamRing,
    InvalidTargets,
    InvalidTrigger,
    InvalidTypedValue,
    InvalidTurn,
    InvalidPriority,
    InvalidMana,
    InvalidDecisionAuthority,
    LocationMismatch,
    MissingFlow,
    MissingObject,
    MissingOwnerBinding,
    MissingRegion,
    MissingRoot,
    OrphanObject,
    StackHasContainer,
}

impl fmt::Display for StateValidationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "MTG state validation failed: {self:?}")
    }
}

impl std::error::Error for StateValidationError {}
