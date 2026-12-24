//! Read Cantrip assertion keys from decoded recipient observations.
use super::{
    ComplianceError, Expectation, FIRST, MANA_KINDS, PlayerId, Result, Scenario, bot_id,
    matching_permanents, permanent_name, pick, split_copy, stack_name, step_name,
};
use vizier_compliance::MAXIMUM_INPUT_BYTES;
use vizier_content_magic::{CREATURE_SUBTYPES, CounterKind, ManaColor, is_creature_subtype};
use vizier_magic::{
    CardPack, MagicView, PlayerView, VisibleDefender, VisiblePermanent, VisiblePermanentDetail,
    state::ZoneKind,
};

#[path = "scenario_observed_facts.rs"]
mod observed;
use observed::{fact, public_card_fact};

pub(super) fn validate(expectation: &Expectation) -> Result<()> {
    if super::audit::HiddenCheck::parse(&expectation.key).is_some()
        || super::audit::supports_delayed(&expectation.key)
        || super::audit::supports_history(&expectation.key)
        || super::audit::commander_metric(&expectation.key).is_some()
        || expectation.key == "Exile.FaceDown"
        || sideboard_key(&expectation.key).is_some()
        || super::combat::supports_cost_fact(&expectation.key)
        || super::client::supports(expectation)
        || super::audit::card_log_viewer(expectation).is_some()
        || battlefield_field(&expectation.key)
            .is_some_and(|(_, _, _, field)| field == "LastingRules")
    {
        return Ok(());
    }
    if expectation.value == "(absent)" {
        if named_battlefield_object(&expectation.key).is_some()
            || named_zone_card(&expectation.key).is_some()
            || public_card_field(&expectation.key)
                .is_some_and(|(_, _, _, _, field)| counter_kind(field).is_some())
            || matches!(
                player_key(&expectation.key),
                Some(
                    "Speed"
                        | "Status"
                        | "LostTo"
                        | "EnduringStory"
                        | "ManaFrom"
                        | "ControlledBy"
                        | "NextTurnControlledBy"
                )
            )
            || battlefield_field(&expectation.key).is_some_and(|(_, _, _, field)| {
                matches!(
                    field,
                    "Colors"
                        | "Colors.Count"
                        | "Keywords"
                        | "Subtypes"
                        | "Supertypes"
                        | "ProtectionFrom"
                        | "Power"
                        | "Toughness"
                        | "Loyalty"
                        | "AttachedTo"
                        | "FaceDown"
                        | "FaceDownName"
                        | "Transformed"
                        | "CantBeBlocked"
                        | "DoesntUntap"
                        | "BlockRestriction"
                        | "Suspected"
                        | "Prepared"
                        | "Saddled"
                        | "Solved"
                        | "GoadedBy"
                        | "Token"
                        | "ChosenColor"
                        | "ChosenSubtype"
                        | "ChosenPlayer"
                ) || counter_kind(field).is_some()
            })
        {
            return Ok(());
        }
        return Err(ComplianceError::unsupported(format!(
            "absence assertion at line {}",
            expectation.line
        )));
    }
    let key = expectation.key.as_str();
    if visibility_key(key).is_some() {
        return Ok(());
    }
    if matches!(
        key,
        "Turn"
            | "Step"
            | "ActivePlayer"
            | "PriorityPlayer"
            | "Stack"
            | "Stack.Count"
            | "Result"
            | "Exile"
            | "Exile.Count"
            | "Combat.Attackers"
            | "Combat.Blocks"
            | "Combat.Blockers"
            | "Combat.Attackers.Count"
            | "Combat.Blocks.Count"
            | "Combat.Blockers.Count"
    ) {
        return Ok(());
    }
    if stack_field(key).is_some_and(|(_, _, field)| {
        matches!(
            field,
            "FaceDown" | "FaceDownName" | "ManaValue" | "X" | "Prototyped"
        )
    }) {
        return Ok(());
    }
    let kind = player_key(key);
    if kind == Some("NextTurnControlledBy")
        && expectation.value.split(',').all(|part| {
            part.trim()
                .strip_suffix("+resolving")
                .and_then(bot_id)
                .is_some()
        })
    {
        return Ok(());
    }
    if matches!(
        kind,
        Some(
            "Life"
                | "Mana"
                | "ManaFrom"
                | "ControlledBy"
                | "LandsPlayed"
                | "Speed"
                | "EnduringStory"
                | "Poison"
                | "Energy"
                | "Status"
                | "LostTo"
                | "Battlefield"
                | "Battlefield.Count"
                | "PhasedOut"
                | "PhasedOut.Count"
                | "Graveyard"
                | "Graveyard.Count"
                | "Hand"
                | "Hand.Count"
                | "Library.Count"
                | "Command"
                | "Command.Count"
                | "Emblems.Count"
        )
    ) {
        return Ok(());
    }
    if public_card_field(key).is_some_and(|(_, _, _, _, field)| {
        matches!(
            field,
            "Power" | "Toughness" | "Colors" | "Colors.Count" | "Subtypes"
        ) || field.starts_with("Counters.") && counter_kind(field).is_some()
    }) {
        return Ok(());
    }
    if let Some((_, _, _, field)) = battlefield_field(key)
        && (matches!(
            field,
            "Power"
                | "Toughness"
                | "Tapped"
                | "Damage"
                | "SummoningSick"
                | "Colors"
                | "Colors.Count"
                | "Types"
                | "Supertypes"
                | "Subtypes"
                | "Keywords"
                | "Loyalty"
                | "ProtectionFrom"
                | "AttachedTo"
                | "Token"
                | "FaceDown"
                | "FaceDownName"
                | "Transformed"
                | "ManaValue"
                | "ChosenColor"
                | "ChosenSubtype"
                | "ChosenPlayer"
                | "CantBeBlocked"
                | "DoesntUntap"
                | "BlockRestriction"
                | "Suspected"
                | "Prepared"
                | "Saddled"
                | "Solved"
                | "Prototyped"
                | "FirstChosenSubtype"
                | "SecondChosenSubtype"
                | "GoadedBy"
        ) || counter_kind(field).is_some())
    {
        return Ok(());
    }
    Err(ComplianceError::unsupported(format!(
        "assertion {} at line {}",
        expectation.key, expectation.line,
    )))
}

pub(super) fn check(scenario: &mut Scenario, expectation: &Expectation) -> Result<()> {
    let key = expectation.key.as_str();
    if let Some(viewer) = super::audit::card_log_viewer(expectation) {
        return super::audit::check_card_log(scenario, viewer, expectation);
    }
    let actual = if let Some(check) = super::audit::HiddenCheck::parse(key) {
        check.read(&scenario.engine)?
    } else if super::audit::supports_delayed(key) {
        super::audit::delayed(&scenario.engine, key)?
    } else if super::client::supports(expectation) {
        super::client::read(scenario, expectation)?
    } else if let Some(mana) = super::payment::draft_mana(scenario, key)? {
        Some(mana)
    } else if let Some(life) = super::payment::draft_life(scenario, key)? {
        Some(life)
    } else if let Some(tapped) = super::payment::draft_tapped(scenario, key)? {
        Some(tapped)
    } else if super::combat::supports_cost_fact(key) {
        super::combat::cost_fact(scenario, key)?
    } else if stack_field(key)
        .is_some_and(|(_, _, property)| matches!(property, "ManaValue" | "Prototyped"))
        && let Some(value) = pending_prototype_fact(scenario, key)?
    {
        Some(value)
    } else if key.ends_with(".ManaValue") {
        mana_value(scenario, key)?
    } else if let Some((bot, "ControlledBy")) = key.split_once('.') {
        let player = PlayerId(bot_id(bot).expect("validated seat") as u32);
        let authority = scenario
            .engine
            .decision_authority_for(player)
            .ok_or_else(|| ComplianceError::invalid("authority asserted for a missing player"))?;
        (player != authority).then(|| format!("Bot{}", authority.0))
    } else if let Some((bot, "NextTurnControlledBy")) = key.split_once('.') {
        let player = PlayerId(bot_id(bot).expect("validated seat") as u32);
        let waiting = scenario
            .engine
            .pending_spell_resolution_controllers(player)
            .ok_or_else(|| ComplianceError::invalid("authority asserted for a missing player"))?;
        (!waiting.is_empty()).then(|| {
            waiting
                .into_iter()
                .map(|authority| format!("Bot{}+resolving", authority.0))
                .collect::<Vec<_>>()
                .join(", ")
        })
    } else if matches!(key, "Exile" | "Exile.FaceDown") {
        super::audit::exile(&scenario.engine, key == "Exile.FaceDown")?
    } else if let Some((player, kind, count_only)) = super::audit::card_observation_key(key) {
        let actual = super::audit::card_observations(scenario, player, kind, count_only)?;
        if actual.is_none() && expectation.value != "(absent)" {
            return Err(ComplianceError::unsupported(
                "no explicit card observation was recorded",
            ));
        }
        actual
    } else if let Some((player, name, metric)) = super::audit::commander_metric(key) {
        super::audit::commander_history(&scenario.engine, player, name, metric)?
    } else if super::audit::supports_history(key) {
        super::audit::history(&scenario.engine, key)?
    } else {
        recipient_fact(scenario, expectation)?
    };
    if expectation.value == "(absent)" && actual.is_none() {
        return Ok(());
    }
    let actual =
        actual.ok_or_else(|| ComplianceError::invalid(format!("no observation for {key}")))?;
    if expectation.value == "(absent)"
        || (items(&actual, key) == items(&expectation.value, key)) == expectation.negated
    {
        return Err(ComplianceError::invalid(format!(
            "expected {expectation}, observed {actual:?}"
        )));
    }
    Ok(())
}

fn pending_prototype_fact(scenario: &mut Scenario, key: &str) -> Result<Option<String>> {
    for &actor in scenario.seats {
        if let Some(value) = scenario
            .clients
            .read(&scenario.engine, actor, |recipient| {
                pending_prototype(recipient, scenario.engine.card_pack(), key)
            })?
        {
            return Ok(Some(value));
        }
    }
    Ok(None)
}

pub(super) fn pending_prototype(
    recipient: &PlayerView,
    pack: &CardPack,
    key: &str,
) -> Option<String> {
    use vizier_magic::SemanticPendingSubject;
    let (name, copy, property) = stack_field(key)?;
    if !matches!(copy, None | Some(1))
        || !matches!(property, "Prototyped" | "ManaValue")
        || stack_item(recipient, pack, name, copy).is_some()
    {
        return None;
    }
    // Cantrip's Stack checks can refer to the casting proposal before it is paid.
    // The payer's graph binds its announced face to the card they are casting.
    let pending = recipient.recipient().graph().pending_payment.as_ref()?;
    let SemanticPendingSubject::CastBack(card) = pending.subject else {
        return None;
    };
    let definition = recipient
        .recipient()
        .graph()
        .recipient_hand
        .iter()
        .find(|row| row.handle == card)?
        .definition;
    if !pack
        .name_for_definition(definition)?
        .eq_ignore_ascii_case(name)
    {
        return None;
    }
    let face = vizier_content_magic::prototype_face(pack.catalog(), definition)?;
    if property == "ManaValue" {
        pack.catalog()
            .face_mana_value(face.id, 0)
            .map(|value| value.to_string())
    } else {
        Some("true".to_owned())
    }
}

fn mana_value(scenario: &mut Scenario, key: &str) -> Result<Option<String>> {
    let pack = scenario.engine.card_pack().clone();
    let handle = scenario
        .clients
        .read(&scenario.engine, FIRST, |recipient| {
            if let Some((name, copy, _)) = stack_field(key) {
                return stack_item(recipient, &pack, name, copy).map(|item| item.handle);
            }
            let (player, name, copy, _) = battlefield_field(key)?;
            permanent(recipient, &pack, player, &name, copy, asks_phased_out(key))
                .map(|item| item.handle)
        })?;
    let Some(handle) = handle else {
        return Ok(None);
    };
    Ok(scenario
        .engine
        .current_mana_value(scenario.bind(FIRST, handle)?)
        .map(|amount| amount.get().to_string()))
}

fn recipient_fact(scenario: &mut Scenario, expectation: &Expectation) -> Result<Option<String>> {
    let key = expectation.key.as_str();
    if key == "Step" {
        let committed = scenario.read(FIRST, |view| step_name(&view.turn))?;
        if committed == "End" {
            // Cleanup commits with the discard. At handover the recipient's
            // pending decision already identifies the step being played.
            for &seat in scenario.seats {
                if scenario.read_recipient(seat, |view| {
                    view.recipient().graph().pending_cleanup_discard.is_some()
                })? {
                    return Ok(Some("Cleanup".to_owned()));
                }
            }
        }
        return Ok(Some(committed.to_owned()));
    }
    let mut viewer = key
        .split_once(".Hand")
        .and_then(|(bot, _)| bot_id(bot))
        .map_or(FIRST, |bot| PlayerId(bot as u32));
    if let Some((recipient, _, _)) = visibility_key(key) {
        viewer = recipient;
    }
    if let Some((owner, _)) = sideboard_key(key) {
        viewer = owner;
    }
    if key.ends_with(".FaceDownName") {
        let pack = scenario.engine.card_pack().clone();
        if let Some((name, copy, _)) = stack_field(key) {
            if let Some(controller) = scenario.read_recipient(FIRST, |recipient| {
                stack_item(recipient, &pack, name, copy).map(|item| item.controller)
            })? {
                viewer = controller;
            }
        } else if let Some((player, _, _, _)) = battlefield_field(key) {
            viewer = player;
        }
    }
    if !scenario.seats.contains(&viewer) {
        return Err(ComplianceError::invalid(
            "assertion names a seat outside the game",
        ));
    }
    if let Some((player, name, nth, "DoesntUntap" | "BlockRestriction")) = battlefield_field(key) {
        let pack = scenario.engine.card_pack().clone();
        let handle = scenario.read_recipient(viewer, |recipient| {
            permanent(recipient, &pack, player, &name, nth, asks_phased_out(key))
                .map(|permanent| permanent.handle)
        })?;
        let Some(handle) = handle else {
            return Ok(None);
        };
        let object = scenario.bind(viewer, handle)?;
        if key.ends_with(".DoesntUntap") {
            let restricted = scenario
                .engine
                .audit_temporary_untap_restriction(object, player)
                .map_err(|error| {
                    ComplianceError::fault(format!("observe untap restriction: {error:?}"))
                })?;
            return Ok(restricted.then(|| "true".to_owned()));
        }
        let mut labels = Vec::new();
        for (left, source) in scenario.engine.audit_blocking_partitions(object) {
            let pile = if left { "left" } else { "right" };
            if let Some(source) = source.and_then(|card| pack.name_for_definition(card)) {
                labels.push(format!("Can't be blocked except by creatures with flying and creatures in a \"{pile}\" pile"));
                labels.push(format!("Labelled by {source}"));
            } else {
                labels.push(format!("In the \"{pile}\" pile"));
            }
        }
        labels.sort();
        return Ok(nonempty(labels));
    }
    scenario.clients.read(&scenario.engine, viewer, |view| {
        let pack = scenario.engine.card_pack();
        if let Some((_, property)) = sideboard_key(key) {
            return Ok(sideboard_fact(view, pack, property));
        }
        if player_key(key) == Some("ManaFrom") {
            return mana_sources(view, pack, key, expectation.value == "(absent)");
        }
        if let Some((player, name, copy, "LastingRules")) = battlefield_field(key) {
            let object = permanent(view, pack, player, &name, copy, asks_phased_out(key))
                .ok_or_else(|| {
                    ComplianceError::invalid(format!("{key} has no unique permanent to inspect"))
                })?;
            return lasting_rules(view, pack, object);
        }
        if expectation.value == "(absent)" {
            return absence(view, pack, key);
        }
        check_protection_observation(view, pack, key)?;
        if key.ends_with(".Mana") && !supported_mana(view, pack, key) {
            return Err(ComplianceError::unsupported(
                "mana observation with spending restrictions",
            ));
        }
        Ok(fact(view, pack, key))
    })?
}

fn mana_sources(
    recipient: &PlayerView,
    pack: &CardPack,
    key: &str,
    absence: bool,
) -> Result<Option<String>> {
    let (bot, _) = key.split_once('.').expect("validated mana source key");
    let player = PlayerId(bot_id(bot).expect("validated player") as u32);
    let row = recipient
        .recipient()
        .graph()
        .players
        .iter()
        .find(|row| row.id == player)
        .ok_or_else(|| ComplianceError::invalid("mana sources name a seat outside the game"))?;
    if row.mana.is_empty() || absence {
        return Ok((!row.mana.is_empty()).then(|| "mana is present".to_owned()));
    }

    let mut batches = Vec::new();
    for unit in &row.mana {
        let source = super::objects::semantic_source_name(recipient, pack, unit.source)
            .ok_or_else(|| ComplianceError::unsupported("mana source identity is unavailable"))?;
        // The Cantrip dump groups pool entries by physical source and
        // spending characteristics, including separate activation riders.
        let key = (
            unit.source,
            unit.snow,
            unit.expires,
            unit.restrictions.as_slice(),
            unit.riders.as_slice(),
        );
        let index = batches.iter().position(|(batch, _, _)| *batch == key);
        let amounts = if let Some(index) = index {
            &mut batches[index].2
        } else {
            batches.push((key, source, [0i64; 6]));
            &mut batches.last_mut().expect("inserted batch").2
        };
        let index = MANA_KINDS
            .iter()
            .position(|(kind, _, _)| *kind == unit.kind)
            .ok_or_else(|| ComplianceError::unsupported("mana source has an unknown color"))?;
        amounts[index] = amounts[index]
            .checked_add(unit.amount.get())
            .ok_or_else(|| ComplianceError::fault("mana source total overflowed"))?;
    }
    let mut names = Vec::with_capacity(batches.len());
    for ((_, snow, _, _, _), source, amounts) in batches {
        let mut mana = String::new();
        for ((_, _, symbol), amount) in MANA_KINDS.into_iter().zip(amounts) {
            let count = usize::try_from(amount)
                .ok()
                .filter(|&count| count <= MAXIMUM_INPUT_BYTES)
                .ok_or_else(|| {
                    ComplianceError::unsupported("mana source text exceeds the limit")
                })?;
            mana.push_str(&format!("{{{symbol}}}").repeat(count));
        }
        names.push(format!(
            "{mana}{} {source}",
            if snow { " snow" } else { "" }
        ));
    }
    Ok(nonempty(names))
}

fn sideboard_key(key: &str) -> Option<(PlayerId, &str)> {
    let (bot, key) = key.split_once('.')?;
    let owner = PlayerId(bot_id(bot)? as u32);
    let property = key.strip_prefix("Sideboard")?;
    (matches!(property, "" | ".Count")
        || property
            .strip_prefix('.')
            .and_then(|card| card.strip_suffix(".Colors"))
            .is_some_and(|card| {
                cantrip_engine::card(super::ObjectSpec::parse(card).name).is_some()
            }))
    .then_some((owner, property))
}

fn sideboard_fact(view: &PlayerView, pack: &CardPack, property: &str) -> Option<String> {
    let cards = &view.recipient().graph().recipient_outside_game;
    match property {
        "" => Some(
            cards
                .iter()
                .map(|&id| pack.name_for_definition(id))
                .collect::<Option<Vec<_>>>()?
                .join("; "),
        ),
        ".Count" => Some(cards.len().to_string()),
        _ => {
            let name = property.strip_prefix('.')?.strip_suffix(".Colors")?;
            let spec = super::ObjectSpec::parse(name);
            let definition = cards
                .iter()
                .copied()
                .filter(|&id| {
                    pack.name_for_definition(id)
                        .is_some_and(|name| name.eq_ignore_ascii_case(spec.name))
                })
                .nth(spec.copy.unwrap_or(1).checked_sub(1)?)?;
            let face = pack.default_face(definition)?;
            nonempty(
                ManaColor::ALL
                    .into_iter()
                    .filter(|&color| face.colors.contains(color))
                    .map(|color| format!("{color:?}"))
                    .collect(),
            )
        }
    }
}

fn visibility_key(key: &str) -> Option<(PlayerId, PlayerId, &str)> {
    let (recipient, rest) = key.split_once(".Sees.")?;
    let (owner, property) = rest.split_once('.')?;
    if !matches!(property, "Hand" | "Hand.Count" | "LibraryTop" | "FaceDown") {
        return None;
    }
    Some((
        PlayerId(bot_id(recipient)? as u32),
        PlayerId(bot_id(owner)? as u32),
        property,
    ))
}

fn player_key(key: &str) -> Option<&str> {
    let (bot, rest) = key.split_once('.')?;
    bot_id(bot)?;
    Some(rest)
}

fn battlefield_key(key: &str) -> Option<(PlayerId, String, Option<usize>)> {
    let (bot, name) = key
        .split_once(".Battlefield.")
        .or_else(|| key.split_once(".PhasedOut."))?;
    let player = PlayerId(bot_id(bot)? as u32);
    let (name, copy) =
        split_copy(name).map_or((name.to_owned(), None), |(name, copy)| (name, Some(copy)));
    Some((player, name, copy))
}

pub(super) fn split_object_property(key: &str) -> Option<(&str, &str)> {
    if let Some(subject) = key.strip_suffix(".Colors.Count") {
        return Some((subject, "Colors.Count"));
    }
    key.rsplit_once(".Counters.").map_or_else(
        || key.rsplit_once('.'),
        |(subject, _)| Some((subject, &key[subject.len() + 1..])),
    )
}

pub(super) fn battlefield_field(key: &str) -> Option<(PlayerId, String, Option<usize>, &str)> {
    let (subject, field) = split_object_property(key)?;
    let (player, name, copy) = battlefield_key(subject)?;
    Some((player, name, copy, field))
}

fn stack_field(key: &str) -> Option<(&str, Option<usize>, &str)> {
    let (name, field) = key.strip_prefix("Stack.")?.rsplit_once('.')?;
    let spec = super::ObjectSpec::parse(name);
    Some((spec.name, spec.copy, field))
}

fn stack_item<'a>(
    recipient: &'a PlayerView,
    pack: &'a CardPack,
    name: &str,
    copy: Option<usize>,
) -> Option<&'a vizier_magic::VisibleStackObject> {
    let matches = recipient
        .view()
        .stack
        .iter()
        .filter(|item| {
            stack_name(recipient, pack, item)
                .is_some_and(|actual| actual.eq_ignore_ascii_case(name))
        })
        .collect::<Vec<_>>();
    if copy.is_none() && matches.len() != 1 {
        return None;
    }
    pick(&matches, copy).copied()
}

fn public_card_field(key: &str) -> Option<(PlayerId, ZoneKind, &str, Option<usize>, &str)> {
    let (bot, rest) = key.split_once('.')?;
    let player = PlayerId(bot_id(bot)? as u32);
    let (zone, rest) = rest.split_once('.')?;
    let zone = match zone {
        "Graveyard" => ZoneKind::Graveyard,
        "Exile" => ZoneKind::Exile,
        _ => return None,
    };
    let (name, field) = split_object_property(rest)?;
    let spec = super::ObjectSpec::parse(name);
    Some((player, zone, spec.name, spec.copy, field))
}

fn named_zone_card(key: &str) -> Option<(PlayerId, ZoneKind, super::ObjectSpec<'_>)> {
    let (bot, rest) = key.split_once('.')?;
    let (zone, rest) = rest.split_once('.')?;
    let zone = match zone {
        "Hand" => ZoneKind::Hand,
        "Graveyard" => ZoneKind::Graveyard,
        _ => return None,
    };
    let spec = super::ObjectSpec::parse(rest);
    cantrip_engine::card(spec.name)?;
    Some((PlayerId(bot_id(bot)? as u32), zone, spec))
}

fn named_battlefield_object(key: &str) -> Option<(PlayerId, String, Option<usize>)> {
    let (player, name, copy) = battlefield_key(key)?;
    cantrip_engine::card(&name).map(|_| (player, name, copy))
}

pub(super) fn counter_kind(field: &str) -> Option<CounterKind> {
    let token = field.strip_prefix("Counters.").unwrap_or(field);
    if !field.starts_with("Counters.")
        && !matches!(
            token,
            "PlusOnePlusOne" | "MinusOneMinusOne" | "Plus1Plus0" | "Charge"
        )
    {
        return None;
    }
    let name = cantrip_engine::CounterKind::ALL
        .iter()
        .find(|kind| kind.token() == token)?
        .name();
    CounterKind::ALL
        .iter()
        .copied()
        .find(|kind| kind.source_name().eq_ignore_ascii_case(name))
}

fn check_protection_observation(view: &PlayerView, pack: &CardPack, key: &str) -> Result<()> {
    if let Some((player, name, copy, "ProtectionFrom")) = battlefield_field(key)
        && let Some(object) = permanent(view, pack, player, &name, copy, asks_phased_out(key))
        && detail(view.view(), object)
            .and_then(|detail| detail.protection_colors)
            .is_none()
    {
        return Err(ComplianceError::unsupported(
            "PlayerView has no protection observation",
        ));
    }
    Ok(())
}

fn lasting_rules(
    recipient: &PlayerView,
    pack: &CardPack,
    permanent: &VisiblePermanent,
) -> Result<Option<String>> {
    use vizier_magic::state::{Duration, EffectKind, RuleQueryKind, RuleTag, TypedValue};

    let graph = recipient.recipient().graph();
    let current = semantic_permanent(recipient, permanent).ok_or_else(|| {
        ComplianceError::unsupported("PlayerView lacks the permanent's type and abilities")
    })?;
    let catalog = pack.catalog();
    let creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .is_some_and(|kind| current.type_line.card_types.contains(&kind));
    let has_keyword = |keyword| {
        catalog
            .registries
            .keywords
            .id_for(keyword)
            .is_some_and(|key| current.keywords.contains(&key))
    };
    let mut labels = Vec::new();
    for effect in &graph.effects {
        let applies_here = match (&effect.kind, &effect.duration, effect.captured.as_slice()) {
            (
                EffectKind::Query(rule),
                Duration::UntilNextTurn {
                    player,
                    created_during,
                    ..
                },
                [TypedValue::Player(defender)],
            ) if rule.kind == RuleQueryKind::Restriction
                && rule.query == RuleTag(49)
                && player == defender =>
            {
                let active = graph.turn.turn == *created_during
                    || recipient.view().turn.active_player != Some(*player);
                active
                    && creature
                    && permanent.controller != *defender
                    && !has_keyword("Flying")
                    && !has_keyword("Islandwalk")
            }
            (
                EffectKind::Query(rule),
                Duration::UntilEndOfTurn(turn),
                [TypedValue::Player(player)],
            ) if rule.kind == RuleQueryKind::Requirement && rule.query == RuleTag(44) => {
                turn.turn == graph.turn.turn && creature && permanent.controller == *player
            }
            (EffectKind::DelayedTrigger(_) | EffectKind::Scheduled(_), _, _) => continue,
            _ => {
                return Err(ComplianceError::unsupported(
                    "a live effect lacks a lasting-rule projection",
                ));
            }
        };
        if applies_here {
            let definition = super::objects::effect_source_name(recipient, pack, effect.id)
                .and_then(cantrip_engine::card)
                .ok_or_else(|| {
                    ComplianceError::unsupported("lasting-rule source is unavailable")
                })?;
            let [rule] = cantrip_engine::cards().get(definition).lasting_rules else {
                return Err(ComplianceError::unsupported(
                    "lasting-rule source has multiple rules",
                ));
            };
            labels.push(rule.text.to_owned());
        }
    }
    labels.sort_unstable();
    Ok(nonempty(labels))
}

fn absence(view: &PlayerView, pack: &CardPack, key: &str) -> Result<Option<String>> {
    if let Some((player, name, copy)) = named_battlefield_object(key) {
        let targets = matching_permanents(view, pack, &name, Some(player))
            .filter(|object| is_phased_out(view.view(), object) == asks_phased_out(key))
            .collect::<Vec<_>>();
        return Ok(pick(&targets, copy).map(|_| "permanent is present".to_owned()));
    }
    if let Some((player, zone, spec)) = named_zone_card(key) {
        let cards = view
            .view()
            .zones
            .iter()
            .filter(|region| region.kind == zone)
            .flat_map(|region| &region.cards)
            .filter(|card| {
                card.owner == player
                    && super::objects::card_matches(pack, card.definition, spec.name)
            })
            .collect::<Vec<_>>();
        return Ok(pick(&cards, spec.copy).map(|_| "card is present".to_owned()));
    }
    if let Some(spec) = public_card_field(key) {
        return Ok(public_card_fact(view, pack, spec));
    }
    if matches!(
        player_key(key),
        Some("Speed" | "Status" | "LostTo" | "EnduringStory")
    ) {
        return Ok(fact(view, pack, key));
    }
    let (player, name, copy, _) = battlefield_field(key)
        .ok_or_else(|| ComplianceError::unsupported("unsupported absence assertion"))?;
    let object =
        permanent(view, pack, player, &name, copy, asks_phased_out(key)).ok_or_else(|| {
            ComplianceError::invalid(format!("{key} has no unique permanent to inspect"))
        })?;
    semantic_permanent(view, object).ok_or_else(|| {
        ComplianceError::unsupported("permanent characteristics unavailable in PlayerView")
    })?;
    check_protection_observation(view, pack, key)?;
    Ok(fact(view, pack, key))
}

fn detail<'a>(
    view: &'a MagicView,
    object: &VisiblePermanent,
) -> Option<&'a VisiblePermanentDetail> {
    view.permanent_details
        .iter()
        .find(|detail| detail.handle == object.handle)
}

fn prototype(
    pack: &CardPack,
    definition: vizier_content_magic::CardDefId,
    face: &vizier_magic::state::FaceState,
) -> Option<String> {
    (face.face_down.is_none()
        && vizier_content_magic::prototype_face(pack.catalog(), definition)
            .is_some_and(|prototype| prototype.id == face.face))
    .then(|| "true".to_owned())
}

fn asks_phased_out(key: &str) -> bool {
    player_key(key)
        .is_some_and(|property| property == "PhasedOut" || property.starts_with("PhasedOut."))
}

fn is_phased_out(view: &MagicView, object: &VisiblePermanent) -> bool {
    detail(view, object).is_some_and(|detail| detail.phased_out)
}

pub(super) fn permanent<'a>(
    recipient: &'a PlayerView,
    pack: &'a CardPack,
    player: PlayerId,
    name: &'a str,
    copy: Option<usize>,
    phased_out: bool,
) -> Option<&'a VisiblePermanent> {
    let matches = matching_permanents(recipient, pack, name, Some(player))
        .filter(|object| is_phased_out(recipient.view(), object) == phased_out)
        .collect::<Vec<_>>();
    if copy.is_none() && matches.len() != 1 {
        return None;
    }
    pick(&matches, copy).copied()
}

pub(super) fn semantic_permanent<'a>(
    view: &'a PlayerView,
    object: &VisiblePermanent,
) -> Option<&'a vizier_magic::state::CurrentCharacteristics> {
    view.recipient()
        .graph()
        .battlefield
        .iter()
        .find(|row| row.handle.0 == object.handle)
        .map(|row| &row.characteristics)
}

fn supported_mana(view: &PlayerView, pack: &CardPack, key: &str) -> bool {
    let player = key
        .split_once('.')
        .and_then(|(bot, _)| bot_id(bot))
        .map(|bot| PlayerId(bot as u32));
    view.recipient()
        .graph()
        .players
        .iter()
        .find(|row| Some(row.id) == player)
        .is_some_and(|row| {
            !row.unlimited_mana
                && row.mana.iter().all(|unit| {
                    unit.restrictions.is_empty() || mana_restriction(pack, unit).is_some()
                })
        })
}

pub(super) fn mana_restriction(
    pack: &CardPack,
    unit: &vizier_magic::SemanticManaUnit,
) -> Option<&'static str> {
    use vizier_content_magic::ManaSpendRestrictionDefinition as Restriction;
    // The terms of a unit are one predicate. What has no counterpart in the
    // other engine's vocabulary has no name here.
    let terms = unit
        .restrictions
        .iter()
        .map(|restriction| restriction.definition())
        .collect::<Option<Vec<_>>>()?;
    let card_types = &pack.catalog().registries.card_types;
    let creature = card_types.id_for("Creature");
    let artifact = card_types.id_for("Artifact");
    if terms == [Restriction::activate_any()] {
        Some("Abilities")
    } else if terms == [Restriction::cumulative_upkeep()] {
        Some("CumulativeUpkeep")
    } else if creature.is_some_and(|id| terms == [Restriction::cast_card_type(id)]) {
        Some("CreatureSpells")
    } else if artifact.is_some_and(|id| terms == Restriction::cast_card_type_or_non_spell_costs(id))
    {
        Some("NotNonartifactSpells")
    } else if artifact.is_some_and(|id| terms == [Restriction::cast_card_type(id)]) {
        Some("ArtifactSpells")
    } else {
        None
    }
}

pub(super) fn card_colors(colors: vizier_content_magic::ColorSet, field: &str) -> String {
    let colors = ManaColor::ALL
        .into_iter()
        .filter(|&color| colors.contains(color));
    if field == "Colors.Count" {
        return colors.count().to_string();
    }
    colors
        .map(|color| format!("{color:?}"))
        .collect::<Vec<_>>()
        .join("; ")
}

pub(super) fn permanent_printed_type_line<'a>(
    pack: &'a CardPack,
    object: &VisiblePermanent,
) -> Option<&'a vizier_content_magic::TypeLine> {
    match object.definition {
        vizier_magic::VisiblePermanentDefinition::Card(id) => {
            pack.default_face(id).map(|face| &face.type_line)
        }
        vizier_magic::VisiblePermanentDefinition::Token(id) => {
            pack.catalog().token(id).map(|token| &token.type_line)
        }
        vizier_magic::VisiblePermanentDefinition::FaceDown => None,
    }
}

pub(super) fn card_type_names(
    pack: &CardPack,
    line: &vizier_content_magic::TypeLine,
    printed: Option<&vizier_content_magic::TypeLine>,
) -> Option<Vec<&'static str>> {
    const ORDER: [&str; 9] = [
        "Kindred",
        "Artifact",
        "Enchantment",
        "Land",
        "Planeswalker",
        "Battle",
        "Creature",
        "Instant",
        "Sorcery",
    ];
    let types = &pack.catalog().registries.card_types;
    let ids = line.card_types.as_slice();
    let printed = printed.map_or(&[][..], |line| line.card_types.as_slice());
    let mut names = Vec::new();
    for printed_type in [true, false] {
        for name in ORDER {
            if let Some(id) = types.id_for(name)
                && ids.contains(&id)
                && printed.contains(&id) == printed_type
            {
                names.push(name);
            }
        }
    }
    (names.len() == ids.len()).then_some(names)
}

pub(super) fn has_every_creature_type(
    pack: &CardPack,
    line: &vizier_content_magic::TypeLine,
) -> bool {
    let registry = &pack.catalog().registries.subtypes;
    let ids = line.subtypes.as_slice();
    CREATURE_SUBTYPES
        .lines()
        .all(|name| registry.id_for(name).is_some_and(|id| ids.contains(&id)))
}

pub(super) fn subtype_names(
    pack: &CardPack,
    chars: &vizier_magic::state::CurrentCharacteristics,
) -> Option<Vec<String>> {
    let registry = &pack.catalog().registries.subtypes;
    let ids = chars.type_line.subtypes.as_slice();
    let mut names = ids
        .iter()
        .map(|&id| registry.get(id).map(|entry| entry.external_id.clone()))
        .collect::<Option<Vec<_>>>()?;
    if has_every_creature_type(pack, &chars.type_line) {
        names.retain(|name| !is_creature_subtype(name));
        names.push("(every creature type)".to_owned());
    }
    Some(names)
}

fn combat_fact(recipient: &PlayerView, pack: &CardPack, key: &str) -> Option<String> {
    let view = recipient.view();
    let count_only = key.ends_with(".Count");
    let key = key.strip_suffix(".Count").unwrap_or(key);
    let Some(combat) = &view.combat else {
        return Some(if count_only {
            "0".to_owned()
        } else {
            String::new()
        });
    };
    let name = |handle| {
        view.battlefield
            .iter()
            .find(|permanent| permanent.handle == handle)
            .and_then(|permanent| permanent_name(recipient, pack, permanent))
    };
    let mut rows = Vec::new();
    match key {
        "Combat.Attackers" => {
            let mut band_ids = Vec::new();
            for attack in &combat.attackers {
                let defender = match attack.attack_defender? {
                    VisibleDefender::Player(id) => format!("Bot{}", id.0),
                    VisibleDefender::Planeswalker(handle) => name(handle)?.into_owned(),
                };
                let band_label = attack
                    .band
                    .map(|band| {
                        let index =
                            band_ids
                                .iter()
                                .position(|&id| id == band)
                                .unwrap_or_else(|| {
                                    band_ids.push(band);
                                    band_ids.len() - 1
                                });
                        format!(" (band {})", index + 1)
                    })
                    .unwrap_or_default();
                rows.push(format!(
                    "{} > {defender}{band_label}",
                    name(attack.attacker)?
                ));
            }
        }
        "Combat.Blocks" => {
            for block in &combat.blockers {
                for &attacker in &block.attackers {
                    rows.push(format!("{} > {}", name(block.blocker)?, name(attacker)?));
                }
            }
        }
        "Combat.Blockers" => {
            for block in &combat.blockers {
                rows.push(name(block.blocker)?.into_owned());
            }
        }
        _ => unreachable!("validated combat property"),
    }
    Some(if count_only {
        rows.len().to_string()
    } else {
        rows.join("; ")
    })
}

// Cantrip's Keywords dump is a bitset of rules characteristics. Announced
// abilities such as cycling and foretell are represented separately there.
fn cantrip_keyword(name: &str) -> bool {
    let name = name.to_ascii_lowercase().replace([' ', '-'], "");
    matches!(
        name.as_str(),
        "flying"
            | "haste"
            | "vigilance"
            | "trample"
            | "firststrike"
            | "doublestrike"
            | "deathtouch"
            | "lifelink"
            | "reach"
            | "defender"
            | "flash"
            | "hexproof"
            | "indestructible"
            | "menace"
            | "infect"
            | "shadow"
            | "shroud"
            | "cantbecountered"
            | "cantblock"
            | "canblockonlycreatureswithflying"
            | "doesnotuntap"
            | "crewsasthoughpowertwogreater"
            | "cantbeblocked"
            | "cantbeattacked"
            | "cantbeblockedbypowertwoorless"
            | "cantbeblockedexceptbythreeormore"
            | "cantspendmanatocast"
            | "castfromyourgraveyard"
            | "retrace"
            | "daybound"
            | "nightbound"
            | "splitsecond"
            | "changeling"
            | "decayed"
            | "cantbeblockedbymorethanone"
            | "banding"
            | "saddlesasthoughpowertwogreater"
            | "cantbesacrificed"
            | "morph"
            | "disguise"
            | "horsemanship"
            | "fear"
            | "intimidate"
            | "skulk"
            | "wither"
            | "phasing"
            | "cantbecopied"
            | "mutate"
            | "readahead"
            | "assignsdamagebytoughness"
            | "suspend"
            | "cantattack"
            | "rebound"
    ) || name.ends_with("walk")
        && cantrip_engine::Keyword::ALL_LANDWALKS
            .iter()
            .any(|keyword| format!("{keyword:?}").eq_ignore_ascii_case(&name))
}

fn static_keyword_names<'a>(
    pack: &'a CardPack,
    abilities: &'a [vizier_content_magic::AbilityDefId],
) -> impl Iterator<Item = String> + 'a {
    use vizier_content_magic::StaticRestriction;

    abilities
        .iter()
        .filter_map(|&ability| pack.catalog().ability(ability))
        .flat_map(|ability| pack.ability_static_restrictions(ability))
        .filter_map(|(program, restriction)| {
            if let StaticRestriction::SnowLandwalkSubtype { subtype } = restriction {
                return Some(format!("Snow{subtype}walk"));
            }
            if let StaticRestriction::LandwalkSubtype { subtype } = restriction {
                return Some(format!("{subtype}walk"));
            }
            if *restriction == StaticRestriction::SpellCantBeCountered
                && pack.catalog().program(program).is_some_and(|program| {
                    vizier_content_magic::source_count_condition::decode_source_count_branch(
                        program,
                    )
                    .is_none()
                })
            {
                return Some("CantBeCountered".to_owned());
            }
            None
        })
}

fn nonempty(items: Vec<String>) -> Option<String> {
    (!items.is_empty()).then(|| items.join("; "))
}

fn items(value: &str, key: &str) -> Vec<String> {
    let normalize_keyword = key.ends_with(".Keywords");
    let mut items = value
        .split(';')
        .map(|item| {
            let item = item.trim().to_lowercase();
            if normalize_keyword {
                item.replace([' ', '-'], "")
            } else {
                item
            }
        })
        .filter(|item| !item.is_empty())
        .collect::<Vec<_>>();
    if visibility_key(key).is_some()
        || key.starts_with("Client.") && key.ends_with(".OpponentHand")
        || matches!(
            key,
            "Exile"
                | "Exile.FaceDown"
                | "Delayed"
                | "Combat.Attackers"
                | "Combat.Blocks"
                | "Combat.Blockers"
        )
        || [
            ".Battlefield",
            ".PhasedOut",
            ".Hand",
            ".Exile",
            ".Command",
            ".Colors",
            ".Types",
            ".Supertypes",
            ".Subtypes",
            ".Keywords",
            ".ProtectionFrom",
            ".ManaFrom",
            ".Sideboard",
            ".Revealed",
        ]
        .iter()
        .any(|suffix| key.ends_with(suffix))
    {
        items.sort();
    }
    items
}
