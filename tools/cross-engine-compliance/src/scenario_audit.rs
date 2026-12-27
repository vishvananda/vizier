//! Assertions from Cantrip's omniscient test dump that a bot cannot observe.
//! Playback never uses this module to answer a recipient decision.
use vizier_core::{ObjectId, PlayerId};
use vizier_magic::{
    MagicEngine, counter_kind_id,
    state::{
        CardObservation, DamagePrevention, DamageRecipient, KnowledgeMask, MagicEventKind,
        ObjectKnowledgeGrant, ObjectReference, ObjectRole, RelationEndpoint, RelationKind,
        RulesSource, VisibilityScope, ZoneKind,
    },
};

use super::{ComplianceError, Expectation, ObjectSpec, Result, Scenario, bot_id, facts, pick};

/// Cantrip exposes an empty answer even when Vizier completes the search
/// without suspending. A typed search and its committed effects can establish
/// that the scripted answer matches the result of the priority pass.
pub(super) struct EmptySearch {
    object: ObjectId,
    game: vizier_magic::state::GameInstanceId,
    flow: vizier_magic::state::FlowId,
    library: vizier_magic::state::RegionId,
    earlier_batches: usize,
}

impl EmptySearch {
    pub(super) fn before_resolution(engine: &MagicEngine, player: PlayerId) -> Option<Self> {
        use vizier_content_magic::{AbilityTrait, TriggerPlayer};
        use vizier_rules::{ActionKind, Operation};

        let context = engine.state().active_flow_context().ok()?;
        let stack = context.location(ZoneKind::Stack, None)?;
        let object = *context.objects_in(stack)?.last()?;
        let ObjectRole::StackAbility(ability) = &context.object(object)?.role else {
            return None;
        };
        if ability.controller != player || context.flow().stack.resolving.is_some() {
            return None;
        }
        let catalog = engine.card_pack().catalog();
        let definition = catalog.ability(ability.definition)?;
        let choice = definition.resolution_object_choice.as_ref()?;
        if choice.chooser != TriggerPlayer::AbilityController
            || choice.source_player != TriggerPlayer::AbilityController
            || choice.minimum != 0
            || definition
                .traits
                .contains(&AbilityTrait::OptionalResolution)
        {
            return None;
        }
        let actions = catalog
            .program(ability.program)?
            .operations
            .iter()
            .filter_map(|op| {
                if let Operation::ApplyAction { kind, .. } = op {
                    Some(*kind)
                } else {
                    None
                }
            });
        if !actions.eq([ActionKind::SearchRegion, ActionKind::ShuffleLibrary]) {
            return None;
        }

        let address = context.address();
        Some(Self {
            object,
            game: address.game,
            flow: address.flow,
            library: context.location(ZoneKind::Library, Some(player))?.region,
            earlier_batches: engine.batches().len(),
        })
    }

    pub(super) fn completed(self, engine: &MagicEngine) -> bool {
        let Some(batches) = engine.batches().get(self.earlier_batches..) else {
            return false;
        };
        batches.iter().any(|batch| {
            let mut started = false;
            let mut finished = false;
            let mut shuffled = false;
            for event in &batch.events {
                if let MagicEventKind::StackResolvingChanged {
                    game,
                    flow,
                    before,
                    after,
                    ..
                } = &event.kind
                    && *game == self.game
                    && *flow == self.flow
                {
                    started |= *before == None && *after == Some(self.object);
                    finished |= started && *before == Some(self.object) && *after == None;
                }
                if started && let MagicEventKind::RegionShuffled(shuffle) = &event.kind {
                    shuffled |= shuffle.game == self.game && shuffle.region == self.library;
                }
                if let MagicEventKind::ZoneChanged(change) = &event.kind
                    && change.game == self.game
                    && change
                        .transitions
                        .iter()
                        .any(|transition| transition.from.location.region == self.library)
                {
                    return false;
                }
            }
            started && finished && shuffled
        })
    }
}

pub(super) fn card_log_viewer(check: &Expectation) -> Option<PlayerId> {
    let name = check
        .key
        .strip_prefix("Client.")?
        .strip_suffix(".Log.Has")?;
    let text = &check.value;
    let private = text.starts_with("You look at [") && text.ends_with("].");
    let other = text.split_once(' ').is_some_and(|(actor, body)| {
        (bot_id(actor).is_some() || actor == "You")
            && (body == "looks at a card." || body.starts_with("reveals [") && body.ends_with("]."))
    });
    if private || other {
        bot_id(name).map(|id| PlayerId(id as u32))
    } else {
        None
    }
}

pub(super) fn check_card_log(
    scenario: &mut Scenario,
    viewer: PlayerId,
    check: &Expectation,
) -> Result<()> {
    // Bind the actual client seat before examining recipient-scoped receipts.
    scenario.read(viewer, |_| ())?;
    let rows = card_log(&scenario.engine, viewer)?;
    if rows.contains(&check.value) == check.negated {
        return Err(ComplianceError::invalid(format!(
            "expected {check}, observed {rows:?}"
        )));
    }
    Ok(())
}

fn card_log(engine: &MagicEngine, viewer: PlayerId) -> Result<Vec<String>> {
    let mut rows = Vec::new();
    for batch in engine.batches() {
        for event in &batch.events {
            let caption = match &event.kind {
                MagicEventKind::CardsLookedAt { player, count, .. }
                    if *player != viewer && event.visibility == VisibilityScope::Public =>
                {
                    Some(if *count == 1 {
                        format!("Bot{} looks at a card.", player.0)
                    } else {
                        format!("Bot{} looks at {count} cards.", player.0)
                    })
                }
                MagicEventKind::ObjectKnowledgeGranted {
                    viewer: observer,
                    grants,
                    observation: Some(observation),
                    ..
                } => {
                    if *observer != viewer {
                        // A reveal record may name objects in the other seat's
                        // receipt only if this seat received those same objects
                        // from the same instruction in the same batch.
                        if *observation != CardObservation::Revealed
                            || !grants.iter().all(|grant| batch.events.iter().any(|candidate| {
                                candidate.provenance.source == event.provenance.source
                                    && candidate.visibility == VisibilityScope::Players(vec![viewer])
                                    && matches!(&candidate.kind,
                                        MagicEventKind::ObjectKnowledgeGranted { viewer: seat, grants, .. }
                                        if *seat == viewer && grants.iter().any(|received|
                                            received.object == grant.object
                                                && received.source == grant.source
                                                && received.facts.contains(KnowledgeMask::DEFINITION)))
                            }))
                        {
                            continue;
                        }
                    } else if event.visibility != VisibilityScope::Players(vec![viewer])
                        || grants
                            .iter()
                            .any(|grant| !grant.facts.contains(KnowledgeMask::DEFINITION))
                    {
                        continue;
                    }
                    let cards = grants
                        .iter()
                        .map(|grant| {
                            disclosed_name(engine, grant)?
                                .ok_or_else(|| {
                                    ComplianceError::fault("disclosure has no card name")
                                })
                                .map(|name| format!("[{name}]"))
                        })
                        .collect::<Result<Vec<_>>>()?
                        .join(", ");
                    Some(match (*observation, *observer == viewer) {
                        (CardObservation::Looked, true) => format!("You look at {cards}."),
                        (CardObservation::Revealed, true) => format!("You reveal {cards}."),
                        (CardObservation::Revealed, false) => {
                            format!("Bot{} reveals {cards}.", observer.0)
                        }
                        (CardObservation::Looked, false) => unreachable!("look receipt is private"),
                    })
                }
                _ => None,
            };
            rows.extend(caption);
        }
    }
    Ok(rows)
}

pub(super) fn exile(engine: &MagicEngine, hidden_only: bool) -> Result<Option<String>> {
    let context = engine
        .state()
        .active_flow_context()
        .map_err(|error| ComplianceError::fault(format!("observe exile: {error:?}")))?;
    let exiled = context
        .location(ZoneKind::Exile, None)
        .and_then(|location| context.objects_in(location))
        .ok_or_else(|| ComplianceError::fault("game has no exile zone"))?;
    let mut names = Vec::new();
    for &object in exiled {
        let Some(state) = context.object(object) else {
            return Err(ComplianceError::fault("missing exile object"));
        };
        let Some(card) = state.representation.card_like() else {
            return Err(ComplianceError::fault(
                "exile object has no card representation",
            ));
        };
        if !hidden_only && card.face.face_down.is_some() {
            names.push("(face down)");
        } else if !hidden_only || card.face.face_down.is_some() {
            let name = if state
                .designations
                .iter()
                .any(|row| row.kind == vizier_magic::state::PREPARED_SOURCE_DESIGNATION)
            {
                super::objects::face_name(engine.card_pack(), card.face.face)
            } else {
                card_name(engine, object)
            }
            .ok_or_else(|| ComplianceError::fault("exile object has no card name"))?;
            names.push(name);
        }
    }
    Ok((!hidden_only || !names.is_empty()).then(|| names.join("; ")))
}

pub(super) fn supports_delayed(key: &str) -> bool {
    matches!(key, "Delayed" | "Delayed.Count")
}

pub(super) fn delayed(engine: &MagicEngine, key: &str) -> Result<Option<String>> {
    let effects = engine.audit_delayed_trigger_effects();
    if key == "Delayed.Count" {
        return Ok(Some(effects.count().to_string()));
    }
    let mut names = Vec::new();
    for effect in effects {
        let name = match &effect.source {
            RulesSource::Object(reference) => history_reference_name(engine, reference)?,
            _ => None,
        };
        names.push(name.ok_or_else(|| {
            ComplianceError::unsupported(
                "delayed trigger has no named source in the observation trail",
            )
        })?);
    }
    Ok(Some(names.join("; ")))
}

fn object_name(engine: &MagicEngine, object: ObjectId) -> Result<Option<String>> {
    if engine.state().active_object(object).is_none() {
        return Ok(None);
    }
    let chars = engine
        .current_characteristics_shared(object)
        .map_err(|error| ComplianceError::fault(format!("derive object name: {error}")))?;
    Ok(known_name(engine, chars.name).map(str::to_owned))
}

fn known_name(engine: &MagicEngine, name: vizier_content_magic::CardNameId) -> Option<&str> {
    Some(
        &engine
            .card_pack()
            .catalog()
            .registries
            .card_names
            .get(name)?
            .external_id,
    )
}

pub(super) fn card_observation_key(key: &str) -> Option<(PlayerId, CardObservation, bool)> {
    let (bot, property) = key.split_once('.')?;
    let player = PlayerId(bot_id(bot)? as u32);
    let kind = match property {
        "Looked" | "Looked.Count" => CardObservation::Looked,
        "Revealed" | "Revealed.Count" => CardObservation::Revealed,
        _ => return None,
    };
    Some((player, kind, property.ends_with(".Count")))
}

pub(super) fn supports_history(key: &str) -> bool {
    matches!(
        key,
        "LeftBattlefield"
            | "LeftBattlefield.Count"
            | "Attached"
            | "Attached.Count"
            | "Prevented"
            | "Prevented.Count"
    ) || card_observation_key(key).is_some()
        || key.split_once('.').is_some_and(|(bot, kind)| {
            bot_id(bot).is_some()
                && matches!(
                    kind,
                    "Shuffles" | "Crimes" | "Surveilled" | "Taps" | "Taps.Count"
                )
        })
}

#[derive(Clone, Copy)]
pub(super) enum CommanderMetric {
    Casts,
    CombatDamage(PlayerId),
}

pub(super) fn commander_metric(key: &str) -> Option<(PlayerId, &str, CommanderMetric)> {
    let (player, field) = key.split_once('.')?;
    let player = PlayerId(bot_id(player)? as u32);
    let field = field.strip_prefix("Commander.")?;
    if let Some(name) = field
        .strip_suffix(".CastCount")
        .filter(|name| !name.is_empty())
    {
        return Some((player, name, CommanderMetric::Casts));
    }
    let (name, damaged) = field.rsplit_once(".DamageTo.")?;
    (!name.is_empty()).then_some((
        player,
        name,
        CommanderMetric::CombatDamage(PlayerId(bot_id(damaged)? as u32)),
    ))
}

pub(super) fn commander_history(
    engine: &MagicEngine,
    player: PlayerId,
    name: &str,
    metric: CommanderMetric,
) -> Result<Option<String>> {
    let journal = engine.serialization_record();
    let initial = &journal.initial_state;
    let context = initial
        .active_flow_context()
        .map_err(|error| ComplianceError::fault(format!("starting command zone: {error:?}")))?;
    let Some(command) = context.location(ZoneKind::Command, None) else {
        return Ok(None);
    };
    let spec = ObjectSpec::parse(name);
    let found = context
        .objects_in(command)
        .into_iter()
        .flatten()
        .filter_map(|&object| {
            let row = context.object(object)?;
            let card = row.representation.card_like()?;
            let name = engine
                .card_pack()
                .name_for_definition(card.card_definition()?)?;
            if !name.eq_ignore_ascii_case(spec.name)
                || !vizier_magic::state::commander::commanders(initial, object).contains(&player)
            {
                return None;
            }
            card.components().first().copied()
        })
        .collect::<Vec<_>>();
    let Some(&component) = pick(&found, spec.copy) else {
        return Ok(None);
    };
    let history = &engine.state().root_instance().commander_history;
    let total = match metric {
        CommanderMetric::Casts => i64::from(history.casts(component, player)),
        CommanderMetric::CombatDamage(damaged) => history.damage_to(component, damaged).get(),
    };
    Ok(Some(total.to_string()))
}

pub(super) fn history(engine: &MagicEngine, key: &str) -> Result<Option<String>> {
    if let Some((bot, property @ ("Taps" | "Taps.Count"))) = key.split_once('.') {
        let actor = PlayerId(bot_id(bot).expect("validated player") as u32);
        return tap_history(engine, actor, property == "Taps.Count");
    }
    if let Some((player, "Crimes")) = key.split_once('.') {
        let actor = PlayerId(bot_id(player).expect("validated player") as u32);
        let names = engine
            .audit_committed_crimes(actor)
            .map_err(|error| ComplianceError::fault(format!("observe crimes: {error:?}")))?;
        return Ok((!names.is_empty()).then(|| names.join("; ")));
    }
    if matches!(key, "Prevented" | "Prevented.Count") {
        return prevention_history(engine, key == "Prevented.Count");
    }
    let events = engine.batches().iter().flat_map(|batch| &batch.events);
    if let Some((bot, "Surveilled")) = key.split_once('.') {
        let actor = PlayerId(bot_id(bot).expect("validated player") as u32);
        let records = events
            .filter_map(|event| match &event.kind {
                MagicEventKind::Surveilled {
                    player,
                    requested,
                    looked,
                    ..
                } if *player == actor => Some(format!("{requested} requested, {looked} looked")),
                _ => None,
            })
            .collect::<Vec<_>>();
        return Ok((!records.is_empty()).then(|| records.join("; ")));
    }
    if matches!(key, "Attached" | "Attached.Count") {
        let attachments = events.filter_map(|event| match &event.kind {
            MagicEventKind::RelationCreated(relation)
                if relation.kind == RelationKind::Attachment =>
            {
                Some(relation)
            }
            MagicEventKind::ZoneChanged(batch) => batch.entry_attachment.as_deref(),
            _ => None,
        });
        if key == "Attached.Count" {
            let count = attachments.count();
            return Ok((count > 0).then(|| count.to_string()));
        }
        let endpoint = |side| match side {
            RelationEndpoint::Player(player) => Ok(format!("Bot{}", player.0)),
            RelationEndpoint::Object(object) => {
                history_object_name(engine, object)?.ok_or_else(|| {
                    ComplianceError::unsupported("attachment name is absent from the journal")
                })
            }
            _ => Err(ComplianceError::fault("invalid attachment endpoint")),
        };
        let names = attachments
            .map(|relation| {
                Ok(format!(
                    "{} > {}",
                    endpoint(relation.from)?,
                    endpoint(relation.to)?
                ))
            })
            .collect::<Result<Vec<_>>>()?;
        return Ok((!names.is_empty()).then(|| names.join("; ")));
    }
    if let Some((bot, "Shuffles")) = key.split_once('.') {
        let actor = PlayerId(bot_id(bot).expect("validated player") as u32);
        let context = engine
            .state()
            .active_flow_context()
            .map_err(|error| ComplianceError::fault(format!("observe shuffles: {error:?}")))?;
        let region = context
            .location(ZoneKind::Library, Some(actor))
            .ok_or_else(|| ComplianceError::invalid("shuffle count names an unavailable library"))?
            .region;
        let count = events.filter(|event| {
            matches!(&event.kind, MagicEventKind::RegionShuffled(shuffle) if shuffle.region == region && shuffle.game == context.address().game)
        }).count();
        return Ok(Some(count.to_string()));
    }

    let transitions = events
        .filter_map(|event| match &event.kind {
            MagicEventKind::ZoneChanged(batch) => Some(&batch.transitions),
            _ => None,
        })
        .flatten();
    let mut left = Vec::new();
    for transition in transitions {
        let ObjectRole::Permanent(permanent) = &transition.last_known.object.role else {
            continue;
        };
        let catalog = engine.card_pack().catalog();
        let name = catalog
            .registries
            .card_names
            .get(transition.last_known.characteristics.name)
            .ok_or_else(|| ComplianceError::fault("departed permanent has no observed name"))?;
        let actual = &name.external_id;
        let suffix = if permanent.tapped { " (tapped)" } else { "" };
        left.push(format!("{actual}{suffix}"));
    }
    Ok(Some(if key.ends_with(".Count") {
        left.len().to_string()
    } else {
        left.join("; ")
    }))
}

pub(super) fn card_observations(
    scenario: &mut Scenario,
    player: PlayerId,
    kind: CardObservation,
    count_only: bool,
) -> Result<Option<String>> {
    let engine = &scenario.engine;
    let pending = if kind == CardObservation::Looked {
        scenario.clients.read(engine, player, |recipient| {
            let graph = recipient.recipient().graph();
            let Some(choice) = graph
                .pending_object_choice
                .as_ref()
                .filter(|choice| choice.decision_player == player && choice.explicit_look)
            else {
                return Ok(Vec::new());
            };
            choice
                .ordered_inspection
                .iter()
                .map(|handle| {
                    choice
                        .inspected
                        .iter()
                        .find(|card| card.handle == *handle)
                        .and_then(|card| engine.card_pack().name_for_definition(card.definition))
                        .map(str::to_owned)
                        .ok_or_else(|| {
                            ComplianceError::fault("ordered look lacks its disclosed definition")
                        })
                })
                .collect::<Result<Vec<_>>>()
        })??
    } else {
        Vec::new()
    };
    let cards = engine
        .batches()
        .iter()
        .flat_map(|batch| &batch.events)
        .filter_map(|event| match &event.kind {
            MagicEventKind::ObjectKnowledgeGranted {
                viewer,
                grants,
                observation: Some(observation),
                ..
            } if *viewer == player && *observation == kind => Some(grants),
            _ => None,
        })
        .flatten();
    if count_only {
        let count = cards.count() + pending.len();
        return Ok((count > 0).then(|| count.to_string()));
    }
    let mut names = cards
        .map(|grant| {
            disclosed_name(engine, grant)?.ok_or_else(|| {
                ComplianceError::unsupported("card observation has no named object in the journal")
            })
        })
        .collect::<Result<Vec<_>>>()?;
    names.extend(pending);
    if kind == CardObservation::Revealed {
        names.sort();
    }
    Ok((!names.is_empty()).then(|| names.join("; ")))
}

fn disclosed_name(engine: &MagicEngine, grant: &ObjectKnowledgeGrant) -> Result<Option<String>> {
    if grant.source == RulesSource::Rule(vizier_magic::state::RuleTag(708_009)) {
        // The final reveal names the printed card behind the face-down
        // permanent or spell. The last public characteristics remain nameless.
        Ok(disclosed_card_definition(engine, grant.object))
    } else {
        observed_card_name(engine, grant.object)
    }
}

fn observed_card_name(engine: &MagicEngine, object: ObjectId) -> Result<Option<String>> {
    if let Some(name) = history_object_name(engine, object)? {
        return Ok(Some(name));
    }
    Ok(disclosed_card_definition(engine, object))
}

fn disclosed_card_definition(engine: &MagicEngine, object: ObjectId) -> Option<String> {
    if let Some(name) = card_name(engine, object) {
        return Some(name.to_owned());
    }
    let definition = engine
        .batches()
        .iter()
        .rev()
        .flat_map(|batch| batch.events.iter().rev())
        .filter_map(|event| match &event.kind {
            MagicEventKind::ZoneChanged(cards) | MagicEventKind::CardsDrawn { cards, .. } => {
                Some(cards)
            }
            _ => None,
        })
        .flat_map(|cards| &cards.transitions)
        .find(|transition| transition.old_object == object)
        .and_then(|transition| {
            transition
                .last_known
                .object
                .representation
                .card_like()?
                .card_definition()
        });
    definition
        .and_then(|id| engine.card_pack().name_for_definition(id))
        .map(str::to_owned)
}

fn tap_history(engine: &MagicEngine, actor: PlayerId, count_only: bool) -> Result<Option<String>> {
    let context = engine
        .state()
        .active_flow_context()
        .map_err(|error| ComplianceError::fault(format!("observe taps: {error:?}")))?;
    let address = context.address();
    let turn = &context.flow().turn;
    let mut names = Vec::new();
    let mut found_turn_start = turn.ordinal <= 1;
    for event in engine
        .batches()
        .iter()
        .rev()
        .flat_map(|batch| batch.events.iter().rev())
    {
        match &event.kind {
            MagicEventKind::TurnChanged {
                game,
                flow,
                before,
                after,
            } if *game == address.game
                && *flow == address.flow
                && before.turn != after.turn
                && after.turn == turn.turn =>
            {
                found_turn_start = true;
                break;
            }
            MagicEventKind::PermanentChanged {
                object,
                before,
                after,
                tapped_by,
            } if !before.tapped && after.tapped => {
                let Some(player) = tapped_by else {
                    return Err(ComplianceError::unsupported("tap has no recorded actor"));
                };
                if *player == actor {
                    names.push(history_object_name(engine, *object)?.ok_or_else(|| {
                        ComplianceError::unsupported("tapped permanent has no recorded name")
                    })?);
                }
            }
            _ => {}
        }
    }
    if !found_turn_start {
        return Err(ComplianceError::unsupported(
            "current turn starts outside the journal",
        ));
    }
    if count_only {
        return Ok(Some(names.len().to_string()));
    }
    names.reverse();
    Ok((!names.is_empty()).then(|| names.join("; ")))
}

fn prevention_history(engine: &MagicEngine, count_only: bool) -> Result<Option<String>> {
    let receipts = engine
        .batches()
        .iter()
        .flat_map(|batch| &batch.events)
        .filter_map(|event| match &event.kind {
            MagicEventKind::DamageDealt(damage) => Some(damage.prevention.iter()),
            _ => None,
        })
        .flatten()
        .filter_map(|entry| match entry {
            DamagePrevention::Receipt(receipt) => Some(receipt.as_ref()),
            DamagePrevention::Shield(_) => None,
        });
    if count_only {
        let count = receipts.count();
        return Ok((count > 0).then(|| count.to_string()));
    }
    let required_name = |name: Option<String>| {
        name.ok_or_else(|| {
            ComplianceError::unsupported("prevention receipt has an unnamed source or recipient")
        })
    };
    let rows = receipts
        .map(|receipt| {
            let source = required_name(history_reference_name(engine, &receipt.source)?)?;
            let target = match receipt.recipient {
                DamageRecipient::Player { player, .. } => format!("Bot{}", player.0),
                DamageRecipient::Object { object, .. } => {
                    required_name(history_object_name(engine, object)?)?
                }
            };
            let by = match &receipt.by {
                Some(by) => required_name(history_reference_name(engine, by)?)?,
                None => {
                    return Err(ComplianceError::unsupported(
                        "prevention receipt has no object provenance",
                    ));
                }
            };
            Ok(format!(
                "{} {source} > {target} by {by}",
                receipt.amount().get()
            ))
        })
        .collect::<Result<Vec<_>>>()?;
    Ok((!rows.is_empty()).then(|| rows.join("; ")))
}

fn history_reference_name(
    engine: &MagicEngine,
    reference: &ObjectReference,
) -> Result<Option<String>> {
    match *reference {
        ObjectReference::Live(object) => history_object_name(engine, object),
        ObjectReference::LastKnown(id) => {
            let name = engine
                .batches()
                .iter()
                .flat_map(|batch| &batch.events)
                .find_map(|event| match &event.kind {
                    MagicEventKind::ObjectInformationCaptured(row) if row.id == id => {
                        Some(row.characteristics.name)
                    }
                    MagicEventKind::ZoneChanged(batch) => batch
                        .transitions
                        .iter()
                        .find(|transition| transition.last_known.id == id)
                        .map(|transition| transition.last_known.characteristics.name),
                    _ => None,
                })
                .and_then(|name| known_name(engine, name));
            Ok(name.map(str::to_owned))
        }
    }
}

fn history_object_name(engine: &MagicEngine, object: ObjectId) -> Result<Option<String>> {
    if let Some(name) = object_name(engine, object)? {
        return Ok(Some(name));
    }
    let name = engine
        .batches()
        .iter()
        .rev()
        .flat_map(|batch| batch.events.iter().rev())
        .filter_map(|event| match &event.kind {
            MagicEventKind::ObjectInformationCaptured(snapshot) if snapshot.object.id == object => {
                Some(snapshot.characteristics.name)
            }
            MagicEventKind::ZoneChanged(batch) => batch
                .transitions
                .iter()
                .find(|transition| transition.old_object == object)
                .map(|transition| transition.last_known.characteristics.name),
            _ => None,
        })
        .find_map(|name| known_name(engine, name));
    Ok(name.map(str::to_owned))
}

pub(super) struct HiddenCheck<'a> {
    player: PlayerId,
    zone: ZoneKind,
    property: Property<'a>,
}

enum Property<'a> {
    OrderedLibrary,
    Top,
    Exists(ObjectSpec<'a>),
    Card {
        name: &'a str,
        copy: Option<usize>,
        field: &'a str,
    },
}

impl<'a> HiddenCheck<'a> {
    pub(super) fn parse(key: &'a str) -> Option<Self> {
        let (bot, rest) = key.split_once('.')?;
        let player = PlayerId(bot_id(bot)? as u32);
        let (zone, property) = if rest == "Library" {
            (ZoneKind::Library, Property::OrderedLibrary)
        } else {
            let (zone, rest) = rest.split_once('.')?;
            let zone = match zone {
                "Hand" => ZoneKind::Hand,
                "Library" => ZoneKind::Library,
                _ => return None,
            };
            let spec = ObjectSpec::parse(rest);
            let property = if zone == ZoneKind::Library && rest == "Top" {
                Property::Top
            } else if zone == ZoneKind::Library && cantrip_engine::card(spec.name).is_some() {
                Property::Exists(spec)
            } else {
                let (name, field) = facts::split_object_property(rest)?;
                if !matches!(
                    field,
                    "Colors" | "Colors.Count" | "Power" | "Toughness" | "Subtypes"
                ) && !field.starts_with("Counters.")
                {
                    return None;
                }
                if field.starts_with("Counters.") && facts::counter_kind(field).is_none() {
                    return None;
                }
                let spec = ObjectSpec::parse(name);
                Property::Card {
                    name: spec.name,
                    copy: spec.copy,
                    field,
                }
            };
            (zone, property)
        };
        Some(Self {
            player,
            zone,
            property,
        })
    }

    pub(super) fn read(&self, engine: &MagicEngine) -> Result<Option<String>> {
        let context = engine.state().active_flow_context().map_err(|error| {
            ComplianceError::fault(format!("observe hidden game state: {error:?}"))
        })?;
        let objects = context
            .location(self.zone, Some(self.player))
            .and_then(|zone| context.objects_in(zone))
            .ok_or_else(|| ComplianceError::invalid("assertion names an unavailable zone"))?;
        let names = objects.iter().map(|&object| card_name(engine, object));
        let order = if self.zone == ZoneKind::Library {
            names.rev().collect::<Option<Vec<_>>>()
        } else {
            names.collect()
        }
        .ok_or_else(|| ComplianceError::fault("hidden card has no canonical name"))?;
        match self.property {
            Property::OrderedLibrary => Ok(Some(order.join("; "))),
            Property::Top => Ok(order.first().map(|name| (*name).to_owned())),
            Property::Exists(spec) => Ok(order
                .into_iter()
                .filter(|name| name.eq_ignore_ascii_case(spec.name))
                .nth(spec.copy.unwrap_or(1).saturating_sub(1))
                .map(str::to_owned)),
            Property::Card { name, copy, field } => {
                let mut matches = objects
                    .iter()
                    .copied()
                    .filter(|&id| {
                        card_name(engine, id)
                            .is_some_and(|actual| actual.eq_ignore_ascii_case(name))
                    })
                    .collect::<Vec<_>>();
                if self.zone == ZoneKind::Library {
                    matches.reverse();
                }
                let item = pick(&matches, copy)
                    .filter(|_| copy.is_some() || matches.len() == 1)
                    .ok_or_else(|| {
                        ComplianceError::invalid(format!(
                            "{:?} has no unique card named {name:?}",
                            self.zone
                        ))
                    })?;
                card_field(engine, *item, field)
            }
        }
    }
}

fn card_name(engine: &MagicEngine, object: ObjectId) -> Option<&str> {
    let row = engine.state().active_object(object)?;
    super::objects::card_name(
        engine.card_pack(),
        row.representation.card_like()?.card_definition()?,
    )
}

fn card_field(engine: &MagicEngine, object: ObjectId, field: &str) -> Result<Option<String>> {
    if let Some(kind) = facts::counter_kind(field) {
        let counter = engine
            .state()
            .active_object(object)
            .and_then(|row| row.counters.get(&counter_kind_id(kind)));
        return Ok(counter.map(|amount| amount.get().to_string()));
    }
    let chars = engine
        .current_characteristics_shared(object)
        .map_err(|error| ComplianceError::fault(format!("derive hidden card: {error}")))?;
    if matches!(field, "Colors" | "Colors.Count") {
        return Ok(Some(facts::card_colors(chars.colors, field)));
    }
    let pack = engine.card_pack();
    if !pack
        .catalog()
        .registries
        .card_types
        .id_for("Creature")
        .is_some_and(|creature| chars.type_line.card_types.contains(&creature))
    {
        return Ok(None);
    }
    match field {
        "Power" => Ok(Some(chars.power.map_or(0, |value| value.get()).to_string())),
        "Toughness" => Ok(Some(
            chars.toughness.map_or(0, |value| value.get()).to_string(),
        )),
        "Subtypes" => Ok(facts::subtype_names(pack, &chars)
            .filter(|items| !items.is_empty())
            .map(|items| items.join("; "))),
        _ => unreachable!("validated hidden card property"),
    }
}
