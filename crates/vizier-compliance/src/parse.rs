use prost::Message;
use sha2::{Digest, Sha256};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use crate::syntax::{Statement, Token, TokenValue, parse_document};
use crate::{ComplianceError, DEFAULT_PROFILE, SourceSpan};

mod abilities;
mod action_values;
mod activation_choices;
mod attachment_abilities;
mod attachment_triggers;
#[path = "parse_attack_defenders.rs"]
mod attack_defenders;
#[path = "parse/abilities_attack_pump.rs"]
mod attack_pump;
#[path = "parse_cursor.rs"]
mod cursor;
mod damage_triggers;
mod discard;
mod fireball;
mod mana_triggers;
#[path = "parse_payment.rs"]
mod payment;
mod payment_triggers;
mod permanent_tap_triggers;
#[path = "parse_prepared.rs"]
mod prepared;
mod references;
mod specialized_triggers;
mod step_abilities;
use cursor::Cursor;
use references::{
    has_oracle_id, parse_definition_ref, parse_oracle_id, parse_player_oracle_ref, parse_zone_ref,
    require_oracle_ids,
};
use specialized_triggers::parse_specialized_trigger;

/// Parses a source fixture into the typed compliance interchange message.
///
/// # Errors
///
/// Returns a located invalid-input error for syntax or semantic failures.
pub fn parse_input(input: &str, source: &str) -> Result<proto::ComplianceInput, ComplianceError> {
    let document = parse_document(input, source)
        .map_err(|error| ComplianceError::invalid(error.to_string()))?;
    let block_index = document
        .statements
        .iter()
        .position(|statement| statement.children.is_some())
        .ok_or_else(|| ComplianceError::invalid("input has no blocks"))?;
    let header = parse_header(&document.statements[..block_index])?;
    let blocks = &document.statements[block_index..];
    if header.language_version == 3 && has_oracle_id(blocks) {
        return Err(ComplianceError::invalid(
            "Oracle IDs require compliance version 5",
        ));
    }
    let (definitions, state_index) = if words(blocks.first()) == ["definitions"] {
        (parse_definitions(&blocks[0])?, 1)
    } else {
        (Vec::new(), 0)
    };
    if header.language_version == 5 && !definitions.is_empty() {
        return Err(ComplianceError::invalid(
            "local card definitions are not allowed in compliance version 5",
        ));
    }
    let state = parse_state(&blocks[state_index], header.language_version)?;
    let actions = parse_actions(&blocks[state_index + 1], header.language_version)?;
    if header.language_version == 5 {
        require_oracle_ids(&state, &actions)?;
    }
    let overlay_hash = if definitions.is_empty() {
        Vec::new()
    } else {
        hash_definitions(&definitions)
    };
    Ok(proto::ComplianceInput {
        header: Some(header),
        definitions,
        state: Some(state),
        actions,
        defaults: Vec::new(),
        overlay_hash,
    })
}

fn parse_header(statements: &[Statement]) -> Result<proto::ComplianceHeader, ComplianceError> {
    let mut header = proto::ComplianceHeader::default();
    for statement in statements {
        let (name, values) = assignment(statement)?;
        match name {
            "compliance" => {
                header.language_version = unsigned(single_integer(values, statement)?, statement)?;
            }
            "id" => single_string(values, statement)?.clone_into(&mut header.case_id),
            "case" => single_string(values, statement)?.clone_into(&mut header.name),
            "rules" => {
                single_string(values, statement)?.clone_into(&mut header.rules_release);
            }
            "oracle" => {
                single_string(values, statement)?.clone_into(&mut header.oracle_release);
            }
            "defaults" => {
                single_word(values, statement)?.clone_into(&mut header.default_profile);
            }
            "format" => header.format = Some(scalar_text(values, statement)?.to_owned()),
            "seed" => {
                header.seed = Some(unsigned_u64(single_integer(values, statement)?, statement)?);
            }
            "tags" => header.tags = string_list(values, statement)?,
            "covers" => header.covered_rules = string_list(values, statement)?,
            _ => {
                return Err(invalid_at(
                    &statement.span,
                    format!("unknown header field {name}"),
                ));
            }
        }
    }
    if !matches!(header.language_version, 3 | 5) {
        return Err(ComplianceError::unsupported(format!(
            "unsupported compliance language version {}",
            header.language_version
        )));
    }
    if header.default_profile != DEFAULT_PROFILE {
        return Err(ComplianceError::unsupported(format!(
            "unsupported default profile {}",
            header.default_profile
        )));
    }
    Ok(header)
}

fn parse_definitions(block: &Statement) -> Result<Vec<proto::LocalDefinition>, ComplianceError> {
    children(block)?
        .iter()
        .map(|statement| {
            let head = &statement.head;
            if token_word(head.first()) != Some("card") {
                return Err(invalid_at(
                    &statement.span,
                    "version 2 currently requires a card local definition",
                ));
            }
            let alias = token_definition(head.get(1)).ok_or_else(|| {
                invalid_at(&statement.span, "local card requires an @ definition alias")
            })?;
            let card = parse_card_definition(statement)?;
            Ok(proto::LocalDefinition {
                alias: alias.to_owned(),
                kind: Some(proto::local_definition::Kind::Card(card)),
            })
        })
        .collect()
}

fn parse_card_definition(statement: &Statement) -> Result<proto::CardDefinition, ComplianceError> {
    let mut card = proto::CardDefinition::default();
    for field in children(statement)? {
        if field.words() == ["abilities"] {
            card.abilities = abilities::parse_abilities(field)?;
            continue;
        }
        let (name, values) = assignment(field)?;
        match name {
            "name" => single_string(values, field)?.clone_into(&mut card.name),
            "oracle_text" => card.abilities.push(proto::AbilityDefinition {
                label: format!("oracle-text:{}", single_string(values, field)?),
                ..proto::AbilityDefinition::default()
            }),
            "prepare_name" | "prepare_mana_cost" | "prepare_type" | "prepare_oracle_text" => {
                card.abilities.push(proto::AbilityDefinition {
                    label: format!("{name}:{}", single_string(values, field)?),
                    ..proto::AbilityDefinition::default()
                });
            }
            "mana_cost" => card.mana_cost = Some(parse_mana_cost(values, field)?),
            "nonexistent_mana_cost" => card.nonexistent_mana_cost = boolean(values, field)?,
            "colors" => card.colors = color_list(values, field)?,
            "color_identity" => card.color_identity = color_list(values, field)?,
            "supertypes" => card.supertypes = word_list(values, field)?,
            "types" | "card_types" => card.card_types = word_list(values, field)?,
            "subtypes" => card.subtypes = word_list(values, field)?,
            "power" => card.power = Some(single_integer(values, field)?),
            "toughness" => card.toughness = Some(single_integer(values, field)?),
            "loyalty" => card.loyalty = Some(single_integer(values, field)?),
            "defense" => card.defense = Some(single_integer(values, field)?),
            _ => {
                return Err(invalid_at(
                    &field.span,
                    format!("unknown local card field {name}"),
                ));
            }
        }
    }
    if card.nonexistent_mana_cost
        && card
            .mana_cost
            .as_ref()
            .is_some_and(|cost| !cost.requirements.is_empty())
    {
        return Err(invalid_at(
            &statement.span,
            "nonexistent mana cost cannot have requirements",
        ));
    }
    if card.name.is_empty() || card.card_types.is_empty() {
        return Err(invalid_at(
            &statement.span,
            "local card requires name and types",
        ));
    }
    Ok(card)
}

pub(super) fn parse_mana_cost(
    tokens: &[Token],
    statement: &Statement,
) -> Result<proto::ManaCost, ComplianceError> {
    let items = list_items(tokens, statement)?;
    let mut requirements = Vec::new();
    for item in items {
        if item.len() == 3 && token_word(item.first()) == Some("colored") {
            requirements.push(proto::ManaRequirement {
                kind: mana_kind(token_word(item.get(1)), statement)?.into(),
                amount: token_integer(item.get(2)).ok_or_else(|| {
                    invalid_at(&statement.span, "colored mana amount must be an integer")
                })?,
            });
        } else if item.len() == 2 {
            requirements.push(proto::ManaRequirement {
                kind: mana_kind(token_word(item.first()), statement)?.into(),
                amount: token_integer(item.get(1))
                    .ok_or_else(|| invalid_at(&statement.span, "mana amount must be an integer"))?,
            });
        } else {
            return Err(invalid_at(&statement.span, "invalid mana cost component"));
        }
    }
    Ok(proto::ManaCost { requirements })
}

fn parse_activation_source_disposition(
    tokens: &[Token],
    statement: &Statement,
) -> Result<proto::ActivationSourceDisposition, ComplianceError> {
    match single_word(tokens, statement)? {
        "none" => Ok(proto::ActivationSourceDisposition::None),
        "sacrifice" => Ok(proto::ActivationSourceDisposition::Sacrifice),
        "exile" => Ok(proto::ActivationSourceDisposition::Exile),
        _ => Err(invalid_at(
            &statement.span,
            "source_disposition must be none, sacrifice, or exile",
        )),
    }
}

fn parse_state(block: &Statement, version: u32) -> Result<proto::StateDescriptor, ComplianceError> {
    let mut state = proto::StateDescriptor::default();
    for statement in children(block)? {
        match token_word(statement.head.first()) {
            Some("player") => state.players.push(parse_player(statement, version)?),
            Some("card" | "object") => state.objects.push(parse_object(statement)?),
            Some("zone") => {
                let (zone, objects) = parse_zone(statement)?;
                state.zones.push(zone);
                state.objects.extend(objects);
            }
            Some("mana") => state.mana_pools.push(parse_mana(statement)?),
            Some("turn") => state.turn = Some(parse_turn(statement)?),
            Some("priority") => state.priority = Some(parse_priority(statement)?),
            Some("stack") => state.stack = Some(parse_stack(statement)?),
            Some("combat") => state.combat = Some(parse_combat(statement)?),
            Some(name) => {
                return Err(invalid_at(
                    &statement.span,
                    format!("unsupported state declaration {name}"),
                ));
            }
            None => {
                return Err(invalid_at(
                    &statement.span,
                    "state declaration requires a name",
                ));
            }
        }
    }
    Ok(state)
}

fn parse_zone(
    statement: &Statement,
) -> Result<(proto::ZoneDescriptor, Vec<proto::ObjectDescriptor>), ComplianceError> {
    let order_token = statement
        .head
        .last()
        .and_then(|token| token.value.text())
        .ok_or_else(|| invalid_at(&statement.span, "zone declaration requires an order"))?;
    let order = match order_token {
        "unordered" => proto::ZoneOrder::Unordered,
        "bottom_to_top" => proto::ZoneOrder::BottomToTop,
        "top_to_bottom" => proto::ZoneOrder::TopToBottom,
        "cyclic" => proto::ZoneOrder::Cyclic,
        _ => return Err(invalid_at(&statement.span, "unknown zone order")),
    };
    let zone = parse_zone_ref(
        &statement.head[1..statement.head.len().saturating_sub(1)],
        statement,
    )?;
    let mut objects = Vec::new();
    let mut aliases = Vec::new();
    for child in children(statement)? {
        if !matches!(token_word(child.head.first()), Some("card" | "object")) {
            return Err(invalid_at(
                &child.span,
                "zone blocks contain only card or object declarations",
            ));
        }
        let mut object = parse_object(child)?;
        if object.zone.is_some() {
            return Err(invalid_at(
                &child.span,
                "an object in a zone block cannot declare another zone",
            ));
        }
        object.zone = Some(zone.clone());
        if object.owner.is_empty()
            && let Some(player) = &zone.player
        {
            object.owner.clone_from(player);
        }
        aliases.push(object.alias.clone());
        objects.push(object);
    }
    Ok((
        proto::ZoneDescriptor {
            zone: Some(zone),
            order: order.into(),
            objects: aliases,
            ..proto::ZoneDescriptor::default()
        },
        objects,
    ))
}

fn parse_lights(values: &[Token], field: &Statement) -> Result<Vec<u32>, ComplianceError> {
    list_items(values, field)?
        .iter()
        .map(|item| {
            u32::try_from(single_integer(item, field)?)
                .ok()
                .filter(|number| (1..=6).contains(number))
                .ok_or_else(|| invalid_at(&field.span, "a lit number is from 1 to 6"))
        })
        .collect()
}

fn parse_player(
    statement: &Statement,
    version: u32,
) -> Result<proto::PlayerDescriptor, ComplianceError> {
    let player = token_word(statement.head.get(1))
        .ok_or_else(|| invalid_at(&statement.span, "player declaration requires a label"))?;
    let mut descriptor = proto::PlayerDescriptor {
        player: player.to_owned(),
        ..proto::PlayerDescriptor::default()
    };
    for field in children(statement)? {
        let (name, values) = assignment(field)?;
        match name {
            "life" => descriptor.life = single_integer(values, field)?,
            "counters" => descriptor.counters = parse_counters(values, field)?,
            "participation" => {
                descriptor.participation =
                    participation(single_word(values, field)?, field)?.into();
            }
            "decision_authority" => {
                single_word(values, field)?.clone_into(&mut descriptor.decision_authority);
            }
            "lands_played" => {
                turn_usage(&mut descriptor).lands_played = single_integer(values, field)?;
            }
            "cards_drawn" => {
                turn_usage(&mut descriptor).cards_drawn = single_integer(values, field)?;
            }
            "outside_game" if version == 5 => {
                descriptor.outside_game_definitions = list_items(values, field)?
                    .iter()
                    .map(|item| parse_player_oracle_ref(item, field))
                    .collect::<Result<_, _>>()?;
            }
            "outside_game" => descriptor.outside_game = string_list(values, field)?,
            "companion" if version == 5 => {
                descriptor.companion_definition = Some(parse_player_oracle_ref(values, field)?);
            }
            "companion" => descriptor.companion = Some(single_string(values, field)?.to_owned()),
            "companion_deck_minimum" => {
                descriptor.companion_deck_minimum = u32::try_from(single_integer(values, field)?)
                    .map_err(|_| {
                    invalid_at(&field.span, "companion minimum must be nonnegative")
                })?;
            }
            "spells_cast" => {
                turn_usage(&mut descriptor).spells_cast = single_integer(values, field)?;
            }
            "attacks_declared" => {
                turn_usage(&mut descriptor).attacks_declared = single_integer(values, field)?;
            }
            _ => {
                return Err(invalid_at(
                    &field.span,
                    format!("unsupported player field {name}"),
                ));
            }
        }
    }
    Ok(descriptor)
}

fn turn_usage(player: &mut proto::PlayerDescriptor) -> &mut proto::TurnUsage {
    player
        .turn_usage
        .get_or_insert_with(proto::TurnUsage::default)
}

fn parse_object(statement: &Statement) -> Result<proto::ObjectDescriptor, ComplianceError> {
    let definition = if token_word(statement.head.get(1)) == Some("oracle") {
        parse_oracle_id(statement.head.get(2), statement)?
    } else {
        parse_definition_ref(statement.head.get(1), statement)?
    };
    let alias_index = statement
        .head
        .iter()
        .position(|token| token_word(Some(token)) == Some("as"));
    let alias = alias_index
        .and_then(|index| token_alias(statement.head.get(index + 1)))
        .ok_or_else(|| invalid_at(&statement.span, "object declaration requires as $alias"))?;
    let mut object = proto::ObjectDescriptor {
        alias: alias.to_owned(),
        definition: Some(definition),
        role: proto::ObjectRole::ZoneCard.into(),
        face: Some(proto::FaceDescriptor {
            face: "front".to_owned(),
            orientation: "normal".to_owned(),
            ..proto::FaceDescriptor::default()
        }),
        ..proto::ObjectDescriptor::default()
    };
    for field in statement.children.as_deref().unwrap_or_default() {
        let (name, values) = assignment(field)?;
        match name {
            "owner" => single_word(values, field)?.clone_into(&mut object.owner),
            "commander" => object.commander = Some(single_word(values, field)?.to_owned()),
            "controller" => {
                single_word(values, field)?.clone_into(&mut object.controller);
            }
            "zone" => object.zone = Some(parse_zone_ref(values, field)?),
            "role" => object.role = object_role(single_word(values, field)?, field)?.into(),
            "tapped" => object.tapped = boolean(values, field)?,
            "phased_out" => object.phased_out = boolean(values, field)?,
            "damage" => object.damage = single_integer(values, field)?,
            "counters" => object.counters = parse_counters(values, field)?,
            "lights" => object.attraction_lights = parse_lights(values, field)?,
            "agenda" => object.agenda = string_list(values, field)?,
            "controlled_since" => object.controlled_since = controlled_since(values, field)?,
            "face" => {
                scalar_text(values, field)?
                    .clone_into(&mut object.face.as_mut().expect("face").face);
            }
            _ => {
                return Err(invalid_at(
                    &field.span,
                    format!("unsupported object field {name}"),
                ));
            }
        }
    }
    Ok(object)
}

fn controlled_since(tokens: &[Token], statement: &Statement) -> Result<i64, ComplianceError> {
    if token_word(tokens.first()) == Some("before_current_turn") && tokens.len() == 1 {
        return Ok(-1);
    }
    single_integer(tokens, statement)
}

fn parse_counters(
    tokens: &[Token],
    statement: &Statement,
) -> Result<Vec<proto::Counter>, ComplianceError> {
    map_items(tokens, statement)?
        .into_iter()
        .map(|entry| {
            if entry.len() != 3 || !matches!(entry[1].value, TokenValue::Symbol(":")) {
                return Err(invalid_at(
                    &statement.span,
                    "counter entry requires kind: amount",
                ));
            }
            Ok(proto::Counter {
                kind: token_string(entry.first())
                    .or_else(|| token_word(entry.first()))
                    .ok_or_else(|| invalid_at(&statement.span, "counter kind must be a name"))?
                    .to_owned(),
                amount: token_integer(entry.get(2)).ok_or_else(|| {
                    invalid_at(&statement.span, "counter amount must be an integer")
                })?,
            })
        })
        .collect()
}

/// Read the short form of declared mana. The mana expires at the end of the
/// current step, as rule 106.4 states.
fn parse_mana(statement: &Statement) -> Result<proto::ManaPoolDescriptor, ComplianceError> {
    let player = token_word(statement.head.get(1))
        .ok_or_else(|| invalid_at(&statement.span, "mana declaration requires a player"))?;
    let equals = statement
        .head
        .iter()
        .position(|token| matches!(token.value, TokenValue::Symbol("=" | "+=")))
        .ok_or_else(|| invalid_at(&statement.span, "mana declaration requires = or +="))?;
    let values = &statement.head[equals + 1..];
    let mut units = Vec::new();
    if values
        .first()
        .is_some_and(|token| matches!(token.value, TokenValue::Symbol("{")))
    {
        for entry in map_items(values, statement)? {
            let kind = mana_kind(token_word(entry.first()), statement)?;
            let amount = token_integer(entry.get(2))
                .ok_or_else(|| invalid_at(&statement.span, "mana map amount must be an integer"))?;
            if amount != 0 {
                units.push(proto::ManaUnit {
                    kind: kind.into(),
                    amount,
                    expires: proto::ManaExpiry::Step.into(),
                    ..proto::ManaUnit::default()
                });
            }
        }
    } else if values.len() >= 2 {
        units.push(proto::ManaUnit {
            kind: mana_kind(token_word(values.first()), statement)?.into(),
            amount: token_integer(values.get(1))
                .ok_or_else(|| invalid_at(&statement.span, "mana amount must be an integer"))?,
            expires: proto::ManaExpiry::Step.into(),
            ..proto::ManaUnit::default()
        });
    } else {
        return Err(invalid_at(&statement.span, "invalid mana declaration"));
    }
    Ok(proto::ManaPoolDescriptor {
        player: player.to_owned(),
        units,
    })
}

fn parse_turn(statement: &Statement) -> Result<proto::TurnDescriptor, ComplianceError> {
    let mut turn = proto::TurnDescriptor::default();
    for field in children(statement)? {
        let (name, values) = assignment(field)?;
        match name {
            "number" => turn.number = unsigned_u64(single_integer(values, field)?, field)?,
            "active" => single_word(values, field)?.clone_into(&mut turn.active_player),
            "phase" => turn.phase = phase(single_word(values, field)?, field)?.into(),
            "step" => turn.step = step(single_word(values, field)?, field)?.into(),
            "cleanup_iteration" => {
                turn.cleanup_iteration = unsigned(single_integer(values, field)?, field)?;
            }
            "upcoming" => turn.upcoming_players = word_list(values, field)?,
            _ => {
                return Err(invalid_at(
                    &field.span,
                    format!("unsupported turn field {name}"),
                ));
            }
        }
    }
    Ok(turn)
}

fn parse_priority(statement: &Statement) -> Result<proto::PriorityDescriptor, ComplianceError> {
    let mut priority = proto::PriorityDescriptor {
        available: true,
        ..proto::PriorityDescriptor::default()
    };
    for field in children(statement)? {
        let (name, values) = assignment(field)?;
        match name {
            "holder" => priority.holder = Some(single_word(values, field)?.to_owned()),
            "started_with" => priority.started_with = Some(single_word(values, field)?.to_owned()),
            "passed" => priority.passed = word_list(values, field)?,
            "available" => priority.available = boolean(values, field)?,
            _ => {
                return Err(invalid_at(
                    &field.span,
                    format!("unsupported priority field {name}"),
                ));
            }
        }
    }
    Ok(priority)
}

fn parse_stack(statement: &Statement) -> Result<proto::StackDescriptor, ComplianceError> {
    let mut stack = proto::StackDescriptor::default();
    for field in children(statement)? {
        let (name, values) = assignment(field)?;
        match name {
            "objects" | "objects_bottom_to_top" => {
                stack.objects_bottom_to_top = alias_list(values, field)?;
            }
            "resolving" => stack.resolving = Some(single_alias(values, field)?.to_owned()),
            "pending_triggers" => stack.pending_triggers = alias_list(values, field)?,
            _ => {
                return Err(invalid_at(
                    &field.span,
                    format!("unsupported stack field {name}"),
                ));
            }
        }
    }
    Ok(stack)
}

fn parse_combat(statement: &Statement) -> Result<proto::CombatDescriptor, ComplianceError> {
    let mut combat = proto::CombatDescriptor {
        present: true,
        ..proto::CombatDescriptor::default()
    };
    for field in children(statement)? {
        let (name, values) = assignment(field)?;
        match name {
            "present" => combat.present = boolean(values, field)?,
            "stage" => {
                combat.stage = combat_stage(single_word(values, field)?, field)?.into();
            }
            "attacking_players" => combat.attacking_players = word_list(values, field)?,
            "defending_players" => combat.defending_players = word_list(values, field)?,
            "damage_step" => {
                combat.damage_step = damage_step(single_word(values, field)?, field)?.into();
            }
            _ => {
                return Err(invalid_at(
                    &field.span,
                    format!("unsupported combat field {name}"),
                ));
            }
        }
    }
    Ok(combat)
}

fn parse_actions(block: &Statement, version: u32) -> Result<Vec<proto::Action>, ComplianceError> {
    children(block)?
        .iter()
        .map(|statement| parse_action(statement, version))
        .collect()
}

fn parse_action(statement: &Statement, version: u32) -> Result<proto::Action, ComplianceError> {
    let mut cursor = Cursor::new(&statement.head, &statement.span);
    let label = if cursor.word_at(1) == Some(":") {
        let label = cursor.word()?.to_owned();
        cursor.symbol(":")?;
        Some(label)
    } else {
        None
    };
    if matches!(cursor.peek_word(), Some("disconnect" | "resend")) {
        let directive = cursor.peek_word().expect("matched directive");
        return Err(invalid_at(
            &statement.span,
            format!("runner directive {directive} was removed in compliance language version 2"),
        ));
    }
    if matches!(cursor.peek_word(), Some("checkpoint" | "assert_replay")) {
        return parse_runner_action(statement, cursor, label);
    }
    let actor = cursor.word()?.to_owned();
    let verb = cursor.word()?.to_owned();
    let kind = match verb.as_str() {
        "cast" => proto::action::Kind::Cast(parse_cast(statement, &mut cursor)?),
        "activate" => {
            proto::action::Kind::Activate(parse_activate(statement, &mut cursor, version)?)
        }
        "attack" => proto::action::Kind::DeclareAttackers(parse_attack(&mut cursor)?),
        "block" => proto::action::Kind::DeclareBlockers(parse_block(&mut cursor)?),
        "play" => {
            let mut object = cursor.object_ref()?;
            if cursor.peek_word() == Some("face") {
                cursor.expect_word("face")?;
                cursor.expect_word("back")?;
                object.push_str("#back");
            }
            proto::action::Kind::Play(proto::PlayAction { object })
        }
        "keep" => {
            cursor.expect_word("opening_hand")?;
            proto::action::Kind::KeepOpeningHand(proto::KeepOpeningHandAction {})
        }
        "mulligan" => proto::action::Kind::Mulligan(proto::MulliganAction {}),
        "concede" => proto::action::Kind::Concede(proto::ConcedeAction {}),
        "begin_cast" => proto::action::Kind::BeginCast(proto::BeginCastAction {
            object: cursor.object_ref()?,
        }),
        "cancel" => {
            cursor.expect_word("decision")?;
            proto::action::Kind::CancelDecision(proto::CancelDecisionAction {})
        }
        "pass" => {
            cursor.expect_word("priority")?;
            proto::action::Kind::PassPriority(proto::PassPriorityAction {})
        }
        "take" => {
            cursor.expect_word("special_action")?;
            proto::action::Kind::TakeSpecialAction(proto::TakeSpecialActionAction {})
        }
        "payment" => proto::action::Kind::ChoosePayment(payment::parse_payment(&mut cursor)?),
        "variables" => {
            proto::action::Kind::ChooseVariables(action_values::variables(&mut cursor, statement)?)
        }
        "assign" => proto::action::Kind::AssignCombatDamage(parse_damage(&mut cursor)?),
        "choose" => proto::action::Kind::Choose(parse_general_choice(&mut cursor)?),
        _ => {
            return Err(invalid_at(
                &statement.span,
                format!("unsupported action {verb}"),
            ));
        }
    };
    cursor.finish()?;
    Ok(proto::Action {
        label,
        actor: Some(actor),
        kind: Some(kind),
    })
}

fn parse_activate(
    statement: &Statement,
    cursor: &mut Cursor<'_>,
    version: u32,
) -> Result<proto::ActivateAction, ComplianceError> {
    let source = cursor.alias()?.to_owned();
    cursor.expect_word("ability")?;
    let kind = match cursor.word()? {
        "printed" => {
            let ordinal = u32::try_from(cursor.integer()?)
                .ok()
                .filter(|ordinal| *ordinal > 0)
                .ok_or_else(|| {
                    invalid_at(cursor.span(), "printed ability ordinal must be positive")
                })?;
            proto::ability_reference::Kind::Printed(proto::PrintedAbility {
                face: None,
                ordinal,
            })
        }
        "granted" if version == 5 => {
            let effect = cursor.alias()?.to_owned();
            cursor.expect_word("slot")?;
            let slot = u32::try_from(cursor.integer()?)
                .ok()
                .filter(|slot| *slot > 0)
                .ok_or_else(|| {
                    invalid_at(cursor.span(), "granted ability slot must be positive")
                })?;
            proto::ability_reference::Kind::Granted(proto::GrantedAbility { effect, slot })
        }
        "granted" => {
            return Err(invalid_at(
                cursor.span(),
                "granted abilities require compliance version 5",
            ));
        }
        _ => {
            return Err(invalid_at(
                cursor.span(),
                "expected printed or granted ability",
            ));
        }
    };
    let mut choices = proto::ChoiceSet::default();
    let mut hold = false;
    let mut created_alias = None;
    while !cursor.done() {
        match cursor.peek_word() {
            Some("targeting") if choices.target_groups.is_empty() => {
                cursor.expect_word("targeting")?;
                choices.target_groups.push(proto::TargetGroupChoice {
                    occurrence: 1,
                    targets: vec![cursor.target()?],
                    divisions: Vec::new(),
                });
            }
            Some("producing") if choices.choices.is_empty() => {
                cursor.expect_word("producing")?;
                choices.choices = action_values::produced_kinds(cursor)?;
            }
            Some("hold") if !hold => {
                cursor.expect_word("hold")?;
                hold = true;
            }
            Some("creating") if created_alias.is_none() => {
                cursor.expect_word("creating")?;
                created_alias = Some(cursor.alias()?.to_owned());
            }
            Some("choosing") if statement.children.is_some() => {
                cursor.expect_word("choosing")?;
                activation_choices::merge_mana_choice_and_payment(
                    &mut choices,
                    parse_choice_set(statement)?,
                )
                .map_err(|message| invalid_at(cursor.span(), message))?;
            }
            Some(value) => {
                return Err(invalid_at(
                    cursor.span(),
                    format!("unexpected activation clause {value}"),
                ));
            }
            None => return Err(invalid_at(cursor.span(), "unexpected activation token")),
        }
    }
    Ok(proto::ActivateAction {
        source,
        ability: Some(proto::AbilityReference { kind: Some(kind) }),
        choices: Some(choices),
        hold,
        created_alias,
    })
}

fn parse_cast(
    statement: &Statement,
    cursor: &mut Cursor<'_>,
) -> Result<proto::CastAction, ComplianceError> {
    let source = prepared::cast_source(cursor)?;
    let mut action = proto::CastAction {
        source: Some(source),
        ..proto::CastAction::default()
    };
    while !cursor.done() {
        match cursor.peek_word() {
            Some("face") => {
                cursor.expect_word("face")?;
                cursor.expect_word("back")?;
                let Some(proto::object_source_ref::Kind::Object(alias)) = action
                    .source
                    .as_mut()
                    .and_then(|source| source.kind.as_mut())
                else {
                    return Err(invalid_at(
                        cursor.span(),
                        "back-face cast needs an object alias",
                    ));
                };
                alias.push_str("#back");
            }
            Some("as") => {
                cursor.word()?;
                action.alias = Some(cursor.alias()?.to_owned());
            }
            Some("targeting") => {
                cursor.word()?;
                let target = cursor.target()?;
                action
                    .choices
                    .get_or_insert_with(proto::ChoiceSet::default)
                    .target_groups
                    .push(proto::TargetGroupChoice {
                        occurrence: 1,
                        targets: vec![target],
                        divisions: Vec::new(),
                    });
            }
            Some("hold") => {
                cursor.word()?;
                action.hold = true;
            }
            Some("choosing") if statement.children.is_some() => {
                cursor.word()?;
                action.choices = Some(activation_choices::keep_line_targets(
                    action.choices.take(),
                    parse_choice_set(statement)?,
                ));
            }
            Some(value) => {
                return Err(invalid_at(
                    cursor.span(),
                    format!("unexpected cast clause {value}"),
                ));
            }
            None => return Err(invalid_at(cursor.span(), "unexpected cast token")),
        }
    }
    Ok(action)
}

fn parse_choice_set(statement: &Statement) -> Result<proto::ChoiceSet, ComplianceError> {
    let mut choices = proto::ChoiceSet::default();
    for choice in children(statement)? {
        let (name, values) = assignment(choice)?;
        match name {
            "choice" => {
                let occurrence = token_integer(choice.head.get(1))
                    .ok_or_else(|| invalid_at(&choice.span, "choice requires an occurrence"))?;
                choices.choices.push(proto::ChoiceValue {
                    occurrence: unsigned(occurrence, choice)?,
                    label: None,
                    value: Some(action_values::parse_value(values, choice)?),
                });
            }
            "mode_group" => {
                let occurrence = unsigned(
                    token_integer(choice.head.get(1)).ok_or_else(|| {
                        invalid_at(&choice.span, "mode group requires an occurrence")
                    })?,
                    choice,
                )?;
                let modes = list_items(values, choice)?
                    .into_iter()
                    .map(|item| parse_mode(&item, choice))
                    .collect::<Result<Vec<_>, _>>()?;
                choices
                    .mode_groups
                    .push(proto::ModeGroupChoice { occurrence, modes });
            }
            "target_group" => {
                let occurrence = unsigned(
                    token_integer(choice.head.get(1)).ok_or_else(|| {
                        invalid_at(&choice.span, "target group requires an occurrence")
                    })?,
                    choice,
                )?;
                let targets = list_items(values, choice)?
                    .into_iter()
                    .map(|item| parse_target_tokens(&item, choice))
                    .collect::<Result<Vec<_>, _>>()?;
                choices.target_groups.push(proto::TargetGroupChoice {
                    occurrence,
                    targets,
                    divisions: Vec::new(),
                });
            }
            "divisions" => {
                let occurrence = unsigned(
                    token_integer(choice.head.get(1)).ok_or_else(|| {
                        invalid_at(&choice.span, "divisions requires an occurrence")
                    })?,
                    choice,
                )?;
                let divisions = list_items(values, choice)?
                    .into_iter()
                    .map(|item| single_integer(&item, choice))
                    .collect::<Result<Vec<_>, _>>()?;
                let Some(group) = choices
                    .target_groups
                    .iter_mut()
                    .find(|group| group.occurrence == occurrence)
                else {
                    return Err(invalid_at(
                        &choice.span,
                        "divisions require a matching target group",
                    ));
                };
                if !group.divisions.is_empty() {
                    return Err(invalid_at(
                        &choice.span,
                        "target group divisions were assigned more than once",
                    ));
                }
                group.divisions = divisions;
            }
            "variable" => {
                let variable = token_word(choice.head.get(1))
                    .ok_or_else(|| invalid_at(&choice.span, "variable requires a name"))?;
                choices.variables.push(proto::VariableChoice {
                    variable: variable.to_owned(),
                    value: single_integer(values, choice)?,
                });
            }
            "sacrifice" | "exile" | "discard" => {
                let object = single_alias(values, choice)?.to_owned();
                choices
                    .payment
                    .get_or_insert_with(proto::PaymentChoice::default)
                    .sacrifices
                    .push(object);
            }
            "return" => {
                let objects = list_items(values, choice)?
                    .iter()
                    .map(|item| single_alias(item, choice).map(str::to_owned))
                    .collect::<Result<Vec<_>, _>>()?;
                choices
                    .payment
                    .get_or_insert_with(proto::PaymentChoice::default)
                    .sacrifices
                    .extend(objects);
            }
            _ => {
                return Err(invalid_at(
                    &choice.span,
                    format!("unsupported choice clause {name}"),
                ));
            }
        }
    }
    Ok(choices)
}

fn parse_attack(cursor: &mut Cursor<'_>) -> Result<proto::DeclareAttackersAction, ComplianceError> {
    let (attackers, attacker_defenders) = attack_defenders::attacker_list(cursor)?;
    cursor.expect_word("at")?;
    let defender = Some(cursor.target()?);
    let mut bands = Vec::new();
    while cursor.peek_word() == Some("band") {
        cursor.expect_word("band")?;
        bands.push(proto::AttackBandAction {
            attackers: cursor.alias_list()?,
        });
    }
    let hold = if cursor.peek_word() == Some("hold") {
        cursor.expect_word("hold")?;
        true
    } else {
        false
    };
    Ok(proto::DeclareAttackersAction {
        attacker_defenders,
        attackers,
        defender,
        bands,
        hold,
    })
}

fn parse_block(cursor: &mut Cursor<'_>) -> Result<proto::DeclareBlockersAction, ComplianceError> {
    let mut blocks = Vec::new();
    cursor.symbol("[")?;
    while !cursor.peek_symbol("]") {
        let blocker = cursor.alias()?.to_owned();
        cursor.symbol("->")?;
        let attacker = cursor.alias()?.to_owned();
        blocks.push(proto::BlockAssignment { blocker, attacker });
        if cursor.peek_symbol(",") {
            cursor.symbol(",")?;
        } else {
            break;
        }
    }
    cursor.symbol("]")?;
    Ok(proto::DeclareBlockersAction { blocks })
}

fn parse_damage(
    cursor: &mut Cursor<'_>,
) -> Result<proto::AssignCombatDamageAction, ComplianceError> {
    cursor.expect_word("combat_damage")?;
    cursor.expect_word("from")?;
    let source = cursor.alias()?.to_owned();
    cursor.symbol("=")?;
    cursor.symbol("[")?;
    let mut assignments = Vec::new();
    while !cursor.peek_symbol("]") {
        let recipient = cursor.target()?;
        cursor.symbol(":")?;
        let amount = cursor.integer()?;
        assignments.push(proto::DamageAssignment {
            source: source.clone(),
            recipient: Some(recipient),
            amount,
        });
        if cursor.peek_symbol(",") {
            cursor.symbol(",")?;
        } else {
            break;
        }
    }
    cursor.symbol("]")?;
    Ok(proto::AssignCombatDamageAction { assignments })
}

fn parse_general_choice(
    cursor: &mut Cursor<'_>,
) -> Result<proto::GeneralChoiceAction, ComplianceError> {
    cursor.expect_word("for")?;
    let source = cursor.object_ref()?;
    cursor.expect_word("choice")?;
    let occurrence = unsigned(
        cursor.integer()?,
        &Statement {
            head: Vec::new(),
            children: None,
            span: cursor.span().clone(),
        },
    )?;
    cursor.symbol("=")?;
    let remaining = cursor.remaining();
    let statement = Statement {
        head: remaining.to_vec(),
        children: None,
        span: cursor.span().clone(),
    };
    let value = action_values::parse_value(remaining, &statement)?;
    cursor.consume_remaining();
    Ok(proto::GeneralChoiceAction {
        source,
        occurrence,
        value: Some(value),
    })
}

fn parse_runner_action(
    statement: &Statement,
    mut cursor: Cursor<'_>,
    label: Option<String>,
) -> Result<proto::Action, ComplianceError> {
    let directive = match cursor.word()? {
        "checkpoint" => proto::runner_directive::Kind::Checkpoint(true),
        "assert_replay" => proto::runner_directive::Kind::AssertReplay(true),
        _ => return Err(invalid_at(&statement.span, "unknown runner directive")),
    };
    cursor.finish()?;
    Ok(proto::Action {
        label,
        actor: None,
        kind: Some(proto::action::Kind::Runner(proto::RunnerDirective {
            kind: Some(directive),
        })),
    })
}

fn parse_mode(tokens: &[Token], statement: &Statement) -> Result<proto::ModeRef, ComplianceError> {
    let kind = if tokens.len() == 2 && token_word(tokens.first()) == Some("mode") {
        proto::mode_ref::Kind::Ordinal(unsigned(
            token_integer(tokens.get(1))
                .ok_or_else(|| invalid_at(&statement.span, "mode ordinal must be an integer"))?,
            statement,
        )?)
    } else if tokens.len() == 1 {
        proto::mode_ref::Kind::LocalAlias(
            token_definition(tokens.first())
                .ok_or_else(|| invalid_at(&statement.span, "invalid mode reference"))?
                .to_owned(),
        )
    } else {
        return Err(invalid_at(&statement.span, "invalid mode reference"));
    };
    Ok(proto::ModeRef { kind: Some(kind) })
}

fn parse_target_tokens(
    tokens: &[Token],
    statement: &Statement,
) -> Result<proto::TargetRef, ComplianceError> {
    if tokens.len() != 1 {
        return Err(invalid_at(&statement.span, "invalid target reference"));
    }
    let kind = if let Some(alias) = token_alias(tokens.first()) {
        proto::target_ref::Kind::Object(alias.to_owned())
    } else if let Some(player) = token_word(tokens.first()) {
        proto::target_ref::Kind::Player(player.to_owned())
    } else {
        return Err(invalid_at(&statement.span, "invalid target reference"));
    };
    Ok(proto::TargetRef { kind: Some(kind) })
}

pub(crate) fn hash_definitions(definitions: &[proto::LocalDefinition]) -> Vec<u8> {
    let mut hash = Sha256::new();
    for definition in definitions {
        let bytes = definition.encode_to_vec();
        hash.update(u64::try_from(bytes.len()).unwrap_or(u64::MAX).to_le_bytes());
        hash.update(bytes);
    }
    hash.finalize().to_vec()
}

fn children(statement: &Statement) -> Result<&[Statement], ComplianceError> {
    statement
        .children
        .as_deref()
        .ok_or_else(|| invalid_at(&statement.span, "expected a block"))
}

fn assignment(statement: &Statement) -> Result<(&str, &[Token]), ComplianceError> {
    let name = token_word(statement.head.first())
        .ok_or_else(|| invalid_at(&statement.span, "assignment requires a field name"))?;
    let equals = statement
        .head
        .iter()
        .position(|token| matches!(token.value, TokenValue::Symbol("=")))
        .ok_or_else(|| invalid_at(&statement.span, "assignment requires ="))?;
    if equals == 0 || equals + 1 == statement.head.len() {
        return Err(invalid_at(&statement.span, "assignment requires a value"));
    }
    Ok((name, &statement.head[equals + 1..]))
}

fn single_word<'a>(tokens: &'a [Token], statement: &Statement) -> Result<&'a str, ComplianceError> {
    if tokens.len() == 1 {
        token_word(tokens.first())
            .ok_or_else(|| invalid_at(&statement.span, "expected a bare identifier"))
    } else {
        Err(invalid_at(&statement.span, "expected one identifier"))
    }
}

fn single_string<'a>(
    tokens: &'a [Token],
    statement: &Statement,
) -> Result<&'a str, ComplianceError> {
    if tokens.len() == 1 {
        token_string(tokens.first()).ok_or_else(|| invalid_at(&statement.span, "expected a string"))
    } else {
        Err(invalid_at(&statement.span, "expected one string"))
    }
}

fn single_alias<'a>(
    tokens: &'a [Token],
    statement: &Statement,
) -> Result<&'a str, ComplianceError> {
    if tokens.len() == 1 {
        token_alias(tokens.first())
            .ok_or_else(|| invalid_at(&statement.span, "expected an object alias"))
    } else {
        Err(invalid_at(&statement.span, "expected one object alias"))
    }
}

fn single_integer(tokens: &[Token], statement: &Statement) -> Result<i64, ComplianceError> {
    if tokens.len() == 1 {
        token_integer(tokens.first())
            .ok_or_else(|| invalid_at(&statement.span, "expected an integer"))
    } else {
        Err(invalid_at(&statement.span, "expected one integer"))
    }
}

fn scalar_text<'a>(tokens: &'a [Token], statement: &Statement) -> Result<&'a str, ComplianceError> {
    if tokens.len() != 1 {
        return Err(invalid_at(&statement.span, "expected one scalar"));
    }
    token_word(tokens.first())
        .or_else(|| token_string(tokens.first()))
        .ok_or_else(|| invalid_at(&statement.span, "expected text"))
}

fn boolean(tokens: &[Token], statement: &Statement) -> Result<bool, ComplianceError> {
    match single_word(tokens, statement)? {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(invalid_at(&statement.span, "expected true or false")),
    }
}

fn string_list(tokens: &[Token], statement: &Statement) -> Result<Vec<String>, ComplianceError> {
    list_items(tokens, statement)?
        .into_iter()
        .map(|item| single_string(&item, statement).map(str::to_owned))
        .collect()
}

fn word_list(tokens: &[Token], statement: &Statement) -> Result<Vec<String>, ComplianceError> {
    list_items(tokens, statement)?
        .into_iter()
        .map(|item| {
            single_word(&item, statement)
                .or_else(|_| single_string(&item, statement))
                .map(str::to_owned)
        })
        .collect()
}

fn alias_list(tokens: &[Token], statement: &Statement) -> Result<Vec<String>, ComplianceError> {
    list_items(tokens, statement)?
        .into_iter()
        .map(|item| single_alias(&item, statement).map(str::to_owned))
        .collect()
}

fn color_list(tokens: &[Token], statement: &Statement) -> Result<Vec<i32>, ComplianceError> {
    list_items(tokens, statement)?
        .into_iter()
        .map(|item| color(token_word(item.first()), statement).map(Into::into))
        .collect()
}

fn list_items(tokens: &[Token], statement: &Statement) -> Result<Vec<Vec<Token>>, ComplianceError> {
    split_delimited(tokens, "[", "]", ",", statement)
}

fn map_items(tokens: &[Token], statement: &Statement) -> Result<Vec<Vec<Token>>, ComplianceError> {
    split_delimited(tokens, "{", "}", ",", statement)
}

fn split_delimited(
    tokens: &[Token],
    open: &str,
    close: &str,
    separator: &str,
    statement: &Statement,
) -> Result<Vec<Vec<Token>>, ComplianceError> {
    if !matches!(tokens.first().map(|token| &token.value), Some(TokenValue::Symbol(value)) if *value == open)
        || !matches!(tokens.last().map(|token| &token.value), Some(TokenValue::Symbol(value)) if *value == close)
    {
        return Err(invalid_at(
            &statement.span,
            format!("expected {open}{close} collection"),
        ));
    }
    let mut output = Vec::new();
    let mut current = Vec::new();
    for token in &tokens[1..tokens.len() - 1] {
        if matches!(&token.value, TokenValue::Symbol(value) if *value == separator) {
            if current.is_empty() {
                return Err(invalid_at(&token.span, "empty collection item"));
            }
            output.push(std::mem::take(&mut current));
        } else {
            current.push(token.clone());
        }
    }
    if !current.is_empty() {
        output.push(current);
    }
    Ok(output)
}

fn unsigned(value: i64, statement: &Statement) -> Result<u32, ComplianceError> {
    u32::try_from(value)
        .map_err(|_| invalid_at(&statement.span, "value must fit an unsigned 32-bit integer"))
}

fn unsigned_u64(value: i64, statement: &Statement) -> Result<u64, ComplianceError> {
    u64::try_from(value).map_err(|_| invalid_at(&statement.span, "value must be nonnegative"))
}

fn token_word(token: Option<&Token>) -> Option<&str> {
    match token?.value {
        TokenValue::Word(ref value) => Some(value),
        TokenValue::Symbol(value) => Some(value),
        _ => None,
    }
}
fn token_string(token: Option<&Token>) -> Option<&str> {
    match token?.value {
        TokenValue::String(ref value) => Some(value),
        _ => None,
    }
}
fn token_alias(token: Option<&Token>) -> Option<&str> {
    match token?.value {
        TokenValue::Alias(ref value) => Some(value),
        _ => None,
    }
}
fn token_definition(token: Option<&Token>) -> Option<&str> {
    match token?.value {
        TokenValue::Definition(ref value) => Some(value),
        _ => None,
    }
}
fn token_integer(token: Option<&Token>) -> Option<i64> {
    match token?.value {
        TokenValue::Integer(value) => Some(value),
        _ => None,
    }
}

fn words(statement: Option<&Statement>) -> Vec<&str> {
    statement.map_or_else(Vec::new, Statement::words)
}
fn color(value: Option<&str>, statement: &Statement) -> Result<proto::Color, ComplianceError> {
    match value {
        Some("white") => Ok(proto::Color::White),
        Some("blue") => Ok(proto::Color::Blue),
        Some("black") => Ok(proto::Color::Black),
        Some("red") => Ok(proto::Color::Red),
        Some("green") => Ok(proto::Color::Green),
        _ => Err(invalid_at(&statement.span, "unknown color")),
    }
}
fn basic_land_type(
    value: Option<&str>,
    statement: &Statement,
) -> Result<proto::BasicLandType, ComplianceError> {
    match value {
        Some("plains") => Ok(proto::BasicLandType::Plains),
        Some("island") => Ok(proto::BasicLandType::Island),
        Some("swamp") => Ok(proto::BasicLandType::Swamp),
        Some("mountain") => Ok(proto::BasicLandType::Mountain),
        Some("forest") => Ok(proto::BasicLandType::Forest),
        _ => Err(invalid_at(&statement.span, "unknown basic land type")),
    }
}
fn mana_kind(
    value: Option<&str>,
    statement: &Statement,
) -> Result<proto::ManaKind, ComplianceError> {
    match value {
        Some("white") => Ok(proto::ManaKind::White),
        Some("blue") => Ok(proto::ManaKind::Blue),
        Some("black") => Ok(proto::ManaKind::Black),
        Some("red") => Ok(proto::ManaKind::Red),
        Some("green") => Ok(proto::ManaKind::Green),
        Some("colorless") => Ok(proto::ManaKind::Colorless),
        Some("generic") => Ok(proto::ManaKind::Generic),
        Some("snow") => Ok(proto::ManaKind::Snow),
        Some("variable") => Ok(proto::ManaKind::Variable),
        _ => Err(invalid_at(&statement.span, "unknown mana kind")),
    }
}
fn participation(
    value: &str,
    statement: &Statement,
) -> Result<proto::Participation, ComplianceError> {
    match value {
        "playing" => Ok(proto::Participation::Playing),
        "lost" => Ok(proto::Participation::Lost),
        "conceded" => Ok(proto::Participation::Conceded),
        "left" => Ok(proto::Participation::Left),
        _ => Err(invalid_at(&statement.span, "unknown participation")),
    }
}
fn object_role(value: &str, statement: &Statement) -> Result<proto::ObjectRole, ComplianceError> {
    match value {
        "zone_card" => Ok(proto::ObjectRole::ZoneCard),
        "permanent" => Ok(proto::ObjectRole::Permanent),
        "spell" => Ok(proto::ObjectRole::Spell),
        "stack_ability" => Ok(proto::ObjectRole::StackAbility),
        "emblem" => Ok(proto::ObjectRole::Emblem),
        _ => Err(invalid_at(&statement.span, "unknown object role")),
    }
}
fn zone_kind(value: &str, statement: &Statement) -> Result<proto::ZoneKind, ComplianceError> {
    match value {
        "library" => Ok(proto::ZoneKind::Library),
        "hand" => Ok(proto::ZoneKind::Hand),
        "battlefield" => Ok(proto::ZoneKind::Battlefield),
        "graveyard" => Ok(proto::ZoneKind::Graveyard),
        "stack" => Ok(proto::ZoneKind::Stack),
        "exile" => Ok(proto::ZoneKind::Exile),
        "command" => Ok(proto::ZoneKind::Command),
        "ante" => Ok(proto::ZoneKind::Ante),
        "scheme_deck" => Ok(proto::ZoneKind::SchemeDeck),
        "planar_deck" => Ok(proto::ZoneKind::PlanarDeck),
        "attraction_deck" => Ok(proto::ZoneKind::AttractionDeck),
        _ => Err(invalid_at(&statement.span, "unknown zone")),
    }
}
fn phase(value: &str, statement: &Statement) -> Result<proto::Phase, ComplianceError> {
    match value {
        "beginning" => Ok(proto::Phase::Beginning),
        "precombat_main" => Ok(proto::Phase::PrecombatMain),
        "combat" => Ok(proto::Phase::Combat),
        "postcombat_main" => Ok(proto::Phase::PostcombatMain),
        "ending" => Ok(proto::Phase::Ending),
        _ => Err(invalid_at(&statement.span, "unknown phase")),
    }
}
fn step(value: &str, statement: &Statement) -> Result<proto::Step, ComplianceError> {
    match value {
        "none" => Ok(proto::Step::None),
        "untap" => Ok(proto::Step::Untap),
        "upkeep" => Ok(proto::Step::Upkeep),
        "draw" => Ok(proto::Step::Draw),
        "beginning_of_combat" => Ok(proto::Step::BeginningOfCombat),
        "declare_attackers" => Ok(proto::Step::DeclareAttackers),
        "declare_blockers" => Ok(proto::Step::DeclareBlockers),
        "first_strike_combat_damage" => Ok(proto::Step::FirstStrikeCombatDamage),
        "combat_damage" => Ok(proto::Step::CombatDamage),
        "end_of_combat" => Ok(proto::Step::EndOfCombat),
        "end" => Ok(proto::Step::End),
        "cleanup" => Ok(proto::Step::Cleanup),
        _ => Err(invalid_at(&statement.span, "unknown step")),
    }
}

fn combat_stage(value: &str, statement: &Statement) -> Result<proto::CombatStage, ComplianceError> {
    match value {
        "beginning" => Ok(proto::CombatStage::Beginning),
        "attackers_declared" => Ok(proto::CombatStage::AttackersDeclared),
        "blockers_declared" => Ok(proto::CombatStage::BlockersDeclared),
        "damage" => Ok(proto::CombatStage::Damage),
        "complete" => Ok(proto::CombatStage::Complete),
        _ => Err(invalid_at(&statement.span, "unknown combat stage")),
    }
}

fn damage_step(
    value: &str,
    statement: &Statement,
) -> Result<proto::DamageStepKind, ComplianceError> {
    match value {
        "first_strike" => Ok(proto::DamageStepKind::FirstStrike),
        "regular" => Ok(proto::DamageStepKind::Regular),
        _ => Err(invalid_at(&statement.span, "unknown combat damage step")),
    }
}

fn invalid_at(span: &SourceSpan, reason: impl Into<String>) -> ComplianceError {
    ComplianceError::invalid(format!("{span}: {}", reason.into()))
}

#[cfg(test)]
#[path = "parse_tests_ordered_zones.rs"]
mod ordered_zone_tests;
#[cfg(test)]
#[path = "parse_tests_return_cost.rs"]
mod return_cost_tests;
#[cfg(test)]
#[path = "parse_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "parse_tests_granted.rs"]
mod parse_tests_granted;
