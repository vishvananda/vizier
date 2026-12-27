use std::collections::{BTreeMap, btree_map::Entry};

use vizier_content_magic::{ColorSet, Layout, ManaColor};
use vizier_core::{ObjectId, PlayerId};
use vizier_magic::state::{
    CardLikeRepresentation, CardSubstrate, CombatStage as EngineCombatStage, EndReason,
    MatchStatus, ObjectRole, PhaseKind, PlayerParticipation, PriorityState, RegionScope, StepKind,
    WinLossDraw, ZoneKind,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use crate::{ComplianceError, ExecutedFixture};
use vizier_magic::MagicEngine;

#[path = "observe_mana.rs"]
mod mana;

#[cfg(test)]
#[path = "observe_tests.rs"]
mod stack_alias_tests;

/// Projects a complete portable observation from the authoritative state.
///
/// # Errors
///
/// Returns an engine-fault error when a live object or player cannot be mapped
/// back to its portable fixture identity, or an ephemeral opaque cost witness
/// reaches this authoritative observation boundary.
pub fn observe(
    executed: &ExecutedFixture,
    input: &proto::ComplianceInput,
) -> Result<proto::ComplianceObservation, ComplianceError> {
    let engine = &executed.fixture.engine;
    let labels = invert_players(&executed.fixture.players);
    let aliases = live_aliases(engine, &executed.lineages);
    let mut state = input
        .state
        .clone()
        .ok_or_else(|| ComplianceError::fault("elaborated input has no state"))?;
    state.objects.retain(|object| {
        aliases
            .get(&object.alias)
            .and_then(|id| engine.state().objects().get(*id))
            .is_some_and(|object| object.game == engine.state().active_game_id())
    });
    for (alias, id) in &aliases {
        if engine.state().active_object(*id).is_none() {
            continue;
        }
        if !state.objects.iter().any(|object| object.alias == *alias) {
            state.objects.push(proto::ObjectDescriptor {
                alias: alias.clone(),
                ..proto::ObjectDescriptor::default()
            });
        }
    }
    let game = engine.state().active_instance();
    let decks = deck_kinds(engine);
    state.mana_pools = mana::pools(engine, &labels, &aliases)?;
    let mut outside_component_ordinal = 1_u32;
    for player in &mut state.players {
        let id = executed
            .fixture
            .players
            .get(&player.player)
            .ok_or_else(|| ComplianceError::fault("portable player disappeared"))?;
        let current = game
            .players
            .get(id)
            .ok_or_else(|| ComplianceError::fault("engine player disappeared"))?;
        player.life = current.life.get();
        let authority = engine.decision_authority_for(*id).unwrap_or(*id);
        label(&labels, authority)?.clone_into(&mut player.decision_authority);
        player.participation = participation(&current.participation).into();
        player.counters = current
            .counters
            .iter()
            .map(|(kind, amount)| proto::Counter {
                kind: counter_name(kind.0),
                amount: amount.get(),
            })
            .collect();
        let turn_usage = player.turn_usage.get_or_insert_default();
        turn_usage.lands_played = current.turn_usage.lands_played.get();
        turn_usage.cards_drawn = current.turn_usage.cards_drawn.get();
        turn_usage.spells_cast = current.turn_usage.spells_cast.get();
        turn_usage.attacks_declared = current.turn_usage.attacks_declared.get();
        player.outside_game = current
            .outside_game
            .iter()
            .map(|_| {
                let alias = format!("outside_component_{outside_component_ordinal}");
                outside_component_ordinal += 1;
                alias
            })
            .collect();
    }
    for object in &mut state.objects {
        let id = aliases
            .get(&object.alias)
            .copied()
            .ok_or_else(|| ComplianceError::fault("portable object disappeared"))?;
        let current = engine
            .state()
            .objects()
            .get(id)
            .ok_or_else(|| ComplianceError::fault("engine object disappeared"))?;
        let region = game
            .regions
            .get(current.location.region)
            .ok_or_else(|| ComplianceError::fault("engine region disappeared"))?;
        object.zone = Some(portable_zone(region.kind, region.scope, &labels, &decks)?);
        object.owner = engine
            .object_owner(id)
            .map(|player| label(&labels, player).map(str::to_owned))
            .transpose()?
            .unwrap_or_default();
        let (role, mut controller, tapped, phased_out, damage) =
            object_fields(&current.role, &labels)?;
        if matches!(current.role, ObjectRole::Permanent(_)) {
            controller = engine
                .current_characteristics(id)
                .map_err(|error| {
                    ComplianceError::fault(format!("derive permanent controller: {error}"))
                })?
                .controller
                .map(|player| label(&labels, player).map(str::to_owned))
                .transpose()?
                .unwrap_or_default();
        }
        object.role = role.into();
        object.controller = controller;
        object.tapped = tapped;
        object.phased_out = phased_out;
        object.damage = damage;
        object.counters = current
            .counters
            .iter()
            .map(|(kind, amount)| proto::Counter {
                kind: counter_name(kind.0),
                amount: amount.get(),
            })
            .collect();
        if let Some(card) = current.representation.card_like() {
            if let Some(face) = object.face.as_mut() {
                face.face_down = card.face.face_down.is_some();
                if let Some(shown) = crate::fixture::face::shown(card, engine.card_pack()) {
                    shown.clone_into(&mut face.face);
                }
            }
            object.definition = Some(match &card.substrate {
                CardSubstrate::Opaque { .. } => {
                    return Err(ComplianceError::fault(
                        "opaque cost witness cannot be observed as an authoritative card",
                    ));
                }
                CardSubstrate::Token { definition, .. } => {
                    let token = engine
                        .card_pack()
                        .catalog()
                        .token(*definition)
                        .ok_or_else(|| ComplianceError::fault("token definition disappeared"))?;
                    let name = engine
                        .card_pack()
                        .catalog()
                        .registries
                        .card_names
                        .get(token.name)
                        .ok_or_else(|| ComplianceError::fault("token name disappeared"))?;
                    proto::DefinitionRef {
                        kind: Some(proto::definition_ref::Kind::PortableKey(format!(
                            "token:{}",
                            name.external_id
                        ))),
                    }
                }
                CardSubstrate::Components { definition, .. }
                | CardSubstrate::Virtual { definition, .. } => proto::DefinitionRef {
                    kind: Some(proto::definition_ref::Kind::OracleName(
                        engine
                            .card_pack()
                            .name_for_definition(*definition)
                            .ok_or_else(|| {
                                ComplianceError::fault("card definition has no canonical name")
                            })?
                            .to_owned(),
                    )),
                },
            });
            object.can_be_commander = match &card.substrate {
                CardSubstrate::Components { definition, .. }
                | CardSubstrate::Virtual { definition, .. } => {
                    engine.card_pack().can_be_commander(*definition)
                }
                CardSubstrate::Token { .. } | CardSubstrate::Opaque { .. } => None,
            };
            object.unlimited_copies = match &card.substrate {
                CardSubstrate::Components { definition, .. }
                | CardSubstrate::Virtual { definition, .. } => {
                    engine.card_pack().allows_unlimited_copies(*definition)
                }
                CardSubstrate::Token { .. } | CardSubstrate::Opaque { .. } => None,
            };
            object.characteristics = observed_characteristics(engine, id)?;
        }
    }
    for zone in &mut state.zones {
        let Some(reference) = &zone.zone else {
            continue;
        };
        let Some(region) = game.regions.iter().find_map(|(_, region)| {
            region_matches(region.kind, region.scope, reference, &labels, &decks).then_some(region)
        }) else {
            zone.objects.clear();
            continue;
        };
        zone.objects = region
            .loose_objects
            .iter()
            .map(|object| {
                aliases
                    .iter()
                    .find_map(|(alias, id)| (*id == *object).then_some(alias.clone()))
                    .ok_or_else(|| ComplianceError::fault("zone object has no alias"))
            })
            .collect::<Result<Vec<_>, ComplianceError>>()?;
        zone.identity_epoch = region.identity_epoch;
    }
    add_flow_state(&mut state, engine, &labels)?;
    state.result = Some(match_result(engine.state().status(), &labels)?);
    state
        .objects
        .sort_by(|left, right| left.alias.cmp(&right.alias));
    Ok(proto::ComplianceObservation {
        schema_version: crate::COMPLIANCE_SCHEMA_VERSION,
        state: Some(state),
        action_outcomes: executed.report.outcomes.clone(),
    })
}

fn counter_name(kind: u32) -> String {
    vizier_content_magic::CounterKind::ALL
        .iter()
        .find(|counter| vizier_magic::counter_kind_id(**counter).0 == kind)
        .map_or_else(
            || format!("counter:{kind}"),
            |counter| counter.source_name().to_owned(),
        )
}

fn observed_characteristics(
    engine: &vizier_magic::MagicEngine,
    object: ObjectId,
) -> Result<Option<proto::CharacteristicsOverride>, ComplianceError> {
    let current = engine
        .current_characteristics(object)
        .map_err(|error| ComplianceError::fault(format!("derive characteristics: {error}")))?;
    let catalog = engine.card_pack().catalog();
    Ok(Some(proto::CharacteristicsOverride {
        name: Some(
            catalog
                .registries
                .card_names
                .get(current.name)
                .ok_or_else(|| ComplianceError::fault("characteristic name disappeared"))?
                .external_id
                .clone(),
        ),
        colors: portable_colors(current.colors),
        supertypes: current
            .type_line
            .supertypes
            .iter()
            .map(|id| {
                catalog
                    .registries
                    .supertypes
                    .get(*id)
                    .map(|entry| entry.external_id.clone())
                    .ok_or_else(|| ComplianceError::fault("characteristic supertype disappeared"))
            })
            .collect::<Result<_, _>>()?,
        card_types: current
            .type_line
            .card_types
            .iter()
            .map(|id| {
                catalog
                    .registries
                    .card_types
                    .get(*id)
                    .map(|entry| entry.external_id.clone())
                    .ok_or_else(|| ComplianceError::fault("characteristic card type disappeared"))
            })
            .collect::<Result<_, _>>()?,
        subtypes: current
            .type_line
            .subtypes
            .iter()
            .map(|id| {
                catalog
                    .registries
                    .subtypes
                    .get(*id)
                    .map(|entry| entry.external_id.clone())
                    .ok_or_else(|| ComplianceError::fault("characteristic subtype disappeared"))
            })
            .collect::<Result<_, _>>()?,
        power: current.power.map(vizier_core::CheckedI64::get),
        toughness: current.toughness.map(vizier_core::CheckedI64::get),
        loyalty: current.loyalty.map(vizier_core::CheckedI64::get),
        defense: current.defense.map(vizier_core::CheckedI64::get),
        ..proto::CharacteristicsOverride::default()
    }))
}

fn portable_colors(colors: ColorSet) -> Vec<i32> {
    [
        (ManaColor::White, proto::Color::White),
        (ManaColor::Blue, proto::Color::Blue),
        (ManaColor::Black, proto::Color::Black),
        (ManaColor::Red, proto::Color::Red),
        (ManaColor::Green, proto::Color::Green),
    ]
    .into_iter()
    .filter_map(|(color, portable)| colors.contains(color).then_some(portable.into()))
    .collect()
}

fn add_flow_state(
    state: &mut proto::StateDescriptor,
    engine: &vizier_magic::MagicEngine,
    labels: &BTreeMap<PlayerId, String>,
) -> Result<(), ComplianceError> {
    let view = crate::fixture_projection::rules_view(engine, engine.players()[0]);
    state.turn = Some(proto::TurnDescriptor {
        number: view.turn.ordinal,
        active_player: view
            .turn
            .active_player
            .map(|player| label(labels, player).map(str::to_owned))
            .transpose()?
            .unwrap_or_default(),
        phase: phase(view.turn.phase).into(),
        step: step(view.turn.step).into(),
        cleanup_iteration: view.turn.cleanup_iteration,
        upcoming_players: view
            .turn
            .upcoming_players
            .iter()
            .map(|player| label(labels, *player).map(str::to_owned))
            .collect::<Result<_, _>>()?,
        ..proto::TurnDescriptor::default()
    });
    state.priority = Some(observed_priority(engine.state(), labels)?);
    state.stack = Some(proto::StackDescriptor {
        objects_bottom_to_top: state
            .zones
            .iter()
            .find(|zone| {
                zone.zone
                    .as_ref()
                    .is_some_and(|zone| zone.kind() == proto::ZoneKind::Stack)
            })
            .map(|zone| zone.objects.clone())
            .unwrap_or_default(),
        ..proto::StackDescriptor::default()
    });
    state.combat = Some(proto::CombatDescriptor {
        present: view.combat.is_some(),
        stage: view
            .combat
            .as_ref()
            .map_or(proto::CombatStage::Unspecified, |combat| {
                combat_stage(combat.stage)
            })
            .into(),
        ..proto::CombatDescriptor::default()
    });
    Ok(())
}

fn observed_priority(
    state: &vizier_magic::state::MagicState,
    labels: &BTreeMap<PlayerId, String>,
) -> Result<proto::PriorityDescriptor, ComplianceError> {
    let context = state
        .active_flow_context()
        .map_err(|_| ComplianceError::fault("observation has no active flow"))?;
    let player_label = |player| label(labels, player).map(str::to_owned);
    Ok(match &context.flow().priority {
        PriorityState::Window {
            holder,
            started_with,
            passed,
            ..
        } => proto::PriorityDescriptor {
            holder: Some(player_label(*holder)?),
            started_with: Some(player_label(*started_with)?),
            passed: passed
                .iter()
                .copied()
                .map(player_label)
                .collect::<Result<_, _>>()?,
            available: true,
        },
        PriorityState::TriggerPlacement { holder } => proto::PriorityDescriptor {
            holder: Some(player_label(*holder)?),
            available: true,
            ..proto::PriorityDescriptor::default()
        },
        PriorityState::Unavailable => proto::PriorityDescriptor::default(),
    })
}

pub(crate) fn live_aliases(
    engine: &vizier_magic::MagicEngine,
    lineages: &BTreeMap<String, vizier_magic::state::ObjectLineageId>,
) -> BTreeMap<String, ObjectId> {
    let mut aliases = lineages
        .iter()
        .filter_map(|(alias, lineage)| {
            engine
                .state()
                .objects()
                .iter()
                .find_map(|(id, object)| (object.provenance.lineage == *lineage).then_some(id))
                .map(|object| (alias.clone(), object))
        })
        .collect::<BTreeMap<_, _>>();
    let mut next_token = 1_u32;
    let mut next_component = 1_u32;
    let mut next_ability = 1_u32;
    let mut next_dungeon = 1_u32;
    let mut next_copy = 1_u32;
    let mut next_conjured = 1_u32;
    for (id, object) in engine.state().objects().iter() {
        if aliases.values().any(|known| *known == id) {
            continue;
        }
        let (prefix, next) = match &object.role {
            ObjectRole::InherentAbility(_) | ObjectRole::StackAbility(_) => {
                ("created_ability", &mut next_ability)
            }
            ObjectRole::Emblem { .. } => continue,
            ObjectRole::ZoneCard | ObjectRole::Permanent(_) | ObjectRole::Spell(_) => {
                match object.representation.card_like() {
                    Some(CardLikeRepresentation {
                        substrate: CardSubstrate::Virtual { definition, .. },
                        ..
                    }) if engine
                        .card_pack()
                        .catalog()
                        .dungeons
                        .contains_key(definition) =>
                    {
                        ("entered_dungeon", &mut next_dungeon)
                    }
                    Some(CardLikeRepresentation {
                        substrate:
                            CardSubstrate::Virtual {
                                kind: vizier_magic::state::VirtualObjectKind::SpellCopy,
                                ..
                            },
                        ..
                    }) if !matches!(object.role, ObjectRole::Permanent(_)) => {
                        ("created_copy", &mut next_copy)
                    }
                    Some(CardLikeRepresentation {
                        substrate:
                            CardSubstrate::Virtual {
                                kind: vizier_magic::state::VirtualObjectKind::Conjured,
                                ..
                            },
                        ..
                    }) => ("created_conjured", &mut next_conjured),
                    Some(_) if object.is_token() => ("created_token", &mut next_token),
                    Some(CardLikeRepresentation {
                        substrate: CardSubstrate::Components { .. },
                        ..
                    }) => ("materialized_component", &mut next_component),
                    _ => continue,
                }
            }
        };
        assign_generated_alias(&mut aliases, id, prefix, next);
    }
    let mut next_emblem = 1_u32;
    for zone in engine.state().active_instance().regions.values() {
        if zone.kind != ZoneKind::Command || zone.scope != RegionScope::Shared {
            continue;
        }
        // A reconstructed root can allocate different arena slots. Preserve
        // the public order of markers that share the same template.
        for &id in &zone.loose_objects {
            if !aliases.values().any(|known| *known == id)
                && engine
                    .state()
                    .active_object(id)
                    .is_some_and(|object| matches!(object.role, ObjectRole::Emblem { .. }))
            {
                assign_generated_alias(&mut aliases, id, "created_emblem", &mut next_emblem);
            }
        }
    }
    aliases
}

fn assign_generated_alias(
    aliases: &mut BTreeMap<String, ObjectId>,
    id: ObjectId,
    prefix: &str,
    next: &mut u32,
) {
    loop {
        let alias = format!("{prefix}_{next}");
        *next += 1;
        if let Entry::Vacant(entry) = aliases.entry(alias) {
            entry.insert(id);
            break;
        }
    }
}

fn object_fields(
    role: &ObjectRole,
    labels: &BTreeMap<PlayerId, String>,
) -> Result<(proto::ObjectRole, String, bool, bool, i64), ComplianceError> {
    match role {
        ObjectRole::ZoneCard => Ok((proto::ObjectRole::ZoneCard, String::new(), false, false, 0)),
        ObjectRole::Permanent(value) => Ok((
            proto::ObjectRole::Permanent,
            label(labels, value.base_controller)?.to_owned(),
            value.tapped,
            value.phased_out,
            value.damage.marked.get(),
        )),
        ObjectRole::Spell(value) => Ok((
            proto::ObjectRole::Spell,
            label(labels, value.controller)?.to_owned(),
            false,
            false,
            0,
        )),
        ObjectRole::InherentAbility(value) => Ok((
            proto::ObjectRole::StackAbility,
            label(labels, value.controller)?.to_owned(),
            false,
            false,
            0,
        )),
        ObjectRole::StackAbility(value) => Ok((
            proto::ObjectRole::StackAbility,
            label(labels, value.controller)?.to_owned(),
            false,
            false,
            0,
        )),
        ObjectRole::Emblem { controller } => Ok((
            proto::ObjectRole::Emblem,
            label(labels, *controller)?.to_owned(),
            false,
            false,
            0,
        )),
    }
}

fn match_result(
    status: &MatchStatus,
    labels: &BTreeMap<PlayerId, String>,
) -> Result<proto::MatchResultDescriptor, ComplianceError> {
    let MatchStatus::Ended {
        outcomes, reason, ..
    } = status
    else {
        return Ok(proto::MatchResultDescriptor::default());
    };
    Ok(proto::MatchResultDescriptor {
        ended: true,
        reason: Some(match_end_reason(*reason)),
        players: outcomes
            .iter()
            .map(|outcome| {
                Ok(proto::PlayerResult {
                    player: label(labels, outcome.player)?.to_owned(),
                    result: player_result(outcome.result).into(),
                })
            })
            .collect::<Result<Vec<_>, ComplianceError>>()?,
    })
}

const fn combat_stage(value: EngineCombatStage) -> proto::CombatStage {
    match value {
        EngineCombatStage::Beginning => proto::CombatStage::Beginning,
        EngineCombatStage::AttackersDeclared => proto::CombatStage::AttackersDeclared,
        EngineCombatStage::BlockersDeclared => proto::CombatStage::BlockersDeclared,
        EngineCombatStage::Damage => proto::CombatStage::Damage,
        EngineCombatStage::Complete => proto::CombatStage::Complete,
    }
}

const fn match_end_reason(value: EndReason) -> proto::MatchEndReason {
    let (kind, rule_tag) = match value {
        EndReason::LifeTotal => (proto::MatchEndReasonKind::LifeTotal, None),
        EndReason::EmptyLibrary => (proto::MatchEndReasonKind::EmptyLibrary, None),
        EndReason::Concession => (proto::MatchEndReasonKind::Concession, None),
        EndReason::Rule(rule) => (proto::MatchEndReasonKind::Rule, Some(rule.0 as u64)),
    };
    proto::MatchEndReason {
        kind: kind as i32,
        rule_tag,
    }
}

const fn player_result(value: WinLossDraw) -> proto::PlayerResultKind {
    match value {
        WinLossDraw::Win => proto::PlayerResultKind::Win,
        WinLossDraw::Loss => proto::PlayerResultKind::Loss,
        WinLossDraw::Draw => proto::PlayerResultKind::Draw,
    }
}

fn portable_zone(
    kind: ZoneKind,
    scope: RegionScope,
    labels: &BTreeMap<PlayerId, String>,
    decks: &BTreeMap<PlayerId, proto::ZoneKind>,
) -> Result<proto::ZoneRef, ComplianceError> {
    let player = match scope {
        RegionScope::Player(player) => Some(label(labels, player)?.to_owned()),
        RegionScope::Shared | RegionScope::Flow(_) => None,
        RegionScope::Team(_) => {
            return Err(ComplianceError::unsupported(
                "team-scoped regions are not in the initial adapter slice",
            ));
        }
    };
    Ok(proto::ZoneRef {
        kind: scoped_zone_kind(kind, scope, decks).into(),
        player,
        team: None,
        extension_key: None,
    })
}

fn region_matches(
    kind: ZoneKind,
    scope: RegionScope,
    reference: &proto::ZoneRef,
    labels: &BTreeMap<PlayerId, String>,
    decks: &BTreeMap<PlayerId, proto::ZoneKind>,
) -> bool {
    if scoped_zone_kind(kind, scope, decks) != reference.kind() {
        return false;
    }
    match scope {
        RegionScope::Player(player) => labels
            .get(&player)
            .is_some_and(|label| Some(label) == reference.player.as_ref()),
        RegionScope::Shared | RegionScope::Flow(_) => reference.player.is_none(),
        RegionScope::Team(_) => false,
    }
}

fn invert_players(players: &BTreeMap<String, PlayerId>) -> BTreeMap<PlayerId, String> {
    players
        .iter()
        .map(|(label, player)| (*player, label.clone()))
        .collect()
}

fn label(labels: &BTreeMap<PlayerId, String>, player: PlayerId) -> Result<&str, ComplianceError> {
    labels
        .get(&player)
        .map(String::as_str)
        .ok_or_else(|| ComplianceError::fault("engine player has no portable label"))
}

const fn participation(value: &PlayerParticipation) -> proto::Participation {
    match value {
        PlayerParticipation::Playing => proto::Participation::Playing,
        PlayerParticipation::Lost { .. } => proto::Participation::Lost,
        PlayerParticipation::Conceded { .. } => proto::Participation::Conceded,
        PlayerParticipation::Left { .. } => proto::Participation::Left,
    }
}

/// The part of the command zone that one player owns is the deck that its
/// cards make it, and else a scheme deck.
fn scoped_zone_kind(
    kind: ZoneKind,
    scope: RegionScope,
    decks: &BTreeMap<PlayerId, proto::ZoneKind>,
) -> proto::ZoneKind {
    match scope {
        RegionScope::Player(player) if kind == ZoneKind::Command => decks
            .get(&player)
            .copied()
            .unwrap_or(proto::ZoneKind::SchemeDeck),
        RegionScope::Player(_)
        | RegionScope::Shared
        | RegionScope::Team(_)
        | RegionScope::Flow(_) => zone_kind(kind),
    }
}

/// The players whose command zone deck holds a plane or an Attraction card.
fn deck_kinds(engine: &MagicEngine) -> BTreeMap<PlayerId, proto::ZoneKind> {
    let catalog = engine.card_pack().catalog();
    let attraction = catalog.registries.subtypes.id_for("Attraction");
    let game = engine.state().active_instance();
    engine
        .state()
        .objects()
        .iter()
        .filter_map(|(_, object)| {
            let region = game.regions.get(object.location.region)?;
            let RegionScope::Player(player) = region.scope else {
                return None;
            };
            let definition = object.representation.card_like()?.card_definition()?;
            let card = catalog.card(definition)?;
            if region.kind != ZoneKind::Command {
                return None;
            }
            if card.layout == Layout::Planar {
                return Some((player, proto::ZoneKind::PlanarDeck));
            }
            let face = catalog.face(card.default_face)?;
            face.type_line
                .subtypes
                .contains(&attraction?)
                .then_some((player, proto::ZoneKind::AttractionDeck))
        })
        .collect()
}

const fn zone_kind(value: ZoneKind) -> proto::ZoneKind {
    match value {
        ZoneKind::Library => proto::ZoneKind::Library,
        ZoneKind::Hand => proto::ZoneKind::Hand,
        ZoneKind::Graveyard => proto::ZoneKind::Graveyard,
        ZoneKind::Battlefield => proto::ZoneKind::Battlefield,
        ZoneKind::Stack => proto::ZoneKind::Stack,
        ZoneKind::Exile => proto::ZoneKind::Exile,
        ZoneKind::Command => proto::ZoneKind::Command,
        ZoneKind::Ante => proto::ZoneKind::Ante,
    }
}

const fn phase(value: PhaseKind) -> proto::Phase {
    match value {
        PhaseKind::Beginning => proto::Phase::Beginning,
        PhaseKind::PrecombatMain => proto::Phase::PrecombatMain,
        PhaseKind::Combat => proto::Phase::Combat,
        PhaseKind::PostcombatMain => proto::Phase::PostcombatMain,
        PhaseKind::Ending => proto::Phase::Ending,
    }
}

const fn step(value: Option<StepKind>) -> proto::Step {
    match value {
        None => proto::Step::None,
        Some(StepKind::Untap) => proto::Step::Untap,
        Some(StepKind::Upkeep) => proto::Step::Upkeep,
        Some(StepKind::Draw) => proto::Step::Draw,
        Some(StepKind::BeginningOfCombat) => proto::Step::BeginningOfCombat,
        Some(StepKind::DeclareAttackers) => proto::Step::DeclareAttackers,
        Some(StepKind::DeclareBlockers) => proto::Step::DeclareBlockers,
        Some(StepKind::FirstStrikeCombatDamage) => proto::Step::FirstStrikeCombatDamage,
        Some(StepKind::CombatDamage) => proto::Step::CombatDamage,
        Some(StepKind::EndOfCombat) => proto::Step::EndOfCombat,
        Some(StepKind::End) => proto::Step::End,
        Some(StepKind::Cleanup) => proto::Step::Cleanup,
    }
}

#[cfg(test)]
mod tests {
    use super::counter_name;
    use crate::{
        build_fixture, compile_fixture_pack, elaborate_input, execute_fixture, observe,
        parse_input, serialize_observation,
    };

    const BOLT: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/foundation/01-life/bolt-damages-player.mtg"
    ));
    const UNSTABLE_MUTATION: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/sets/ARN/unstable-mutation.mtg"
    ));

    #[test]
    fn bolt_observation_serializes_directly_to_facts() {
        super::stack_alias_tests::pending_damage_trigger_has_portable_identity();
        super::stack_alias_tests::generated_ability_aliases_preserve_fixture_aliases();
        let parsed = parse_input(BOLT, "bolt.mtg").expect("parse");
        let pack = crate::CasePackCompiler::for_named_cards(&["Lightning Bolt", "Mountain"])
            .expect("focused compiler")
            .compile_fixture(&parsed)
            .expect("pack");
        let input = elaborate_input(parsed, &pack).expect("elaborate");
        let fixture = build_fixture(&input, pack).expect("fixture");
        let executed = execute_fixture(fixture, &input).expect("execute");
        let observation = observe(&executed, &input).expect("observe");
        let text = serialize_observation(&observation).expect("serialize");

        assert!(text.starts_with("observation = 1;\nlegal;\n"));
        assert!(text.contains("A.life = 17;"));
        assert!(text.contains("$bolt.zone = B.graveyard;"));
        assert!(!text.contains("schemaVersion"));
    }

    #[test]
    fn minus_one_counter_uses_the_public_counter_name() {
        let parsed = parse_input(UNSTABLE_MUTATION, "unstable-mutation.mtg").expect("parse");
        let pack = compile_fixture_pack(&parsed).expect("pack");
        let input = elaborate_input(parsed, &pack).expect("elaborate");
        let fixture = build_fixture(&input, pack).expect("fixture");
        let executed = execute_fixture(fixture, &input).expect("execute");
        let observation = observe(&executed, &input).expect("observe");
        let text = serialize_observation(&observation).expect("serialize");

        assert!(text.contains("$target.counter[\"-1/-1\"] = 1;"));
        assert!(!text.contains("counter:6"));
        assert_eq!(counter_name(30), "tide");
        assert_eq!(counter_name(32), "carrion");
        assert_eq!(counter_name(34), "-0/-2");
        assert_eq!(counter_name(36), "pin");
        assert_eq!(counter_name(46), "verse");
        assert_ne!(counter_name(32), "counter:32");
    }
}
