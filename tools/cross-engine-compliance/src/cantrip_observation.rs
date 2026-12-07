use std::collections::BTreeMap;

use cantrip_engine::{
    Color, Event, Mana, ManaLasts, ObjectId, Query, RequestKind, StackKind, Step, Zone, ZoneKind,
    cards,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::{Fixture, Result, fixture_error, label, player, unsupported};

pub(super) fn observe(
    fixture: &Fixture,
    mut output: proto::StateDescriptor,
    action_count: usize,
) -> Result<String> {
    let state = &fixture.game.state;
    let phase = match state.turn.step() {
        Step::PrecombatMain => proto::Phase::PrecombatMain,
        Step::PostcombatMain => proto::Phase::PostcombatMain,
        _ => return Err(unsupported("observation outside a main phase")),
    };
    let request = fixture
        .game
        .pending()
        .filter(|prompt| matches!(prompt.kind, RequestKind::Priority { .. }));
    if fixture.game.is_over()
        || request.is_none()
        || !state.triggers.is_empty()
        || !state.extra_turns.is_empty()
        || state.turn.passes > 1
    {
        return Err(unsupported(
            "observation outside an ordinary live priority boundary",
        ));
    }
    let holder = request.expect("checked priority boundary").player;
    let turn = proto::TurnDescriptor {
        number: u64::from(state.turn.number),
        active_player: label(state.turn.active).into(),
        phase: phase.into(),
        step: proto::Step::None.into(),
        ..Default::default()
    };
    output.turn = Some(turn);
    let other = label(cantrip_engine::PlayerId(1 - holder.0));
    let (started_with, passed) = if state.turn.passes == 0 {
        (label(holder), Vec::new())
    } else {
        (other, vec![other.to_owned()])
    };
    output.priority = Some(proto::PriorityDescriptor {
        holder: Some(label(holder).into()),
        started_with: Some(started_with.into()),
        passed,
        available: true,
    });
    for player_state in &mut output.players {
        let seat = player(&player_state.player)?;
        let value = state.player(seat);
        if value.lost || value.poison() != 0 || value.energy() != 0 || value.experience() != 0 {
            return Err(unsupported(
                "observation of lost players or player counters",
            ));
        }
        player_state.life = i64::from(value.life);
        let mut usage = proto::TurnUsage {
            lands_played: i64::from(value.lands_played),
            ..Default::default()
        };
        for record in fixture
            .game
            .log
            .iter()
            .rev()
            .take_while(|record| record.turn == state.turn.number)
        {
            match record.event {
                Event::Drew { player, .. } if player == seat => usage.cards_drawn += 1,
                Event::SpellCast { player, .. } if player == seat => usage.spells_cast += 1,
                Event::AttackersDeclared { player, .. } if player == seat => {
                    usage.attacks_declared += 1
                }
                _ => {}
            }
        }
        player_state.turn_usage = Some(usage);
    }

    let mut aliases = BTreeMap::new();
    output.objects.clear();
    for alias in fixture.aliases.keys() {
        let id = fixture.object(alias)?;
        aliases.entry(id).or_insert_with(|| alias.clone());
        output.objects.push(object(fixture, alias, id)?);
    }
    let alias = |id: &ObjectId| {
        aliases
            .get(id)
            .cloned()
            .ok_or_else(|| unsupported("observation of an object without a fixture alias"))
    };
    for descriptor in &mut output.zones {
        use proto::ZoneKind as P;
        let region = descriptor.zone.as_ref().expect("completed zone");
        let ids = match region.kind() {
            P::Library => state.zone(Zone::library(player(
                region.player.as_deref().unwrap_or_default(),
            )?)),
            P::Hand => state.zone(Zone::hand(player(
                region.player.as_deref().unwrap_or_default(),
            )?)),
            P::Graveyard => state.zone(Zone::graveyard(player(
                region.player.as_deref().unwrap_or_default(),
            )?)),
            P::Battlefield => state.zone(Zone::BATTLEFIELD),
            P::Command => state.zone(Zone::COMMAND),
            P::Stack | P::Ante => &[],
            P::Exile => {
                descriptor.objects = state
                    .seats()
                    .flat_map(|seat| state.zone(Zone::exile(seat)))
                    .map(alias)
                    .collect::<Result<Vec<_>>>()?;
                continue;
            }
            P::Extension | P::Unspecified => {
                return Err(unsupported("observation of an extended zone"));
            }
        };
        descriptor.objects = if region.kind() == P::Library {
            ids.iter().rev().map(alias).collect::<Result<Vec<_>>>()?
        } else {
            ids.iter().map(alias).collect::<Result<Vec<_>>>()?
        };
    }
    output.stack = Some(proto::StackDescriptor {
        objects_bottom_to_top: state
            .stack
            .iter()
            .map(|item| {
                if item.kind != StackKind::Spell {
                    return Err(unsupported("observation of a stack ability"));
                }
                alias(&item.object)
            })
            .collect::<Result<Vec<_>>>()?,
        ..Default::default()
    });
    let never_expires = output
        .mana_pools
        .iter()
        .flat_map(|pool| &pool.units)
        .filter(|unit| unit.expires() == proto::ManaExpiry::Never)
        .filter_map(|unit| unit.source.clone())
        .collect::<std::collections::BTreeSet<_>>();
    output.mana_pools.clear();
    for seat in state.seats() {
        let mut units = Vec::new();
        for entry in state.mana_from_of(seat) {
            if entry.restriction.is_some() || entry.rider != 0 || entry.lasts != ManaLasts::Step {
                return Err(unsupported(
                    "observation of restricted or extended-duration mana",
                ));
            }
            for (kind, mana) in [
                (proto::ManaKind::White, Mana::W),
                (proto::ManaKind::Blue, Mana::U),
                (proto::ManaKind::Black, Mana::B),
                (proto::ManaKind::Red, Mana::R),
                (proto::ManaKind::Green, Mana::G),
                (proto::ManaKind::Colorless, Mana::C),
            ] {
                let amount = entry.pool.get(mana);
                if amount != 0 {
                    let source = aliases.get(&entry.source).cloned();
                    let expires = if source
                        .as_ref()
                        .is_some_and(|name| never_expires.contains(name))
                    {
                        proto::ManaExpiry::Never
                    } else {
                        proto::ManaExpiry::Step
                    };
                    units.push(proto::ManaUnit {
                        kind: kind.into(),
                        amount: i64::from(amount),
                        source,
                        snow: entry.snow,
                        expires: expires.into(),
                        ..Default::default()
                    });
                }
            }
        }
        output.mana_pools.push(proto::ManaPoolDescriptor {
            player: label(seat).into(),
            units,
        });
    }
    vizier_compliance::serialize_observation(&proto::ComplianceObservation {
        schema_version: vizier_compliance::COMPLIANCE_SCHEMA_VERSION,
        state: Some(output),
        action_outcomes: (0..action_count)
            .map(|index| proto::ActionOutcome {
                action_index: index as u32,
                result: proto::ActionResult::Committed.into(),
                reason: None,
            })
            .collect(),
    })
    .map_err(fixture_error)
}

fn object(fixture: &Fixture, alias: &str, id: ObjectId) -> Result<proto::ObjectDescriptor> {
    let obj = fixture.game.state.obj(id);
    if obj.token
        || obj.copy.is_some()
        || obj.face_down
        || obj.transformed
        || obj.attached_to.is_some()
        || obj.attached_player.is_some()
        || obj.commander
        || obj.has_counters()
    {
        return Err(unsupported(
            "observation of tokens, copies, face-down cards, commanders or counters",
        ));
    }
    let (zone, scope) = match obj.zone.kind() {
        ZoneKind::Hand => (proto::ZoneKind::Hand, Some(obj.owner)),
        ZoneKind::Library => (proto::ZoneKind::Library, Some(obj.owner)),
        ZoneKind::Graveyard => (proto::ZoneKind::Graveyard, Some(obj.owner)),
        ZoneKind::Battlefield => (proto::ZoneKind::Battlefield, None),
        ZoneKind::Stack => (proto::ZoneKind::Stack, None),
        ZoneKind::Exile => (proto::ZoneKind::Exile, None),
        ZoneKind::Command => (proto::ZoneKind::Command, None),
        _ => return Err(unsupported("observation of a nonstandard object location")),
    };
    let role = match zone {
        proto::ZoneKind::Battlefield => proto::ObjectRole::Permanent,
        proto::ZoneKind::Stack => proto::ObjectRole::Spell,
        _ => proto::ObjectRole::ZoneCard,
    };
    let chars = fixture.game.chars(id);
    let colors = chars
        .colors
        .iter()
        .map(|color| match color {
            Color::White => proto::Color::White.into(),
            Color::Blue => proto::Color::Blue.into(),
            Color::Black => proto::Color::Black.into(),
            Color::Red => proto::Color::Red.into(),
            Color::Green => proto::Color::Green.into(),
        })
        .collect();
    let supertypes = [
        (chars.supertypes.basic, "Basic"),
        (chars.supertypes.legendary, "Legendary"),
        (chars.supertypes.snow, "Snow"),
        (chars.supertypes.world, "World"),
    ]
    .into_iter()
    .filter(|(present, _)| *present)
    .map(|(_, name)| name.to_owned())
    .collect();
    Ok(proto::ObjectDescriptor {
        alias: alias.to_owned(),
        definition: Some(proto::DefinitionRef {
            kind: Some(proto::definition_ref::Kind::OracleName(
                cards().get(obj.card).name.to_owned(),
            )),
        }),
        owner: label(obj.owner).to_owned(),
        controller: if role == proto::ObjectRole::ZoneCard {
            String::new()
        } else {
            label(fixture.game.controller(id)).into()
        },
        zone: Some(proto::ZoneRef {
            kind: zone.into(),
            player: scope.map(|seat| label(seat).into()),
            ..Default::default()
        }),
        role: role.into(),
        face: Some(proto::FaceDescriptor {
            face: "front".into(),
            orientation: "normal".into(),
            face_down: false,
        }),
        tapped: obj.tapped,
        damage: i64::from(obj.damage),
        controlled_since: if obj.controlled_since == 0 {
            -1
        } else {
            i64::from(obj.controlled_since)
        },
        characteristics: Some(proto::CharacteristicsOverride {
            name: Some(chars.name.into()),
            colors,
            supertypes,
            card_types: chars
                .types
                .iter()
                .map(|kind| kind.name().to_owned())
                .collect(),
            subtypes: chars
                .subtypes
                .iter()
                .map(|kind| kind.name().to_owned())
                .collect(),
            power: chars.power.map(i64::from),
            toughness: chars.toughness.map(i64::from),
            ..Default::default()
        }),
        ..Default::default()
    })
}
