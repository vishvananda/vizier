use std::collections::BTreeSet;
use std::fmt::Write as _;

use vizier_protocol::vizier::test::compliance::v1 as proto;

use crate::{COMPLIANCE_SCHEMA_VERSION, ComplianceError};

pub const OBSERVATION_LANGUAGE_VERSION: u32 = 1;

/// Serializes a complete portable observation directly as typed facts.
///
/// # Errors
///
/// Returns an engine fault when the in-memory observation is incomplete or
/// contains state outside the version-1 fact registry.
pub fn serialize_observation(
    observation: &proto::ComplianceObservation,
) -> Result<String, ComplianceError> {
    if observation.schema_version != COMPLIANCE_SCHEMA_VERSION {
        return Err(fault("observation schema version is not 1"));
    }
    let state = observation
        .state
        .as_ref()
        .ok_or_else(|| fault("observation has no state"))?;
    reject_unrepresented_state(state)?;

    let mut output = format!("observation = {OBSERVATION_LANGUAGE_VERSION};\nlegal;\n\n");
    render_topology(&mut output, state)?;
    render_players(&mut output, state)?;
    render_teams(&mut output, state)?;
    render_zones(&mut output, state)?;
    render_objects(&mut output, state)?;
    render_mana(&mut output, state)?;
    render_flow(&mut output, state)?;
    render_result(&mut output, state)?;
    render_actions(&mut output, &observation.action_outcomes)?;
    Ok(output)
}

fn render_topology(
    output: &mut String,
    state: &proto::StateDescriptor,
) -> Result<(), ComplianceError> {
    let topology = state
        .topology
        .as_ref()
        .ok_or_else(|| fault("observation has no topology"))?;
    line(output, "topology.players", &player_list(&topology.players)?)?;
    line(
        output,
        "topology.turn_order",
        &player_list(&topology.turn_order)?,
    )?;
    line(output, "topology.teams", &string_list(&topology.teams)?)?;
    output.push('\n');
    Ok(())
}

fn render_players(
    output: &mut String,
    state: &proto::StateDescriptor,
) -> Result<(), ComplianceError> {
    for player in &state.players {
        let label = player_label(&player.player)?;
        line(output, &format!("{label}.life"), &player.life.to_string())?;
        line(
            output,
            &format!("{label}.participation"),
            participation(player.participation)?,
        )?;
        line(
            output,
            &format!("{label}.decision_authority"),
            player_label(&player.decision_authority)?,
        )?;
        line(
            output,
            &format!("{label}.outside_game"),
            &object_list(&player.outside_game)?,
        )?;
        let usage = player.turn_usage.unwrap_or_default();
        for (field, value) in [
            ("lands_played", usage.lands_played),
            ("cards_drawn", usage.cards_drawn),
            ("spells_cast", usage.spells_cast),
            ("attacks_declared", usage.attacks_declared),
        ] {
            line(output, &format!("{label}.{field}"), &value.to_string())?;
        }
        for counter in &player.counters {
            line(
                output,
                &format!("{label}.counter[{}]", quote(&counter.kind)?),
                &counter.amount.to_string(),
            )?;
        }
        output.push('\n');
    }
    Ok(())
}

fn render_teams(
    output: &mut String,
    state: &proto::StateDescriptor,
) -> Result<(), ComplianceError> {
    for team in &state.teams {
        let root = format!("team[{}]", quote(&team.team)?);
        line(
            output,
            &format!("{root}.members"),
            &player_set(&team.members)?,
        )?;
        if let Some(life) = team.shared_life {
            line(output, &format!("{root}.shared_life"), &life.to_string())?;
        }
        line(
            output,
            &format!("{root}.participation"),
            participation(team.participation)?,
        )?;
        output.push('\n');
    }
    Ok(())
}

fn render_zones(
    output: &mut String,
    state: &proto::StateDescriptor,
) -> Result<(), ComplianceError> {
    for zone in &state.zones {
        let root = zone_path(
            zone.zone
                .as_ref()
                .ok_or_else(|| fault("zone has no reference"))?,
        )?;
        line(output, &format!("{root}.order"), zone_order(zone.order)?)?;
        line(
            output,
            &format!("{root}.visibility"),
            visibility(zone.visibility)?,
        )?;
        let ordered = matches!(
            proto::ZoneOrder::try_from(zone.order),
            Ok(proto::ZoneOrder::BottomToTop | proto::ZoneOrder::TopToBottom)
        );
        if root == "stack" {
            let flow_stack = state
                .stack
                .as_ref()
                .ok_or_else(|| fault("observation has no stack"))?;
            if zone.objects != flow_stack.objects_bottom_to_top {
                return Err(fault("zone and flow stack objects disagree"));
            }
        } else {
            let objects = if ordered {
                object_list(&zone.objects)?
            } else {
                object_set(&zone.objects)?
            };
            line(output, &format!("{root}.objects"), &objects)?;
        }
        line(
            output,
            &format!("{root}.identity_epoch"),
            &zone.identity_epoch.to_string(),
        )?;
        output.push('\n');
    }
    Ok(())
}

fn render_objects(
    output: &mut String,
    state: &proto::StateDescriptor,
) -> Result<(), ComplianceError> {
    for object in &state.objects {
        let root = alias_path(&object.alias)?;
        if let Some(definition) = &object.definition {
            line(
                output,
                &format!("{root}.definition"),
                &quote(&definition_name(definition)?)?,
            )?;
        }
        line(
            output,
            &format!("{root}.owner"),
            player_label(&object.owner)?,
        )?;
        if !object.controller.is_empty() {
            line(
                output,
                &format!("{root}.controller"),
                player_label(&object.controller)?,
            )?;
        }
        line(
            output,
            &format!("{root}.zone"),
            &zone_path(
                object
                    .zone
                    .as_ref()
                    .ok_or_else(|| fault("object has no zone"))?,
            )?,
        )?;
        line(output, &format!("{root}.role"), object_role(object.role)?)?;
        if let Some(face) = &object.face {
            line(output, &format!("{root}.face"), &quote(&face.face)?)?;
            line(
                output,
                &format!("{root}.face_down"),
                boolean(face.face_down),
            )?;
            line(
                output,
                &format!("{root}.orientation"),
                &quote(&face.orientation)?,
            )?;
        }
        line(output, &format!("{root}.tapped"), boolean(object.tapped))?;
        line(
            output,
            &format!("{root}.phased_out"),
            boolean(object.phased_out),
        )?;
        line(
            output,
            &format!("{root}.controlled_since"),
            &object.controlled_since.to_string(),
        )?;
        line(
            output,
            &format!("{root}.damage"),
            &object.damage.to_string(),
        )?;
        if let Some(source) = &object.copy_source {
            line(output, &format!("{root}.copy_source"), &alias_path(source)?)?;
        }
        if !object.cast_method.is_empty() {
            line(
                output,
                &format!("{root}.cast_method"),
                &quote(&object.cast_method)?,
            )?;
        }
        line(
            output,
            &format!("{root}.components"),
            &object_set(&object.components)?,
        )?;
        if !object.component_arrangement.is_empty() {
            line(
                output,
                &format!("{root}.component_arrangement"),
                &quote(&object.component_arrangement)?,
            )?;
        }
        for counter in &object.counters {
            line(
                output,
                &format!("{root}.counter[{}]", quote(&counter.kind)?),
                &counter.amount.to_string(),
            )?;
        }
        if let Some(characteristics) = &object.characteristics {
            render_characteristics(output, &root, characteristics)?;
        }
        if let Some(unlimited) = object.unlimited_copies {
            line(
                output,
                &format!("{root}.unlimited_copies"),
                boolean(unlimited),
            )?;
        }
        if let Some(eligible) = object.can_be_commander {
            line(
                output,
                &format!("{root}.can_be_commander"),
                boolean(eligible),
            )?;
        }
        output.push('\n');
    }
    Ok(())
}

fn render_characteristics(
    output: &mut String,
    root: &str,
    value: &proto::CharacteristicsOverride,
) -> Result<(), ComplianceError> {
    if let Some(name) = &value.name {
        line(output, &format!("{root}.name"), &quote(name)?)?;
    }
    let colors = value
        .colors
        .iter()
        .map(|value| color(*value))
        .collect::<Result<Vec<_>, _>>()?;
    line(output, &format!("{root}.colors"), &word_set(&colors))?;
    line(
        output,
        &format!("{root}.supertypes"),
        &string_set(&value.supertypes)?,
    )?;
    line(
        output,
        &format!("{root}.card_types"),
        &string_set(&value.card_types)?,
    )?;
    line(
        output,
        &format!("{root}.subtypes"),
        &string_set(&value.subtypes)?,
    )?;
    for (field, number) in [
        ("power", value.power),
        ("toughness", value.toughness),
        ("loyalty", value.loyalty),
        ("defense", value.defense),
    ] {
        if let Some(number) = number {
            line(output, &format!("{root}.{field}"), &number.to_string())?;
        }
    }
    Ok(())
}

fn render_mana(output: &mut String, state: &proto::StateDescriptor) -> Result<(), ComplianceError> {
    for pool in &state.mana_pools {
        let player = player_label(&pool.player)?;
        for (index, unit) in pool.units.iter().enumerate() {
            let root = format!("{player}.mana[{index}]");
            line(output, &format!("{root}.kind"), mana_kind(unit.kind)?)?;
            line(output, &format!("{root}.amount"), &unit.amount.to_string())?;
            if let Some(source) = &unit.source {
                line(output, &format!("{root}.source"), &alias_path(source)?)?;
            }
            line(output, &format!("{root}.snow"), boolean(unit.snow))?;
            line(
                output,
                &format!("{root}.restrictions"),
                &string_set(&unit.restrictions)?,
            )?;
            line(
                output,
                &format!("{root}.riders"),
                &string_set(&unit.riders)?,
            )?;
            line(
                output,
                &format!("{root}.expires"),
                mana_expiry(unit.expires)?,
            )?;
        }
    }
    output.push('\n');
    Ok(())
}

fn render_flow(output: &mut String, state: &proto::StateDescriptor) -> Result<(), ComplianceError> {
    let turn = state
        .turn
        .as_ref()
        .ok_or_else(|| fault("observation has no turn"))?;
    line(output, "turn.number", &turn.number.to_string())?;
    if !turn.active_player.is_empty() {
        line(
            output,
            "turn.active_player",
            player_label(&turn.active_player)?,
        )?;
    }
    line(output, "turn.phase", phase(turn.phase)?)?;
    line(output, "turn.step", step(turn.step)?)?;
    line(
        output,
        "turn.cleanup_iteration",
        &turn.cleanup_iteration.to_string(),
    )?;
    line(
        output,
        "turn.upcoming_players",
        &player_list(&turn.upcoming_players)?,
    )?;

    let priority = state
        .priority
        .as_ref()
        .ok_or_else(|| fault("observation has no priority"))?;
    if let Some(holder) = &priority.holder {
        line(output, "priority.holder", player_label(holder)?)?;
    }
    if let Some(started) = &priority.started_with {
        line(output, "priority.started_with", player_label(started)?)?;
    }
    line(output, "priority.passed", &player_list(&priority.passed)?)?;
    line(output, "priority.available", boolean(priority.available))?;

    let stack = state
        .stack
        .as_ref()
        .ok_or_else(|| fault("observation has no stack"))?;
    line(
        output,
        "stack.objects",
        &object_list(&stack.objects_bottom_to_top)?,
    )?;
    if let Some(resolving) = &stack.resolving {
        line(output, "stack.resolving", &alias_path(resolving)?)?;
    }
    line(
        output,
        "stack.pending_triggers",
        &object_list(&stack.pending_triggers)?,
    )?;

    let combat = state
        .combat
        .as_ref()
        .ok_or_else(|| fault("observation has no combat"))?;
    line(output, "combat.present", boolean(combat.present))?;
    if combat.stage != proto::CombatStage::Unspecified as i32 {
        line(output, "combat.stage", combat_stage(combat.stage)?)?;
    }
    line(
        output,
        "combat.attacking_players",
        &player_set(&combat.attacking_players)?,
    )?;
    line(
        output,
        "combat.defending_players",
        &player_set(&combat.defending_players)?,
    )?;
    output.push('\n');
    Ok(())
}

fn render_result(
    output: &mut String,
    state: &proto::StateDescriptor,
) -> Result<(), ComplianceError> {
    let result = state
        .result
        .as_ref()
        .ok_or_else(|| fault("observation has no result"))?;
    line(output, "result.ended", boolean(result.ended))?;
    if let Some(reason) = &result.reason {
        let value = match proto::MatchEndReasonKind::try_from(reason.kind) {
            Ok(proto::MatchEndReasonKind::LifeTotal) => "life_total".to_owned(),
            Ok(proto::MatchEndReasonKind::EmptyLibrary) => "empty_library".to_owned(),
            Ok(proto::MatchEndReasonKind::Concession) => "concession".to_owned(),
            Ok(proto::MatchEndReasonKind::Rule) => format!(
                "rule({})",
                reason
                    .rule_tag
                    .ok_or_else(|| fault("rule result omitted rule tag"))?
            ),
            _ => return Err(fault("result has an unspecified end reason")),
        };
        line(output, "result.reason", &value)?;
    }
    for player in &result.players {
        line(
            output,
            &format!("result.{}", player_label(&player.player)?),
            player_result(player.result)?,
        )?;
    }
    output.push('\n');
    Ok(())
}

fn render_actions(
    output: &mut String,
    outcomes: &[proto::ActionOutcome],
) -> Result<(), ComplianceError> {
    let mut seen = BTreeSet::new();
    for outcome in outcomes {
        if !seen.insert(outcome.action_index) {
            return Err(fault("observation repeats an action outcome"));
        }
        let root = format!("action[{}]", outcome.action_index);
        line(
            output,
            &format!("{root}.result"),
            action_result(outcome.result)?,
        )?;
        if let Some(reason) = &outcome.reason {
            line(output, &format!("{root}.reason"), &quote(reason)?)?;
        }
    }
    Ok(())
}

fn reject_unrepresented_state(state: &proto::StateDescriptor) -> Result<(), ComplianceError> {
    if state
        .players
        .iter()
        .any(|value| !value.designations.is_empty())
        || state.teams.iter().any(|value| !value.counters.is_empty())
        || state.zones.iter().any(|value| !value.containers.is_empty())
        || state
            .objects
            .iter()
            .any(|value| value.choices.is_some() || value.cost.is_some() || value.payment.is_some())
        || state.objects.iter().any(|value| {
            value
                .characteristics
                .as_ref()
                .is_some_and(|characteristics| !characteristics.abilities.is_empty())
        })
        || state
            .turn
            .as_ref()
            .is_some_and(|value| !value.skipped.is_empty())
        || state.combat.as_ref().is_some_and(|value| {
            !value.attackers.is_empty()
                || !value.blockers.is_empty()
                || value.damage_step != proto::DamageStepKind::Unspecified as i32
        })
        || !state.effects.is_empty()
        || !state.relations.is_empty()
        || state
            .knowledge
            .as_ref()
            .is_some_and(|value| !value.grants.is_empty() || !value.last_known.is_empty())
        || !state.decisions.is_empty()
        || !state.extensions.is_empty()
    {
        return Err(fault(
            "observation contains facts outside observation language version 1",
        ));
    }
    Ok(())
}

fn line(output: &mut String, path: &str, value: &str) -> Result<(), ComplianceError> {
    writeln!(output, "{path} = {value};").map_err(|error| fault(format!("format fact: {error}")))
}

fn quote(value: &str) -> Result<String, ComplianceError> {
    serde_json::to_string(value).map_err(|error| fault(format!("quote fact string: {error}")))
}

fn identifier(value: &str) -> bool {
    let mut characters = value.chars();
    characters
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && characters.all(|character| character.is_ascii_alphanumeric() || character == '_')
}

fn player_label(value: &str) -> Result<&str, ComplianceError> {
    if identifier(value) && value.starts_with(|character: char| character.is_ascii_uppercase()) {
        Ok(value)
    } else {
        Err(fault(format!("invalid player label {value:?}")))
    }
}

fn alias_path(value: &str) -> Result<String, ComplianceError> {
    if identifier(value) {
        Ok(format!("${value}"))
    } else {
        Err(fault(format!("invalid object alias {value:?}")))
    }
}

fn word_list(values: &[&str]) -> String {
    format!("[{}]", values.join(", "))
}

fn word_set(values: &[&str]) -> String {
    let mut values = values.to_vec();
    values.sort_unstable();
    word_list(&values)
}

fn player_list(values: &[String]) -> Result<String, ComplianceError> {
    values
        .iter()
        .map(|value| player_label(value))
        .collect::<Result<Vec<_>, _>>()
        .map(|values| word_list(&values))
}

fn player_set(values: &[String]) -> Result<String, ComplianceError> {
    let mut values = values.to_vec();
    values.sort();
    player_list(&values)
}

fn string_list(values: &[String]) -> Result<String, ComplianceError> {
    values
        .iter()
        .map(|value| quote(value))
        .collect::<Result<Vec<_>, _>>()
        .map(|values| format!("[{}]", values.join(", ")))
}

fn string_set(values: &[String]) -> Result<String, ComplianceError> {
    let mut values = values.to_vec();
    values.sort();
    string_list(&values)
}

fn object_list(values: &[String]) -> Result<String, ComplianceError> {
    values
        .iter()
        .map(|value| alias_path(value))
        .collect::<Result<Vec<_>, _>>()
        .map(|values| format!("[{}]", values.join(", ")))
}

fn object_set(values: &[String]) -> Result<String, ComplianceError> {
    let mut values = values.to_vec();
    values.sort();
    object_list(&values)
}

fn definition_name(value: &proto::DefinitionRef) -> Result<String, ComplianceError> {
    use proto::definition_ref::Kind;
    match value.kind.as_ref() {
        Some(Kind::OracleName(value)) => Ok(value.clone()),
        Some(Kind::OracleId(value)) => Ok(format!("oracle:{value}")),
        Some(Kind::LocalAlias(value)) => Ok(format!("@{value}")),
        Some(Kind::PortableKey(value)) => Ok(format!("portable:{value}")),
        None => Err(fault("object definition has no identity")),
    }
}

fn zone_path(value: &proto::ZoneRef) -> Result<String, ComplianceError> {
    let name = match proto::ZoneKind::try_from(value.kind) {
        Ok(proto::ZoneKind::Library) => "library",
        Ok(proto::ZoneKind::Hand) => "hand",
        Ok(proto::ZoneKind::Battlefield) => "battlefield",
        Ok(proto::ZoneKind::Graveyard) => "graveyard",
        Ok(proto::ZoneKind::Stack) => "stack",
        Ok(proto::ZoneKind::Exile) => "exile",
        Ok(proto::ZoneKind::Command) => "command",
        Ok(proto::ZoneKind::SchemeDeck) => "scheme_deck",
        Ok(proto::ZoneKind::PlanarDeck) => "planar_deck",
        Ok(proto::ZoneKind::AttractionDeck) => "attraction_deck",
        Ok(proto::ZoneKind::Ante) => "ante",
        _ => return Err(fault("unsupported zone reference")),
    };
    if matches!(
        name,
        "library" | "hand" | "graveyard" | "scheme_deck" | "planar_deck" | "attraction_deck"
    ) {
        let player = value
            .player
            .as_deref()
            .ok_or_else(|| fault("player-scoped zone omitted player"))?;
        Ok(format!("{}.{name}", player_label(player)?))
    } else if value.player.is_none() && value.team.is_none() && value.extension_key.is_none() {
        Ok(name.to_owned())
    } else {
        Err(fault("shared zone carries an unsupported scope"))
    }
}

fn boolean(value: bool) -> &'static str {
    if value { "true" } else { "false" }
}

macro_rules! enum_name {
    ($function:ident, $type:ty, {$($variant:ident => $name:literal),+ $(,)?}) => {
        fn $function(value: i32) -> Result<&'static str, ComplianceError> {
            match <$type>::try_from(value) {
                $(Ok(<$type>::$variant) => Ok($name),)+
                _ => Err(fault(concat!("unsupported ", stringify!($function), " value"))),
            }
        }
    };
}

enum_name!(participation, proto::Participation, {
    Playing => "playing", Lost => "lost", Conceded => "conceded", Left => "left"
});
enum_name!(object_role, proto::ObjectRole, {
    ZoneCard => "zone_card", Permanent => "permanent", Spell => "spell",
    StackAbility => "stack_ability", Emblem => "emblem"
});
enum_name!(zone_order, proto::ZoneOrder, {
    Unordered => "unordered", BottomToTop => "bottom_to_top",
    TopToBottom => "top_to_bottom", Cyclic => "cyclic"
});
enum_name!(visibility, proto::Visibility, {
    Public => "public", OwnerOnly => "owner_only", Hidden => "hidden", TopPublic => "top_public"
});
enum_name!(mana_kind, proto::ManaKind, {
    White => "white", Blue => "blue", Black => "black", Red => "red",
    Green => "green", Colorless => "colorless"
});
enum_name!(mana_expiry, proto::ManaExpiry, {
    Step => "step", Phase => "phase", Turn => "turn", Never => "never"
});
enum_name!(phase, proto::Phase, {
    Beginning => "beginning", PrecombatMain => "precombat_main", Combat => "combat",
    PostcombatMain => "postcombat_main", Ending => "ending"
});
enum_name!(step, proto::Step, {
    None => "none", Untap => "untap", Upkeep => "upkeep", Draw => "draw",
    BeginningOfCombat => "beginning_of_combat", DeclareAttackers => "declare_attackers",
    DeclareBlockers => "declare_blockers", FirstStrikeCombatDamage => "first_strike_combat_damage",
    CombatDamage => "combat_damage", EndOfCombat => "end_of_combat", End => "end", Cleanup => "cleanup"
});
enum_name!(combat_stage, proto::CombatStage, {
    Beginning => "beginning", AttackersDeclared => "attackers_declared",
    BlockersDeclared => "blockers_declared", Damage => "damage", Complete => "complete"
});
enum_name!(player_result, proto::PlayerResultKind, {
    Win => "win", Loss => "loss", Draw => "draw"
});
enum_name!(action_result, proto::ActionResult, {
    Committed => "committed", Suspended => "suspended", Cancelled => "cancelled",
    Rejected => "rejected", Faulted => "faulted"
});
enum_name!(color, proto::Color, {
    White => "white", Blue => "blue", Black => "black", Red => "red", Green => "green"
});

fn fault(message: impl Into<String>) -> ComplianceError {
    ComplianceError::fault(format!("serialize observation facts: {}", message.into()))
}
