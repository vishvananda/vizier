//! Read public game, player, zone, and object facts from a decoded observation.

use super::super::{MANA_KINDS, PlayerId, bot_id, permanent_name, pick, stack_name};
use super::{
    asks_phased_out, battlefield_field, cantrip_keyword, card_colors, card_type_names, combat_fact,
    counter_kind, detail, is_phased_out, mana_restriction, nonempty, permanent,
    permanent_printed_type_line, prototype, public_card_field, semantic_permanent, stack_field,
    stack_item, static_keyword_names, subtype_names, visibility_key,
};
use vizier_compliance::MAXIMUM_INPUT_BYTES;
use vizier_content_magic::{CounterKind, ManaColor};
use vizier_magic::{
    AnalysisHandle, CardPack, PlayerView, SemanticObjectReference, VisiblePermanentDefinition,
    counter_kind_id,
    state::{ManaExpiry, RelationEndpoint, RelationKind, ZoneKind},
};

pub(super) fn fact(player_view: &PlayerView, pack: &CardPack, key: &str) -> Option<String> {
    let view = player_view.view();
    let graph = player_view.recipient().graph();
    if let Some((recipient, owner, property)) = visibility_key(key) {
        if view.viewer != recipient || !view.players.iter().any(|player| player.id == owner) {
            return None;
        }
        return match property {
            "Hand" => graph
                .visible_other_hands
                .iter()
                .filter(|card| card.owner == owner)
                .map(|card| super::super::objects::card_name(pack, card.definition))
                .collect::<Option<Vec<_>>>()
                .map(|cards| cards.join("; ")),
            "Hand.Count" => Some(
                graph
                    .visible_other_hands
                    .iter()
                    .filter(|card| card.owner == owner)
                    .count()
                    .to_string(),
            ),
            "LibraryTop" => {
                let top = graph
                    .visible_library
                    .iter()
                    .chain(&graph.revealed_draw)
                    .chain(&graph.prior_revealed_draws)
                    .find(|card| card.owner == owner && card.depth == 0);
                Some(
                    top.and_then(|card| super::super::objects::card_name(pack, card.definition))
                        .unwrap_or("(hidden)")
                        .to_owned(),
                )
            }
            "FaceDown" => {
                view.battlefield
                    .iter()
                    .filter(|object| object.face_down && object.controller == owner)
                    .filter_map(|object| match object.definition {
                        VisiblePermanentDefinition::Card(definition) => {
                            pack.name_for_definition(definition)
                        }
                        VisiblePermanentDefinition::FaceDown
                        | VisiblePermanentDefinition::Token(_) => None,
                    })
                    .collect::<Vec<_>>()
                    .join("; ")
                    .into()
            }
            _ => unreachable!("validated visibility property"),
        };
    }
    match key {
        "Turn" => return Some(view.turn.ordinal.to_string()),
        "ActivePlayer" => return Some(format!("Bot{}", view.turn.active_player?.0)),
        "Stack.Count" => return Some(view.stack.len().to_string()),
        "Stack" => {
            return view
                .stack
                .iter()
                .rev()
                .map(|item| stack_name(player_view, pack, item))
                .collect::<Option<Vec<_>>>()
                .map(|names| names.join("; "));
        }
        "PriorityPlayer" => {
            return view
                .priority
                .holder
                .map(|player| format!("Bot{}", player.0));
        }
        "Exile.Count" => {
            let regions = view
                .zones
                .iter()
                .filter(|zone| zone.kind == vizier_magic::state::ZoneKind::Exile);
            return Some(
                regions
                    .map(|zone| u64::from(zone.count))
                    .sum::<u64>()
                    .to_string(),
            );
        }
        "Combat.Attackers"
        | "Combat.Blocks"
        | "Combat.Blockers"
        | "Combat.Attackers.Count"
        | "Combat.Blocks.Count"
        | "Combat.Blockers.Count" => {
            return combat_fact(player_view, pack, key);
        }
        "Result" => {
            return Some(
                match view
                    .terminal
                    .as_ref()
                    .map(|result| result.winners.as_slice())
                {
                    None => "InProgress".to_owned(),
                    Some([]) => "Draw".to_owned(),
                    Some([player]) => format!("Bot{} won", player.0),
                    Some(_) => return None,
                },
            );
        }
        _ => {}
    }
    if let Some((name, copy, field)) = stack_field(key) {
        let item = stack_item(player_view, pack, name, copy)?;
        return match field {
            "FaceDown" if item.face_down => Some("true".to_owned()),
            "X" => item
                .variables
                .iter()
                .find(|variable| {
                    variable.id == vizier_magic::state::VariableId(0) && variable.value.get() > 0
                })
                .map(|variable| variable.value.get().to_string()),
            "FaceDownName" if item.face_down => pack
                .name_for_definition(item.definition?)
                .map(str::to_owned),
            "Prototyped" => {
                let card = graph
                    .stack
                    .iter()
                    .find(|row| row.object.0 == item.handle)?
                    .spell
                    .as_ref()?
                    .representation
                    .known()?;
                prototype(pack, item.definition?, &card.face)
            }
            _ => None,
        };
    }
    let (bot, player_key) = key.split_once('.')?;
    let player = view
        .players
        .iter()
        .find(|player| player.id.0 == bot_id(bot).unwrap_or(0) as u32)?;
    let phased_out = asks_phased_out(key);
    let permanents = || {
        view.battlefield.iter().filter(|permanent| {
            permanent.controller == player.id && is_phased_out(view, permanent) == phased_out
        })
    };
    match player_key {
        "Life" => Some(player.life.to_string()),
        "Speed" => (player.speed > 0).then(|| player.speed.to_string()),
        "EnduringStory" => graph
            .players
            .iter()
            .find(|row| row.id == player.id)?
            .designations
            .iter()
            .any(|row| {
                row.kind == vizier_magic::state::ENDURING_STORY_DESIGNATION
                    && row.value == vizier_magic::state::TypedValue::Bool(true)
            })
            .then(|| "true".to_owned()),
        "Status" | "LostTo" => {
            use vizier_magic::{SemanticParticipation, state::EndReason};
            let row = graph.players.iter().find(|state| state.id == player.id)?;
            match (&row.participation, player_key) {
                (SemanticParticipation::Playing, _) => None,
                (_, "Status") => Some("Lost".to_owned()),
                (
                    SemanticParticipation::Lost {
                        reason: EndReason::LifeTotal,
                        ..
                    },
                    _,
                ) => Some("Life".to_owned()),
                (
                    SemanticParticipation::Lost {
                        reason: EndReason::EmptyLibrary,
                        ..
                    },
                    _,
                ) => Some("EmptyLibrary".to_owned()),
                (
                    SemanticParticipation::Lost {
                        reason:
                            EndReason::Rule(vizier_magic::state::commander::COMMANDER_DAMAGE_RULE),
                        ..
                    },
                    _,
                ) => Some("CommanderDamage".to_owned()),
                (SemanticParticipation::Lost { reason, .. }, _) => Some(format!("{reason:?}")),
                _ => None,
            }
        }
        "Poison" | "Energy" => {
            let kind = if player_key == "Poison" {
                CounterKind::Poison
            } else {
                CounterKind::Energy
            };
            let row = graph.players.iter().find(|state| state.id == player.id)?;
            Some(
                row.counters
                    .get(&counter_kind_id(kind))
                    .map_or(0, |count| count.get())
                    .to_string(),
            )
        }
        "LandsPlayed" => graph
            .players
            .iter()
            .find(|state| state.id == player.id)
            .map(|state| state.turn_usage.lands_played.get().to_string()),
        "Mana" => {
            let player = graph.players.iter().find(|state| state.id == player.id)?;
            let mut mana = String::new();
            let mut lasting = String::new();
            for (kind, _, symbol) in MANA_KINDS {
                let units = player.mana.iter().filter(|unit| {
                    unit.kind == kind && unit.restrictions.is_empty() && unit.cast_only.is_none()
                });
                let total = units
                    .clone()
                    .try_fold(0_i64, |total, unit| total.checked_add(unit.amount.get()))?;
                let kept = units
                    .filter(|unit| unit.expires != ManaExpiry::Step)
                    .try_fold(0_i64, |total, unit| total.checked_add(unit.amount.get()))?;
                let total = usize::try_from(total)
                    .ok()
                    .filter(|&amount| amount <= MAXIMUM_INPUT_BYTES)?;
                let kept = usize::try_from(kept)
                    .ok()
                    .filter(|&amount| amount <= total)?;
                let symbol = format!("{{{symbol}}}");
                mana.push_str(&symbol.repeat(total));
                lasting.push_str(&symbol.repeat(kept));
            }
            if !lasting.is_empty() {
                mana.push_str(" lasting ");
                mana.push_str(&lasting);
            }
            for restriction in [
                "NotNonartifactSpells",
                "ArtifactSpells",
                "CreatureSpells",
                "CumulativeUpkeep",
                "Abilities",
            ] {
                for (kind, _, symbol) in MANA_KINDS {
                    let amount = player
                        .mana
                        .iter()
                        .filter(|unit| {
                            unit.kind == kind && mana_restriction(pack, unit) == Some(restriction)
                        })
                        .try_fold(0_i64, |total, unit| total.checked_add(unit.amount.get()))?;
                    let amount = usize::try_from(amount)
                        .ok()
                        .filter(|&amount| amount <= MAXIMUM_INPUT_BYTES)?;
                    if amount == 0 {
                        continue;
                    }
                    if !mana.is_empty() {
                        mana.push(' ');
                    }
                    mana.push_str(&format!("{{{symbol}}}").repeat(amount));
                    mana.push_str(&format!(" ({restriction})"));
                }
            }
            let mut linked = std::collections::BTreeMap::<_, i64>::new();
            for unit in &player.mana {
                if let Some(restriction) = &unit.cast_only {
                    let name = match restriction.spell {
                        Some(card) => {
                            super::super::objects::semantic_source_name(player_view, pack, card)?
                        }
                        None => "none",
                    };
                    let total = linked.entry((name, unit.kind)).or_default();
                    *total = total.checked_add(unit.amount.get())?;
                }
            }
            for ((name, kind), amount) in linked {
                let (_, _, symbol) = MANA_KINDS.iter().find(|(entry, _, _)| *entry == kind)?;
                let amount = usize::try_from(amount)
                    .ok()
                    .filter(|&amount| amount <= MAXIMUM_INPUT_BYTES)?;
                if !mana.is_empty() {
                    mana.push(' ');
                }
                mana.push_str(&format!("{{{symbol}}}").repeat(amount));
                mana.push_str(&format!(" (Card {name})"));
            }
            Some(mana)
        }
        "Hand" if view.viewer == player.id && player.hand.len() == player.hand_size as usize => {
            player
                .hand
                .iter()
                .map(|card| super::super::objects::card_name(pack, card.definition))
                .collect::<Option<Vec<_>>>()
                .map(|names| names.join("; "))
        }
        "Hand.Count" => Some(player.hand_size.to_string()),
        "Library.Count" => Some(player.library_size.to_string()),
        "Emblems.Count" => Some(
            graph
                .zones
                .iter()
                .flat_map(|zone| &zone.emblems)
                .filter(|emblem| emblem.owner == player.id)
                .count()
                .to_string(),
        ),
        "Command" | "Command.Count" => {
            let names = view
                .zones
                .iter()
                .filter(|zone| zone.kind == ZoneKind::Command)
                .flat_map(|zone| &zone.cards)
                .filter(|card| {
                    graph
                        .commanders
                        .iter()
                        .any(|entry| entry.player == player.id && entry.object.0 == card.handle)
                })
                .map(|card| super::super::objects::card_name(pack, card.definition))
                .collect::<Option<Vec<_>>>()?;
            Some(if player_key == "Command.Count" {
                names.len().to_string()
            } else {
                names.join("; ")
            })
        }
        "Battlefield.Count" | "PhasedOut.Count" => Some(permanents().count().to_string()),
        "Graveyard.Count" => Some(player.graveyard.len().to_string()),
        "Graveyard" => player
            .graveyard
            .iter()
            .rev()
            .map(|&id| super::super::objects::card_name(pack, id))
            .collect::<Option<Vec<_>>>()
            .map(|names| names.join("; ")),
        "Battlefield" | "PhasedOut" => permanents()
            .map(|permanent| permanent_name(player_view, pack, permanent))
            .collect::<Option<Vec<_>>>()
            .map(|names| names.join("; ")),
        _ => {
            if let Some(spec) = public_card_field(key) {
                return public_card_fact(player_view, pack, spec);
            }
            let (_, name, nth, property) = battlefield_field(key)?;
            let object = permanent(
                player_view,
                pack,
                player.id,
                &name,
                nth,
                asks_phased_out(key),
            )?;
            if let Some(kind) = counter_kind(property) {
                let count = detail(view, object)?
                    .counters
                    .iter()
                    .find(|counter| counter.kind == counter_kind_id(kind).0)
                    .map(|counter| counter.amount);
                return if property.starts_with("Counters.") {
                    count.map(|count| count.to_string())
                } else {
                    Some(count.unwrap_or(0).to_string())
                };
            }
            match property {
                "Power" | "Toughness" => {
                    let chars = semantic_permanent(player_view, object)?;
                    let creature = pack.catalog().registries.card_types.id_for("Creature")?;
                    if !chars.type_line.card_types.as_slice().contains(&creature) {
                        return None;
                    }
                    let amount = if property == "Power" {
                        object.power
                    } else {
                        object.toughness
                    };
                    Some(amount.unwrap_or(0).to_string())
                }
                "Tapped" => Some(object.tapped.to_string()),
                "Suspected" | "Saddled" | "Solved" => {
                    use vizier_magic::state::{
                        Duration, SADDLED_DESIGNATION, SOLVED_DESIGNATION, SUSPECTED_DESIGNATION,
                        TypedValue,
                    };
                    let kind = match property {
                        "Saddled" => SADDLED_DESIGNATION,
                        "Solved" => SOLVED_DESIGNATION,
                        _ => SUSPECTED_DESIGNATION,
                    };
                    graph
                        .battlefield
                        .iter()
                        .find(|row| row.handle.0 == object.handle)?
                        .designations
                        .iter()
                        .any(|row| {
                            row.kind == kind
                                && row.value == TypedValue::Bool(true)
                                && (!matches!(&row.duration, Duration::UntilEndOfTurn(scope)
                                    if scope.turn != graph.history.current_turn))
                        })
                        .then(|| "true".to_owned())
                }
                "CantBeBlocked" => detail(view, object)?
                    .cant_be_blocked
                    .then(|| "true".to_owned()),
                "Prepared" => graph
                    .battlefield
                    .iter()
                    .find(|row| row.handle.0 == object.handle)?
                    .designations
                    .iter()
                    .any(|row| row.kind == vizier_magic::state::PREPARED_DESIGNATION)
                    .then(|| "true".to_owned()),
                "GoadedBy" => {
                    use vizier_magic::state::{
                        EffectKind, GOAD_REQUIREMENT, RuleQueryKind, TypedValue,
                    };
                    let target = TypedValue::Object(SemanticObjectReference::Present(
                        AnalysisHandle(object.handle),
                    ));
                    let goaders = graph
                        .effects
                        .iter()
                        .filter(|effect| {
                            matches!(effect.kind, EffectKind::Query(query)
                                if query.kind == RuleQueryKind::Requirement
                                    && query.query == GOAD_REQUIREMENT)
                                && effect.captured.as_slice() == std::slice::from_ref(&target)
                        })
                        .filter_map(|effect| effect.controller)
                        .collect::<std::collections::BTreeSet<_>>();
                    nonempty(
                        goaders
                            .iter()
                            .map(|player| format!("Bot{}", player.0))
                            .collect(),
                    )
                }
                "ChosenColor"
                | "ChosenSubtype"
                | "ChosenPlayer"
                | "FirstChosenSubtype"
                | "SecondChosenSubtype" => {
                    use vizier_magic::state::{
                        CHOSEN_BASIC_LAND_TYPE_DESIGNATION, CHOSEN_COLOR_DESIGNATION,
                        CHOSEN_CREATURE_TYPE_DESIGNATION, CHOSEN_PLAYER_DESIGNATION, TypedValue,
                    };
                    let kind = match property {
                        "ChosenColor" => CHOSEN_COLOR_DESIGNATION,
                        "ChosenSubtype" => CHOSEN_CREATURE_TYPE_DESIGNATION,
                        "ChosenPlayer" => CHOSEN_PLAYER_DESIGNATION,
                        "FirstChosenSubtype" | "SecondChosenSubtype" => {
                            CHOSEN_BASIC_LAND_TYPE_DESIGNATION
                        }
                        _ => unreachable!(),
                    };
                    let row = graph
                        .battlefield
                        .iter()
                        .find(|row| row.handle.0 == object.handle)?;
                    let slot = u16::from(property == "SecondChosenSubtype");
                    let chosen = row
                        .designations
                        .iter()
                        .find(|entry| entry.kind == kind && entry.slot == slot)?;
                    match chosen.value {
                        TypedValue::Color(color) => Some(format!("{color:?}")),
                        TypedValue::CreatureType(subtype) => pack
                            .catalog()
                            .registries
                            .subtypes
                            .get(subtype)
                            .map(|entry| entry.external_id.clone()),
                        TypedValue::Player(player) => Some(player.0.to_string()),
                        TypedValue::BasicLandType(land) => Some(format!("{land:?}")),
                        _ => None,
                    }
                }
                "ProtectionFrom" => {
                    let colors = detail(view, object)?.protection_colors?;
                    nonempty(
                        ManaColor::ALL
                            .into_iter()
                            .filter(|&color| colors.contains(color))
                            .map(|color| format!("{color:?}"))
                            .collect(),
                    )
                }
                "AttachedTo" => {
                    let source = RelationEndpoint::Object(SemanticObjectReference::Present(
                        AnalysisHandle(object.handle),
                    ));
                    let relation = graph
                        .relations
                        .iter()
                        .find(|row| row.kind == RelationKind::Attachment && row.from == source)?;
                    match relation.to {
                        RelationEndpoint::Object(SemanticObjectReference::Present(target)) => {
                            let host = view
                                .battlefield
                                .iter()
                                .find(|host| host.handle == target.0)?;
                            permanent_name(player_view, pack, host)
                                .map(std::borrow::Cow::into_owned)
                        }
                        RelationEndpoint::Player(player) => Some(format!("Bot{}", player.0)),
                        _ => None,
                    }
                }
                "FaceDown" => object.face_down.then(|| "true".to_owned()),
                "FaceDownName" if object.face_down => match object.definition {
                    VisiblePermanentDefinition::Card(id) => {
                        pack.name_for_definition(id).map(str::to_owned)
                    }
                    _ => None,
                },
                "Transformed" => graph
                    .battlefield
                    .iter()
                    .find(|row| row.handle.0 == object.handle)?
                    .representation
                    .known()
                    .filter(|card| {
                        card.face.orientation == vizier_magic::state::FaceOrientation::Transformed
                    })
                    .map(|_| "true".to_owned()),
                "Prototyped" if !object.face_down => {
                    let VisiblePermanentDefinition::Card(definition) = object.definition else {
                        return None;
                    };
                    let card = graph
                        .battlefield
                        .iter()
                        .find(|row| row.handle.0 == object.handle)?
                        .representation
                        .known()?;
                    prototype(pack, definition, &card.face)
                }
                "Token" => graph
                    .battlefield
                    .iter()
                    .find(|row| row.handle.0 == object.handle)?
                    .representation
                    .known()
                    .filter(|card| card.is_token())
                    .map(|_| "true".to_owned()),
                "Damage" => Some(object.damage.to_string()),
                "SummoningSick" => view
                    .permanent_details
                    .iter()
                    .find(|detail| detail.handle == object.handle)
                    .map(|detail| detail.summoning_sick.to_string()),
                "Colors.Count" if !object.colors.is_empty() => {
                    Some(object.colors.len().to_string())
                }
                "Colors" => nonempty(
                    object
                        .colors
                        .iter()
                        .map(|color| format!("{color:?}"))
                        .collect(),
                ),
                "Loyalty" => semantic_permanent(player_view, object)?
                    .loyalty
                    .map(|value| value.get().to_string()),
                "Types" | "Keywords" | "Supertypes" | "Subtypes" => {
                    let chars = semantic_permanent(player_view, object)?;
                    let registries = &pack.catalog().registries;
                    let mut names = match property {
                        "Types" => {
                            return Some(
                                card_type_names(
                                    pack,
                                    &chars.type_line,
                                    permanent_printed_type_line(pack, object),
                                )?
                                .join("; "),
                            );
                        }
                        "Supertypes" => chars
                            .type_line
                            .supertypes
                            .as_slice()
                            .iter()
                            .map(|&id| {
                                registries
                                    .supertypes
                                    .get(id)
                                    .map(|entry| entry.external_id.clone())
                            })
                            .collect::<Option<Vec<_>>>()?,
                        "Subtypes" => subtype_names(pack, chars)?,
                        "Keywords" => chars
                            .keywords
                            .as_slice()
                            .iter()
                            .map(|&id| {
                                registries
                                    .keywords
                                    .get(id)
                                    .map(|entry| entry.external_id.clone())
                            })
                            .collect::<Option<Vec<_>>>()?,
                        _ => unreachable!("assertion properties"),
                    };
                    if property == "Keywords" {
                        // Cantrip reports Morph and Megamorph under one characteristic.
                        for name in &mut names {
                            if name.eq_ignore_ascii_case("Megamorph") {
                                *name = "Morph".to_owned();
                            }
                        }
                        names.retain(|name| cantrip_keyword(name));
                        for (types, prefix) in [
                            (&chars.landwalk_land_types, ""),
                            (&chars.landwalk_snow_land_types, "Snow"),
                        ] {
                            names.extend(types.iter().map(|land_type| {
                                format!("{prefix}{}walk", land_type.oracle_name())
                            }));
                        }
                        names.extend(static_keyword_names(pack, &chars.abilities));
                        if detail(view, object).is_some_and(|detail| {
                            detail
                                .blocking_restrictions
                                .iter()
                                .any(|restriction| restriction == "Can't block")
                        }) {
                            names.push("CantBlock".to_owned());
                        }
                    }
                    names.sort_by_key(|name| name.to_lowercase());
                    names.dedup();
                    nonempty(names)
                }
                _ => None,
            }
        }
    }
}

pub(super) fn public_card_fact(
    player_view: &PlayerView,
    pack: &CardPack,
    (player, zone, name, copy, field): (PlayerId, ZoneKind, &str, Option<usize>, &str),
) -> Option<String> {
    let matches = player_view
        .view()
        .zones
        .iter()
        .filter(|region| region.kind == zone)
        .flat_map(|region| &region.cards)
        .filter(|card| {
            card.owner == player && super::super::objects::card_matches(pack, card.definition, name)
        })
        .collect::<Vec<_>>();
    if copy.is_none() && matches.len() != 1 {
        return None;
    }
    let handle = AnalysisHandle(pick(&matches, copy)?.handle);
    let row = player_view
        .recipient()
        .graph()
        .zones
        .iter()
        .flat_map(|region| &region.cards)
        .find(|row| row.handle == handle)?;
    if let Some(kind) = counter_kind(field) {
        return row
            .counters
            .get(&counter_kind_id(kind))
            .map(|amount| amount.get().to_string());
    }
    let chars = &row.characteristics;
    if matches!(field, "Colors" | "Colors.Count") {
        return Some(card_colors(chars.colors, field));
    }
    let registries = &pack.catalog().registries;
    let creature = registries.card_types.id_for("Creature")?;
    if !chars.type_line.card_types.as_slice().contains(&creature) {
        return None;
    }
    match field {
        "Power" => Some(chars.power.map_or(0, |power| power.get()).to_string()),
        "Toughness" => Some(
            chars
                .toughness
                .map_or(0, |toughness| toughness.get())
                .to_string(),
        ),
        "Subtypes" => nonempty(subtype_names(pack, chars)?),
        _ => None,
    }
}
