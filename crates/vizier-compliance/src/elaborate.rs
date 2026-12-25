use std::collections::{BTreeMap, BTreeSet};

use sha2::{Digest, Sha256};
use vizier_core::CheckedI64;
use vizier_magic::state::{Color as EngineColor, ManaRequirement, VariableId};
use vizier_magic::{CardPack, DefinitionId};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use crate::ComplianceError;

pub const RULES_RELEASE: &str = "mcr-2026-08-07";
pub const ORACLE_RELEASE: &str = "oracle-2026-08-22";
pub const COMPLIANCE_LANGUAGE_VERSION: u32 = 3;
pub const DEFAULT_PROFILE_VERSION: u32 = 3;
pub const DEFAULT_PROFILE: &str = "isolated_action_v3";

/// Expands the versioned isolated-action defaults into a complete fixture.
///
/// The operation is idempotent. Every inserted field records its profile or
/// action-completion rule in the interchange message.
///
/// # Errors
///
/// Returns an invalid or unsupported fixture error for release mismatches,
/// unknown definitions, ambiguous completion, or costs without a unique
/// ordinary mana completion.
pub fn elaborate_input(
    input: proto::ComplianceInput,
    pack: &CardPack,
) -> Result<proto::ComplianceInput, ComplianceError> {
    elaborate_input_with_catalog(input, &PackElaborationCatalog(pack))
}

/// The card-specific facts required to complete a fixture independently of an engine.
/// Implementations must refuse cost shapes whose exact ordinary payment ordering
/// cannot be established; returning an unsupported error is not an illegal action.
pub trait ElaborationCatalog {
    /// Validate that a definition is available to this adapter.
    ///
    /// # Errors
    ///
    /// Returns an error if the adapter cannot resolve the definition.
    fn validate_definition(
        &self,
        definition: &proto::DefinitionRef,
        local_names: &BTreeMap<String, String>,
    ) -> Result<(), ComplianceError>;
    /// Resolve the ordered ordinary cost after any supported X choices.
    ///
    /// # Errors
    ///
    /// Returns an error if the adapter cannot resolve the definition or
    /// establish a unique ordinary mana cost.
    fn ordinary_mana_cost(
        &self,
        definition: &proto::DefinitionRef,
        local_names: &BTreeMap<String, String>,
        back: bool,
        variables: &BTreeMap<VariableId, CheckedI64>,
    ) -> Result<Vec<ManaRequirement>, ComplianceError>;
    /// Content-addressed overlay identity, if the adapter has one.
    fn overlay_hash(&self) -> Option<Vec<u8>>;
}

struct PackElaborationCatalog<'a>(&'a CardPack);
impl ElaborationCatalog for PackElaborationCatalog<'_> {
    fn validate_definition(
        &self,
        definition: &proto::DefinitionRef,
        local_names: &BTreeMap<String, String>,
    ) -> Result<(), ComplianceError> {
        resolve_definition(self.0, local_names, definition).map(|_| ())
    }
    fn ordinary_mana_cost(
        &self,
        definition: &proto::DefinitionRef,
        local_names: &BTreeMap<String, String>,
        back: bool,
        variables: &BTreeMap<VariableId, CheckedI64>,
    ) -> Result<Vec<ManaRequirement>, ComplianceError> {
        let id = resolve_definition(self.0, local_names, definition)?;
        (if back {
            self.0
                .locked_cast_back_mana_cost_with_variables(id, variables)
        } else {
            self.0.locked_mana_cost_with_variables(id, variables)
        })
        .ok_or_else(|| {
            ComplianceError::unsupported("cast cost does not have one ordinary mana interpretation")
        })
    }
    fn overlay_hash(&self) -> Option<Vec<u8>> {
        Some(self.0.canonical_hash().0.to_vec())
    }
}

/// Expand the same profile with card facts supplied by the receiving adapter.
///
/// # Errors
/// Returns the same validation errors as [`elaborate_input`] and any catalog refusal.
pub fn elaborate_input_with_catalog(
    mut input: proto::ComplianceInput,
    catalog: &impl ElaborationCatalog,
) -> Result<proto::ComplianceInput, ComplianceError> {
    validate_header(&input)?;
    let first_actor = first_actor(&input)?;
    let labels = collect_players(&input, &first_actor);
    add_source_objects(&mut input, catalog)?;
    complete_declared_mana_sources(&mut input)?;
    let state = input
        .state
        .as_mut()
        .ok_or_else(|| ComplianceError::invalid("input.state is missing"))?;
    complete_players(state, &labels, &mut input.defaults);
    complete_objects(state, &first_actor, &mut input.defaults);
    complete_topology(state, &labels, &mut input.defaults);
    complete_zones(state, &labels, &mut input.defaults);
    complete_turn(state, &first_actor, &mut input.defaults);
    complete_boundaries(state, &first_actor, &mut input.defaults);
    complete_mana(&mut input, catalog)?;
    complete_seed(&mut input);
    input.overlay_hash = catalog.overlay_hash().unwrap_or_default();
    input
        .defaults
        .sort_by(|left, right| left.field.cmp(&right.field));
    input
        .defaults
        .dedup_by(|left, right| left.field == right.field);
    Ok(input)
}

fn complete_declared_mana_sources(
    input: &mut proto::ComplianceInput,
) -> Result<(), ComplianceError> {
    let state = input
        .state
        .as_mut()
        .ok_or_else(|| ComplianceError::invalid("input.state is missing"))?;
    let existing = state
        .objects
        .iter()
        .map(|object| object.alias.as_str())
        .collect::<BTreeSet<_>>();
    let mut sources = Vec::new();
    for (pool_index, pool) in state.mana_pools.iter_mut().enumerate() {
        for (unit_index, unit) in pool.units.iter_mut().enumerate() {
            if unit.source.is_some() {
                continue;
            }
            let alias = format!(
                "fixture_mana_source_{}_{}_{}",
                pool.player,
                pool_index + 1,
                unit_index + 1
            );
            if existing.contains(alias.as_str()) {
                return Err(ComplianceError::invalid(format!(
                    "fixture mana source alias ${alias} is reserved"
                )));
            }
            let definition = declared_mana_source(unit.kind())?;
            unit.source = Some(alias.clone());
            sources.push(proto::ObjectDescriptor {
                alias: alias.clone(),
                definition: Some(oracle_definition(definition)),
                owner: pool.player.clone(),
                controller: pool.player.clone(),
                zone: Some(zone(proto::ZoneKind::Command, None)),
                role: proto::ObjectRole::ZoneCard.into(),
                face: Some(default_face()),
                controlled_since: -1,
                ..proto::ObjectDescriptor::default()
            });
            add_default(
                &mut input.defaults,
                format!("state.mana[{}].units[{}].source", pool.player, unit_index),
                proto::DefaultSource::Profile,
                "synthetic_declared_mana_source",
            );
        }
    }
    state.objects.extend(sources);
    Ok(())
}

fn declared_mana_source(kind: proto::ManaKind) -> Result<&'static str, ComplianceError> {
    match kind {
        proto::ManaKind::White => Ok("Plains"),
        proto::ManaKind::Blue => Ok("Island"),
        proto::ManaKind::Black => Ok("Swamp"),
        proto::ManaKind::Red | proto::ManaKind::Colorless | proto::ManaKind::Snow => Ok("Mountain"),
        proto::ManaKind::Green => Ok("Forest"),
        proto::ManaKind::Generic | proto::ManaKind::Variable | proto::ManaKind::Unspecified => {
            Err(ComplianceError::invalid(
                "declared mana must be white, blue, black, red, green, colorless, or snow",
            ))
        }
    }
}

fn validate_header(input: &proto::ComplianceInput) -> Result<(), ComplianceError> {
    let header = input
        .header
        .as_ref()
        .ok_or_else(|| ComplianceError::invalid("input.header is missing"))?;
    if !matches!(header.language_version, 3 | 5) {
        return Err(ComplianceError::unsupported(format!(
            "unsupported compliance version {}",
            header.language_version
        )));
    }
    if header.language_version == 5 && !input.definitions.is_empty() {
        return Err(ComplianceError::invalid(
            "local card definitions are not allowed in compliance version 5",
        ));
    }
    if let Some(state) = &input.state {
        for player in &state.players {
            if header.language_version == 5
                && (!player.outside_game.is_empty() || player.companion.is_some())
            {
                return Err(ComplianceError::invalid(
                    "version 5 requires Oracle IDs for companion and outside-game cards",
                ));
            }
            if header.language_version == 3
                && (!player.outside_game_definitions.is_empty()
                    || player.companion_definition.is_some())
            {
                return Err(ComplianceError::invalid(
                    "typed companion and outside-game identities require version 5",
                ));
            }
            for definition in player
                .outside_game_definitions
                .iter()
                .chain(player.companion_definition.iter())
            {
                if !matches!(
                    definition.kind.as_ref(),
                    Some(proto::definition_ref::Kind::OracleId(_))
                ) {
                    return Err(ComplianceError::invalid(
                        "companion and outside-game typed identities require Oracle IDs",
                    ));
                }
            }
        }
    }
    if header.rules_release != RULES_RELEASE {
        return Err(ComplianceError::unsupported(format!(
            "unsupported rules release {}",
            header.rules_release
        )));
    }
    if header.oracle_release != ORACLE_RELEASE {
        let message = format!("unsupported Oracle release {}", header.oracle_release);
        return Err(if header.language_version == 5 {
            ComplianceError::invalid(message)
        } else {
            ComplianceError::unsupported(message)
        });
    }
    if header.default_profile != DEFAULT_PROFILE {
        return Err(ComplianceError::unsupported(format!(
            "unsupported default profile {}",
            header.default_profile
        )));
    }
    Ok(())
}

fn first_actor(input: &proto::ComplianceInput) -> Result<String, ComplianceError> {
    input
        .actions
        .iter()
        .find_map(|action| action.actor.clone())
        .ok_or_else(|| ComplianceError::invalid("case has no player game action"))
}

fn collect_players(input: &proto::ComplianceInput, first_actor: &str) -> Vec<String> {
    let mut labels = BTreeSet::new();
    labels.insert("A".to_owned());
    labels.insert("B".to_owned());
    labels.insert(first_actor.to_owned());
    if let Some(state) = &input.state {
        labels.extend(state.players.iter().map(|player| player.player.clone()));
        for object in &state.objects {
            if !object.owner.is_empty() {
                labels.insert(object.owner.clone());
            }
            if !object.controller.is_empty() {
                labels.insert(object.controller.clone());
            }
        }
    }
    for action in &input.actions {
        if let Some(actor) = &action.actor {
            labels.insert(actor.clone());
        }
    }
    labels.into_iter().collect()
}

fn add_source_objects(
    input: &mut proto::ComplianceInput,
    catalog: &impl ElaborationCatalog,
) -> Result<(), ComplianceError> {
    let local_names = local_names(input);
    let state = input
        .state
        .as_mut()
        .ok_or_else(|| ComplianceError::invalid("input.state is missing"))?;
    let aliases = state
        .objects
        .iter()
        .map(|object| object.alias.clone())
        .collect::<BTreeSet<_>>();
    let mut additions = Vec::new();
    for (index, action) in input.actions.iter_mut().enumerate() {
        let Some(proto::action::Kind::Cast(cast)) = action.kind.as_mut() else {
            continue;
        };
        let actor = action
            .actor
            .as_deref()
            .ok_or_else(|| ComplianceError::invalid("cast action has no actor"))?;
        let source = cast
            .source
            .as_mut()
            .and_then(|source| source.kind.as_mut())
            .ok_or_else(|| ComplianceError::invalid("cast action has no source"))?;
        let proto::object_source_ref::Kind::Definition(definition) = source else {
            continue;
        };
        catalog.validate_definition(definition, &local_names)?;
        let alias = cast
            .alias
            .clone()
            .unwrap_or_else(|| format!("action_{}_source", index + 1));
        if aliases.contains(&alias)
            || additions
                .iter()
                .any(|object: &proto::ObjectDescriptor| object.alias == alias)
        {
            return Err(ComplianceError::invalid(format!(
                "source completion would duplicate object alias ${alias}"
            )));
        }
        additions.push(proto::ObjectDescriptor {
            alias: alias.clone(),
            definition: Some(definition.clone()),
            owner: actor.to_owned(),
            controller: actor.to_owned(),
            zone: Some(zone(proto::ZoneKind::Hand, Some(actor))),
            role: proto::ObjectRole::ZoneCard.into(),
            face: Some(default_face()),
            controlled_since: -1,
            ..proto::ObjectDescriptor::default()
        });
        *source = proto::object_source_ref::Kind::Object(alias.clone());
        cast.alias = Some(alias);
        add_default(
            &mut input.defaults,
            format!("actions[{index}].source_object"),
            proto::DefaultSource::ActionCompletion,
            "cast_source_in_hand",
        );
    }
    state.objects.extend(additions);
    Ok(())
}

fn complete_players(
    state: &mut proto::StateDescriptor,
    labels: &[String],
    defaults: &mut Vec<proto::DefaultProvenance>,
) {
    for label in labels {
        let Some(index) = state
            .players
            .iter()
            .position(|player| player.player == *label)
        else {
            state.players.push(proto::PlayerDescriptor {
                player: label.clone(),
                life: 20,
                participation: proto::Participation::Playing.into(),
                decision_authority: label.clone(),
                turn_usage: Some(proto::TurnUsage::default()),
                ..proto::PlayerDescriptor::default()
            });
            add_default(
                defaults,
                format!("state.players[{label}]"),
                proto::DefaultSource::Profile,
                topology_default(labels),
            );
            continue;
        };
        let player = &mut state.players[index];
        if player.life == 0 {
            player.life = 20;
            add_default(
                defaults,
                format!("state.players[{label}].life"),
                proto::DefaultSource::Profile,
                "starting_life_20",
            );
        }
        if player.participation == proto::Participation::Unspecified as i32 {
            player.participation = proto::Participation::Playing.into();
        }
        if player.decision_authority.is_empty() {
            player.decision_authority.clone_from(label);
        }
        player
            .turn_usage
            .get_or_insert_with(proto::TurnUsage::default);
    }
    state
        .players
        .sort_by(|left, right| left.player.cmp(&right.player));
}

fn complete_objects(
    state: &mut proto::StateDescriptor,
    first_actor: &str,
    defaults: &mut Vec<proto::DefaultProvenance>,
) {
    for object in &mut state.objects {
        if object.owner.is_empty() {
            object.owner = if object.controller.is_empty() {
                first_actor.to_owned()
            } else {
                object.controller.clone()
            };
        }
        if object.controller.is_empty() {
            object.controller.clone_from(&object.owner);
        }
        if object.zone.is_none() {
            object.zone = Some(zone(proto::ZoneKind::Library, Some(&object.owner)));
        }
        if object.face.is_none() {
            object.face = Some(default_face());
        }
        if object.role == proto::ObjectRole::ZoneCard as i32
            && object
                .zone
                .as_ref()
                .is_some_and(|zone| zone.kind() == proto::ZoneKind::Battlefield)
        {
            object.role = proto::ObjectRole::Permanent.into();
        }
        add_default(
            defaults,
            format!("state.objects[{}].completed", object.alias),
            proto::DefaultSource::Profile,
            "object_defaults",
        );
    }
    state
        .objects
        .sort_by(|left, right| left.alias.cmp(&right.alias));
}

fn complete_topology(
    state: &mut proto::StateDescriptor,
    labels: &[String],
    defaults: &mut Vec<proto::DefaultProvenance>,
) {
    if state.topology.is_none() {
        state.topology = Some(proto::MatchTopology {
            players: labels.to_vec(),
            turn_order: labels.to_vec(),
            teams: labels.iter().map(|label| format!("team_{label}")).collect(),
        });
        add_default(
            defaults,
            "state.topology",
            proto::DefaultSource::Profile,
            topology_default(labels),
        );
    }
    if state.teams.is_empty() {
        state.teams = labels
            .iter()
            .map(|label| proto::TeamDescriptor {
                team: format!("team_{label}"),
                members: vec![label.clone()],
                participation: proto::Participation::Playing.into(),
                ..proto::TeamDescriptor::default()
            })
            .collect();
    }
}

fn topology_default(labels: &[String]) -> &'static str {
    if labels.len() == 2 {
        "two_player_topology"
    } else {
        "inferred_player_topology"
    }
}

fn complete_zones(
    state: &mut proto::StateDescriptor,
    labels: &[String],
    defaults: &mut Vec<proto::DefaultProvenance>,
) {
    let mut required = Vec::new();
    for label in labels {
        required.push((proto::ZoneKind::Library, Some(label.as_str())));
        required.push((proto::ZoneKind::Hand, Some(label.as_str())));
        required.push((proto::ZoneKind::Graveyard, Some(label.as_str())));
    }
    for kind in [
        proto::ZoneKind::Battlefield,
        proto::ZoneKind::Stack,
        proto::ZoneKind::Exile,
        proto::ZoneKind::Command,
        proto::ZoneKind::Ante,
    ] {
        required.push((kind, None));
    }
    for (kind, player) in required {
        if !state
            .zones
            .iter()
            .any(|value| same_zone(value.zone.as_ref(), kind, player))
        {
            state.zones.push(proto::ZoneDescriptor {
                zone: Some(zone(kind, player)),
                order: zone_order(kind).into(),
                visibility: zone_visibility(kind).into(),
                ..proto::ZoneDescriptor::default()
            });
        }
    }
    for descriptor in &mut state.zones {
        if let Some(reference) = descriptor.zone.as_ref() {
            let kind = reference.kind();
            if descriptor.order == i32::from(proto::ZoneOrder::Unspecified) {
                descriptor.order = zone_order(kind).into();
            }
            if descriptor.visibility == i32::from(proto::Visibility::Unspecified) {
                descriptor.visibility = zone_visibility(kind).into();
            }
        }
        let assigned = state
            .objects
            .iter()
            .filter(|object| object.zone == descriptor.zone)
            .map(|object| object.alias.clone())
            .collect::<Vec<_>>();
        if descriptor.objects.is_empty() {
            descriptor.objects = assigned;
        } else {
            let additions = assigned
                .into_iter()
                .filter(|alias| !descriptor.objects.contains(alias))
                .collect::<Vec<_>>();
            descriptor.objects.extend(additions);
        }
    }
    add_default(
        defaults,
        "state.zones",
        proto::DefaultSource::Profile,
        "standard_zones",
    );
}

fn complete_turn(
    state: &mut proto::StateDescriptor,
    first_actor: &str,
    defaults: &mut Vec<proto::DefaultProvenance>,
) {
    if state.turn.is_none() {
        state.turn = Some(proto::TurnDescriptor {
            number: 1,
            active_player: first_actor.to_owned(),
            phase: proto::Phase::PrecombatMain.into(),
            step: proto::Step::None.into(),
            ..proto::TurnDescriptor::default()
        });
        add_default(
            defaults,
            "state.turn",
            proto::DefaultSource::Profile,
            "first_action_turn",
        );
    }
}

fn complete_boundaries(
    state: &mut proto::StateDescriptor,
    first_actor: &str,
    defaults: &mut Vec<proto::DefaultProvenance>,
) {
    if state.priority.is_none() {
        state.priority = Some(proto::PriorityDescriptor {
            holder: Some(first_actor.to_owned()),
            started_with: Some(first_actor.to_owned()),
            available: true,
            ..proto::PriorityDescriptor::default()
        });
    }
    state
        .stack
        .get_or_insert_with(proto::StackDescriptor::default);
    state
        .combat
        .get_or_insert_with(proto::CombatDescriptor::default);
    state
        .knowledge
        .get_or_insert_with(proto::KnowledgeDescriptor::default);
    state
        .result
        .get_or_insert_with(proto::MatchResultDescriptor::default);
    add_default(
        defaults,
        "state.boundaries",
        proto::DefaultSource::Profile,
        "stable_priority_boundary",
    );
}

fn complete_mana(
    input: &mut proto::ComplianceInput,
    catalog: &impl ElaborationCatalog,
) -> Result<(), ComplianceError> {
    let local_names = local_names(input);
    let mut costs = BTreeMap::<String, Vec<ManaRequirement>>::new();
    for action in &input.actions {
        let Some(actor) = &action.actor else { continue };
        if costs.contains_key(actor)
            || input
                .state
                .as_ref()
                .is_some_and(|state| state.mana_pools.iter().any(|pool| pool.player == *actor))
        {
            continue;
        }
        let Some(proto::action::Kind::Cast(cast)) = &action.kind else {
            continue;
        };
        let alias = cast
            .source
            .as_ref()
            .and_then(|source| source.kind.as_ref())
            .and_then(|kind| match kind {
                proto::object_source_ref::Kind::Object(alias) => Some(alias),
                proto::object_source_ref::Kind::Definition(_) => None,
            });
        if alias.is_some_and(|value| value.ends_with("#prepared")) {
            continue;
        }
        let definition = alias
            .and_then(|alias| {
                input
                    .state
                    .as_ref()?
                    .objects
                    .iter()
                    .find(|object| object.alias == alias.strip_suffix("#back").unwrap_or(alias))
            })
            .and_then(|object| object.definition.as_ref())
            .ok_or_else(|| ComplianceError::invalid("completed cast source has no definition"))?;
        catalog.validate_definition(definition, &local_names)?;
        let variables = cast_variables(cast)?;
        costs.insert(
            actor.clone(),
            catalog.ordinary_mana_cost(
                definition,
                &local_names,
                alias.is_some_and(|alias| alias.ends_with("#back")),
                &variables,
            )?,
        );
    }
    let labels = collect_players(input, &first_actor(input)?);
    let state = input.state.as_mut().expect("validated state");
    for (actor, requirements) in costs {
        if state.mana_pools.iter().any(|pool| pool.player == actor) {
            continue;
        }
        let mut units = Vec::new();
        for (index, requirement) in requirements.into_iter().enumerate() {
            let (kind, amount, land) = default_mana(requirement)?;
            if amount == 0 {
                continue;
            }
            let source = format!("default_mana_source_{actor}_{}", index + 1);
            if !state.objects.iter().any(|object| object.alias == source) {
                state.objects.push(proto::ObjectDescriptor {
                    alias: source.clone(),
                    definition: Some(oracle_definition(land)),
                    owner: actor.clone(),
                    controller: actor.clone(),
                    zone: Some(zone(proto::ZoneKind::Battlefield, None)),
                    role: proto::ObjectRole::Permanent.into(),
                    face: Some(default_face()),
                    tapped: true,
                    controlled_since: -1,
                    ..proto::ObjectDescriptor::default()
                });
                add_default(
                    &mut input.defaults,
                    format!("state.objects[{source}].completed"),
                    proto::DefaultSource::Profile,
                    "object_defaults",
                );
            }
            units.push(proto::ManaUnit {
                kind: kind.into(),
                amount,
                source: Some(source),
                expires: proto::ManaExpiry::Step.into(),
                ..proto::ManaUnit::default()
            });
        }
        state.mana_pools.push(proto::ManaPoolDescriptor {
            player: actor.clone(),
            units,
        });
        add_default(
            &mut input.defaults,
            format!("state.mana[{actor}]"),
            proto::DefaultSource::ActionCompletion,
            "exact_ordinary_cast_mana",
        );
    }
    complete_zones(state, &labels, &mut input.defaults);
    Ok(())
}

fn cast_variables(
    cast: &proto::CastAction,
) -> Result<BTreeMap<VariableId, CheckedI64>, ComplianceError> {
    let Some(choices) = cast.choices.as_ref() else {
        return Ok(BTreeMap::new());
    };
    let mut variables = BTreeMap::new();
    for choice in &choices.variables {
        if !choice.variable.eq_ignore_ascii_case("x") || choice.value < 0 {
            return Err(ComplianceError::invalid(
                "cast variable choices currently support nonnegative X only",
            ));
        }
        if variables
            .insert(VariableId(0), CheckedI64::new(choice.value))
            .is_some()
        {
            return Err(ComplianceError::invalid("cast chooses X more than once"));
        }
    }
    Ok(variables)
}

fn default_mana(
    requirement: ManaRequirement,
) -> Result<(proto::ManaKind, i64, &'static str), ComplianceError> {
    let (kind, amount, land) = match requirement {
        ManaRequirement::Colored(color, amount) | ManaRequirement::Hybrid(color, _, amount) => {
            match color {
                EngineColor::White => (proto::ManaKind::White, amount.get(), "Plains"),
                EngineColor::Blue => (proto::ManaKind::Blue, amount.get(), "Island"),
                EngineColor::Black => (proto::ManaKind::Black, amount.get(), "Swamp"),
                EngineColor::Red => (proto::ManaKind::Red, amount.get(), "Mountain"),
                EngineColor::Green => (proto::ManaKind::Green, amount.get(), "Forest"),
            }
        }
        ManaRequirement::Colorless(amount) => {
            (proto::ManaKind::Colorless, amount.get(), "Mountain")
        }
        ManaRequirement::Generic(amount) => (proto::ManaKind::Colorless, amount.get(), "Mountain"),
        ManaRequirement::Snow(_) => {
            return Err(ComplianceError::unsupported(
                "snow mana completion requires an explicit source",
            ));
        }
    };
    Ok((kind, amount, land))
}

pub(crate) fn resolve_definition(
    pack: &CardPack,
    local_names: &BTreeMap<String, String>,
    definition: &proto::DefinitionRef,
) -> Result<DefinitionId, ComplianceError> {
    if let Some(proto::definition_ref::Kind::OracleId(id)) = definition.kind.as_ref() {
        crate::oracle_identity::validate(id)?;
        return pack.id_for_oracle(id).ok_or_else(|| {
            ComplianceError::unsupported(format!("Oracle card {id} is unavailable in this adapter"))
        });
    }
    let name = match definition.kind.as_ref() {
        Some(proto::definition_ref::Kind::OracleId(_)) => unreachable!(),
        Some(proto::definition_ref::Kind::OracleName(name)) => name,
        Some(proto::definition_ref::Kind::LocalAlias(alias)) => {
            local_names.get(alias).ok_or_else(|| {
                ComplianceError::invalid(format!("unknown local definition @{alias}"))
            })?
        }
        Some(proto::definition_ref::Kind::PortableKey(key)) => {
            return Err(ComplianceError::unsupported(format!(
                "portable definition key {key} is unavailable"
            )));
        }
        None => return Err(ComplianceError::invalid("definition reference has no kind")),
    };
    pack.id_for_name(name)
        .ok_or_else(|| ComplianceError::invalid(format!("unknown canonical card name {name:?}")))
}

fn local_names(input: &proto::ComplianceInput) -> BTreeMap<String, String> {
    input
        .definitions
        .iter()
        .filter_map(|definition| match &definition.kind {
            Some(proto::local_definition::Kind::Card(card)) => {
                Some((definition.alias.clone(), card.name.clone()))
            }
            _ => None,
        })
        .collect()
}

fn complete_seed(input: &mut proto::ComplianceInput) {
    let Some(header) = input.header.as_mut() else {
        return;
    };
    if header.seed.is_none() {
        let digest = Sha256::digest(header.case_id.as_bytes());
        header.seed = Some(u64::from_le_bytes(
            digest[..8].try_into().expect("eight bytes"),
        ));
        add_default(
            &mut input.defaults,
            "header.seed",
            proto::DefaultSource::Profile,
            "case_id_sha256_seed",
        );
    }
}

fn add_default(
    defaults: &mut Vec<proto::DefaultProvenance>,
    field: impl Into<String>,
    source: proto::DefaultSource,
    rule: &str,
) {
    let field = field.into();
    if !defaults.iter().any(|value| value.field == field) {
        defaults.push(proto::DefaultProvenance {
            field,
            source: source.into(),
            rule: rule.to_owned(),
        });
    }
}

fn zone(kind: proto::ZoneKind, player: Option<&str>) -> proto::ZoneRef {
    proto::ZoneRef {
        kind: kind.into(),
        player: player.map(str::to_owned),
        team: None,
        extension_key: None,
    }
}

fn same_zone(value: Option<&proto::ZoneRef>, kind: proto::ZoneKind, player: Option<&str>) -> bool {
    value.is_some_and(|value| value.kind() == kind && value.player.as_deref() == player)
}

fn default_face() -> proto::FaceDescriptor {
    proto::FaceDescriptor {
        face: "front".to_owned(),
        orientation: "normal".to_owned(),
        ..proto::FaceDescriptor::default()
    }
}

fn oracle_definition(name: &str) -> proto::DefinitionRef {
    proto::DefinitionRef {
        kind: Some(proto::definition_ref::Kind::OracleName(name.to_owned())),
    }
}

const fn zone_order(kind: proto::ZoneKind) -> proto::ZoneOrder {
    match kind {
        proto::ZoneKind::Library
        | proto::ZoneKind::Graveyard
        | proto::ZoneKind::Stack
        | proto::ZoneKind::SchemeDeck
        | proto::ZoneKind::PlanarDeck
        | proto::ZoneKind::AttractionDeck => proto::ZoneOrder::BottomToTop,
        _ => proto::ZoneOrder::Unordered,
    }
}

const fn zone_visibility(kind: proto::ZoneKind) -> proto::Visibility {
    match kind {
        proto::ZoneKind::Library
        | proto::ZoneKind::SchemeDeck
        | proto::ZoneKind::PlanarDeck
        | proto::ZoneKind::AttractionDeck => proto::Visibility::Hidden,
        proto::ZoneKind::Hand => proto::Visibility::OwnerOnly,
        _ => proto::Visibility::Public,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::{elaborate_input, proto};
    use crate::{compile_case_pack, parse_input};

    const BOLT: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/foundation/01-life/bolt-damages-player.mtg"
    ));
    const AURA: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/foundation/05-effects/aura-fizzles-after-target-leaves.mtg"
    ));

    #[test]
    fn bolt_defaults_are_complete_and_idempotent() {
        let parsed = parse_input(BOLT, "bolt.mtg").expect("parse");
        let pack = compile_case_pack(&parsed.definitions).expect("pack");
        let once = elaborate_input(parsed, &pack).expect("elaborate");
        let twice = elaborate_input(once.clone(), &pack).expect("elaborate twice");

        assert_eq!(once, twice);
        assert_eq!(once.state.as_ref().expect("state").players.len(), 2);
        assert!(
            once.state
                .as_ref()
                .expect("state")
                .mana_pools
                .iter()
                .any(|pool| pool.player == "B")
        );
        assert!(
            once.defaults
                .iter()
                .any(|default| default.rule == "cast_source_in_hand")
        );
    }

    #[test]
    fn declared_mana_shorthand_gets_stable_provenance_sources() {
        let parsed = parse_input(AURA, "aura.mtg").expect("parse");
        let pack = crate::CasePackCompiler::for_named_cards(&[
            "Holy Strength",
            "Dwarven Trader",
            "Lightning Bolt",
        ])
        .expect("compiler")
        .compile_fixture(&parsed)
        .expect("pack");
        let once = elaborate_input(parsed, &pack).expect("elaborate");
        let twice = elaborate_input(once.clone(), &pack).expect("elaborate twice");
        let state = once.state.as_ref().expect("state");
        let sources = state
            .mana_pools
            .iter()
            .flat_map(|pool| &pool.units)
            .map(|unit| {
                assert_eq!(unit.expires(), proto::ManaExpiry::Step);
                unit.source.as_deref().expect("declared mana source")
            })
            .collect::<BTreeSet<_>>();

        assert_eq!(once, twice);
        assert_eq!(sources.len(), 2);
        for source in sources {
            let object = state
                .objects
                .iter()
                .find(|object| object.alias == source)
                .expect("source object");
            assert_eq!(
                object.zone.as_ref().expect("zone").kind(),
                proto::ZoneKind::Command
            );
            assert_eq!(object.role(), proto::ObjectRole::ZoneCard);
        }
        assert!(
            once.defaults
                .iter()
                .any(|default| default.rule == "synthetic_declared_mana_source")
        );
    }
}
