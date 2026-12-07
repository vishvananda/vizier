//! Resolve Cantrip object names against the acting recipient's public and private offers.
use std::{borrow::Cow, collections::BTreeMap};

use cantrip_script::parse::{ActionStep, ScriptVerb};
use vizier_content_magic::{CardDefId, Layout};

use super::{ComplianceError, PlayerId, Result, ZoneKind, bot_id, pick};
use vizier_magic::{CardPack, PlayerView, VisiblePermanentDefinition, VisibleTarget};

/// Script decks may name a physical card by its default face. Keep the
/// mapping local to the scenario adapter so cardpack names stay canonical.
pub(super) struct DeckNames(BTreeMap<String, Option<CardDefId>>);

impl DeckNames {
    pub(super) fn new(pack: &CardPack) -> Self {
        let mut names = BTreeMap::new();
        for card in &pack.catalog().cards {
            for name in [pack.name_for_definition(card.id), card_name(pack, card.id)]
                .into_iter()
                .flatten()
            {
                names
                    .entry(name.to_ascii_lowercase())
                    .and_modify(|existing| {
                        if *existing != Some(card.id) {
                            *existing = None;
                        }
                    })
                    .or_insert(Some(card.id));
            }
        }
        Self(names)
    }

    pub(super) fn definition(&self, pack: &CardPack, name: &str) -> Option<CardDefId> {
        pack.id_for_name(name)
            .or_else(|| self.0.get(&name.to_ascii_lowercase()).copied().flatten())
    }
}

pub(super) fn card_name(pack: &CardPack, id: CardDefId) -> Option<&str> {
    let catalog = pack.catalog();
    let card = catalog.card(id)?;
    let name = if card.layout == Layout::Split {
        card.name
    } else {
        catalog.face(card.default_face)?.name
    };
    Some(&catalog.registries.card_names.get(name)?.external_id)
}

pub(super) fn face_name(pack: &CardPack, id: vizier_content_magic::FaceDefId) -> Option<&str> {
    let catalog = pack.catalog();
    let face = catalog.face(id)?;
    Some(&catalog.registries.card_names.get(face.name)?.external_id)
}

pub(super) fn card_matches(pack: &CardPack, definition: CardDefId, name: &str) -> bool {
    [
        card_name(pack, definition),
        pack.name_for_definition(definition),
    ]
    .into_iter()
    .flatten()
    .any(|actual| actual.eq_ignore_ascii_case(name))
}

pub(super) fn permanent_name<'a>(
    recipient: &PlayerView,
    pack: &'a CardPack,
    permanent: &vizier_magic::VisiblePermanent,
) -> Option<Cow<'a, str>> {
    if permanent.face_down {
        return Some(Cow::Borrowed(""));
    }
    let catalog = pack.catalog();
    if let Some(row) = recipient
        .recipient()
        .graph()
        .battlefield
        .iter()
        .find(|row| row.handle.0 == permanent.handle)
        && row.representation.known().is_some_and(|representation| {
            matches!(permanent.definition, VisiblePermanentDefinition::Card(_))
                || representation.copy.is_some()
        })
        && let Some(name) = catalog.registries.card_names.get(row.characteristics.name)
    {
        return Some(if pack.id_for_name(&name.external_id).is_some() {
            Cow::Borrowed(&name.external_id)
        } else {
            named_token(&name.external_id)
        });
    }
    match permanent.definition {
        VisiblePermanentDefinition::Card(id) => pack.name_for_definition(id).map(Cow::Borrowed),
        VisiblePermanentDefinition::Token(id) => {
            let name = catalog.registries.card_names.get(catalog.token(id)?.name)?;
            Some(named_token(&name.external_id))
        }
        VisiblePermanentDefinition::FaceDown => Some(Cow::Borrowed("")),
    }
}

fn named_token(name: &str) -> Cow<'_, str> {
    if !name.ends_with(" Token") {
        let token = format!("{name} Token");
        if cantrip_engine::card(&token).is_some() {
            return Cow::Owned(token);
        }
    }
    Cow::Borrowed(name)
}

pub(super) fn stack_name<'a>(
    recipient: &PlayerView,
    pack: &'a CardPack,
    item: &vizier_magic::VisibleStackObject,
) -> Option<&'a str> {
    if item.face_down {
        return Some("");
    }
    let definition = item.definition.or(item.source_definition)?;
    if let Some(index) = item.split_face_index {
        let definition = pack.catalog().card(definition)?;
        return face_name(pack, *definition.faces.get(index as usize)?);
    }
    if pack.catalog().card(definition)?.layout == Layout::Adventure
        && let Some(face) = recipient
            .recipient()
            .graph()
            .stack
            .iter()
            .find(|row| row.object.0 == item.handle)
            .and_then(|row| row.spell.as_ref())
            .and_then(|row| row.representation.known())
            .map(|row| row.face.face)
    {
        return face_name(pack, face);
    }
    card_name(pack, definition)
}

#[derive(Clone, Copy)]
pub(super) struct ObjectSpec<'a> {
    pub(super) holder: Option<PlayerId>,
    pub(super) zone: Option<ZoneKind>,
    pub(super) name: &'a str,
    pub(super) copy: Option<usize>,
}

impl<'a> ObjectSpec<'a> {
    pub(super) fn parse(mut name: &'a str) -> Self {
        let mut holder = None;
        if let Some((prefix, rest)) = name.split_once('.')
            && let Some(bot) = bot_id(prefix)
        {
            holder = Some(PlayerId(bot as u32));
            name = rest;
        }
        let mut zone = None;
        if let Some((prefix, rest)) = name.split_once('.')
            && let Some(kind) = ZoneKind::parse(prefix)
        {
            zone = Some(kind);
            name = rest;
        }
        let (name, copy) = name
            .rsplit_once('#')
            .and_then(|(name, copy)| Some((name.trim(), Some(copy.parse().ok()?))))
            .unwrap_or((name.trim(), None));
        Self {
            holder,
            zone,
            name,
            copy,
        }
    }
}

pub(super) fn select_target(
    recipient: &PlayerView,
    pack: &CardPack,
    target: Option<&str>,
    offered: &[VisibleTarget],
) -> Result<Option<VisibleTarget>> {
    find_target(recipient, pack, target, offered, true)
}

pub(super) fn has_matching_target(
    recipient: &PlayerView,
    pack: &CardPack,
    target: &str,
    visible: &[VisibleTarget],
) -> Result<bool> {
    find_target(recipient, pack, Some(target), visible, false).map(|found| found.is_some())
}

fn find_target(
    recipient: &PlayerView,
    pack: &CardPack,
    target: Option<&str>,
    offered: &[VisibleTarget],
    require_unique_scope: bool,
) -> Result<Option<VisibleTarget>> {
    let view = recipient.view();
    let Some(name) = target else { return Ok(None) };
    if let Some(bot) = bot_id(name) {
        let target = VisibleTarget::Player(PlayerId(bot as u32));
        return Ok(offered.contains(&target).then_some(target));
    }
    let spec = ObjectSpec::parse(name);
    let mut matches = Vec::new();
    for zone in [
        ZoneKind::Battlefield,
        ZoneKind::Stack,
        ZoneKind::Graveyard,
        ZoneKind::Exile,
        ZoneKind::Hand,
    ] {
        if spec.zone.is_some_and(|named| named != zone) {
            continue;
        }
        let candidates: Vec<_> = match zone {
            ZoneKind::Battlefield => view
                .battlefield
                .iter()
                .filter(|item| {
                    spec.holder.is_none_or(|player| item.controller == player)
                        && permanent_name(recipient, pack, item)
                            .is_some_and(|name| name.eq_ignore_ascii_case(spec.name))
                })
                .map(|item| (item.controller, item.handle))
                .collect(),
            ZoneKind::Stack => {
                let iter = view.stack.iter().filter(|item| {
                    spec.holder.is_none_or(|player| item.controller == player)
                        && stack_name(recipient, pack, item)
                            .is_some_and(|actual| actual.eq_ignore_ascii_case(spec.name))
                });
                if spec.copy.is_some() {
                    iter.rev()
                        .map(|item| (item.controller, item.handle))
                        .collect()
                } else {
                    iter.map(|item| (item.controller, item.handle)).collect()
                }
            }
            ZoneKind::Graveyard | ZoneKind::Exile | ZoneKind::Hand => {
                let kind = match zone {
                    ZoneKind::Graveyard => vizier_magic::state::ZoneKind::Graveyard,
                    ZoneKind::Exile => vizier_magic::state::ZoneKind::Exile,
                    _ => vizier_magic::state::ZoneKind::Hand,
                };
                view.zones
                    .iter()
                    .filter(|region| region.kind == kind)
                    .flat_map(|region| region.cards.iter().rev())
                    .filter(|item| {
                        spec.holder.is_none_or(|player| item.owner == player)
                            && card_matches(pack, item.definition, spec.name)
                    })
                    .map(|item| (item.owner, item.handle))
                    .collect()
            }
            _ => unreachable!("supported target zones"),
        };
        if let Some(number) = spec.copy {
            // Copies are numbered within each holder's zone before checking eligibility.
            for holder in view.players.iter().map(|player| player.id) {
                let copies = candidates
                    .iter()
                    .filter(|(player, _)| *player == holder)
                    .collect::<Vec<_>>();
                if let Some(&&(player, handle)) = pick(&copies, Some(number)) {
                    matches.push((zone, player, VisibleTarget::Handle(handle)));
                }
            }
        } else {
            matches.extend(
                candidates
                    .into_iter()
                    .map(|(holder, handle)| (zone, holder, VisibleTarget::Handle(handle))),
            );
        }
    }
    matches.retain(|(_, _, target)| offered.contains(target));
    if require_unique_scope
        && let Some((first_zone, first_owner, _)) = matches.first()
        && matches
            .iter()
            .any(|(zone, owner, _)| zone != first_zone || owner != first_owner)
    {
        return Err(ComplianceError::unsupported(
            "target name matches multiple visible zones or controllers",
        ));
    }
    // The first offered eligible copy is the one Cantrip picks.
    Ok(offered
        .iter()
        .copied()
        .find(|target| matches.iter().any(|(_, _, candidate)| candidate == target)))
}

/// A source choice can refer to a departed incarnation independently of
/// the card's current visible zone and handle.
pub(super) fn retained_source_choice(
    recipient: &PlayerView,
    pack: &CardPack,
    spec: ObjectSpec<'_>,
    offered: &[u64],
) -> Result<Option<u64>> {
    let graph = recipient.recipient().graph();
    let Some(choice) = &graph.pending_object_choice else {
        return Ok(None);
    };
    use vizier_magic::state::ZoneKind as GameZone;
    let requested_zone = match spec.zone {
        Some(ZoneKind::Library) => Some(GameZone::Library),
        Some(ZoneKind::Hand) => Some(GameZone::Hand),
        Some(ZoneKind::Battlefield) => Some(GameZone::Battlefield),
        Some(ZoneKind::Graveyard) => Some(GameZone::Graveyard),
        Some(ZoneKind::Stack) => Some(GameZone::Stack),
        Some(ZoneKind::Exile) => Some(GameZone::Exile),
        Some(ZoneKind::Command) => Some(GameZone::Command),
        Some(ZoneKind::Sideboard) => return Ok(None),
        None => None,
    };
    let names = &pack.catalog().registries.card_names;
    let matches = offered
        .iter()
        .filter_map(|handle| {
            let retained = choice
                .retained_candidates
                .get(&vizier_magic::AnalysisHandle(*handle))?;
            let snapshot = graph.snapshots.iter().find(|row| row.handle == *retained)?;
            snapshot.representation.known()?;
            let name = names.get(snapshot.characteristics.name)?;
            if !name.external_id.eq_ignore_ascii_case(spec.name) {
                return None;
            }
            let zone = graph
                .locations
                .regions
                .iter()
                .find(|region| region.handle == snapshot.location.region)?
                .configuration
                .kind;
            let holder = snapshot
                .characteristics
                .controller
                .unwrap_or(snapshot.owner);
            (requested_zone.is_none_or(|requested| requested == zone)
                && spec.holder.is_none_or(|requested| requested == holder))
            .then_some((zone, holder, *handle))
        })
        .collect::<Vec<_>>();
    if let Some((zone, holder, _)) = matches.first()
        && matches
            .iter()
            .any(|(other_zone, other_holder, _)| (other_zone, other_holder) != (zone, holder))
    {
        return Err(ComplianceError::unsupported(
            "source name matches multiple retained zones or controllers",
        ));
    }
    Ok(pick(&matches, spec.copy).map(|(_, _, handle)| *handle))
}

pub(super) fn matching_permanents<'a>(
    recipient: &'a PlayerView,
    pack: &'a CardPack,
    name: &'a str,
    controller: Option<PlayerId>,
) -> impl Iterator<Item = &'a vizier_magic::VisiblePermanent> {
    recipient
        .view()
        .battlefield
        .iter()
        .filter(move |permanent| {
            controller.is_none_or(|player| permanent.controller == player)
                && permanent_name(recipient, pack, permanent)
                    .is_some_and(|actual| actual.eq_ignore_ascii_case(name))
        })
}

fn prepared_copy_name<'a>(
    recipient: &PlayerView,
    pack: &'a CardPack,
    handle: u64,
) -> Option<&'a str> {
    let copy = recipient
        .recipient()
        .graph()
        .zones
        .iter()
        .flat_map(|zone| &zone.cards)
        .find(|card| card.handle.0 == handle)?;
    if !copy
        .designations
        .iter()
        .any(|row| row.kind == vizier_magic::state::PREPARED_SOURCE_DESIGNATION)
    {
        return None;
    }
    face_name(pack, copy.representation.known()?.face.face)
}

pub(super) fn card_handles(
    recipient: &PlayerView,
    pack: &CardPack,
    actor: PlayerId,
    zone: ZoneKind,
    name: &str,
) -> Vec<u64> {
    let view = recipient.view();
    match zone {
        ZoneKind::Hand => view
            .players
            .iter()
            .filter(|player| player.id == actor)
            .flat_map(|player| &player.hand)
            .filter(|card| card_matches(pack, card.definition, name))
            .map(|card| card.handle)
            .collect(),
        ZoneKind::Battlefield => matching_permanents(recipient, pack, name, Some(actor))
            .map(|permanent| permanent.handle)
            .collect(),
        ZoneKind::Graveyard | ZoneKind::Exile | ZoneKind::Library | ZoneKind::Command => {
            let kind = match zone {
                ZoneKind::Graveyard => vizier_magic::state::ZoneKind::Graveyard,
                ZoneKind::Exile => vizier_magic::state::ZoneKind::Exile,
                ZoneKind::Library => vizier_magic::state::ZoneKind::Library,
                ZoneKind::Command => vizier_magic::state::ZoneKind::Command,
                _ => unreachable!("visible spell zones"),
            };
            view.zones
                .iter()
                .filter(|region| {
                    region.kind == kind && region.owner.is_none_or(|owner| owner == actor)
                })
                .flat_map(|region| &region.cards)
                .filter(|card| {
                    if kind == vizier_magic::state::ZoneKind::Exile
                        && let Some(printed) = prepared_copy_name(recipient, pack, card.handle)
                    {
                        return printed.eq_ignore_ascii_case(name);
                    }
                    (kind == vizier_magic::state::ZoneKind::Exile || card.owner == actor)
                        && card_matches(pack, card.definition, name)
                })
                .map(|card| card.handle)
                .collect()
        }
        _ => Vec::new(),
    }
}

/// Cantrip names the acting player in an activation. A legal offer may use
/// another player's permanent, and a numbered copy is scoped to its controller.
pub(super) fn action_source_handles(
    recipient: &PlayerView,
    pack: &CardPack,
    actor: PlayerId,
    action: &ActionStep,
) -> Vec<u64> {
    let Some((zone, name)) = action.zone.zip(action.card.as_deref()) else {
        return Vec::new();
    };
    if zone == ZoneKind::Battlefield && action.verb == ScriptVerb::Activate {
        let mut seen_by_controller = BTreeMap::new();
        return matching_permanents(recipient, pack, name, None)
            .filter(|permanent| {
                action.copy.is_none_or(|copy| {
                    let seen = seen_by_controller.entry(permanent.controller).or_insert(0);
                    *seen += 1;
                    *seen == copy
                })
            })
            .map(|permanent| permanent.handle)
            .collect();
    }
    let handles = card_handles(recipient, pack, actor, zone, name);
    match action.copy {
        Some(copy) => pick(&handles, Some(copy)).copied().into_iter().collect(),
        None => handles,
    }
}

pub(super) struct FixedSelections(Vec<Selection>);

struct Selection {
    objects: Vec<Option<vizier_core::ObjectId>>,
    refused: bool,
    line: usize,
}

impl FixedSelections {
    pub(super) fn verify(self, mut paid: Vec<vizier_core::ObjectId>) -> Result<usize> {
        paid.sort_unstable();
        let count = self.0.len();
        for selection in self.0 {
            let mut selected = selection.objects.into_iter().collect::<Option<Vec<_>>>();
            if let Some(selected) = &mut selected {
                selected.sort_unstable();
            }
            if (selected.as_deref() == Some(paid.as_slice())) == selection.refused {
                return Err(ComplianceError::invalid(format!(
                    "line {}: the fixed cost differs from the script's legal selection",
                    selection.line
                )));
            }
        }
        Ok(count)
    }
}

pub(super) fn fixed_selections(
    scenario: &mut super::Scenario,
    actor: PlayerId,
    zone: ZoneKind,
    following: &[cantrip_script::parse::ScriptStep],
) -> Result<Option<FixedSelections>> {
    use cantrip_script::parse::{ScriptStep, ScriptVerb};

    let pack = scenario.engine.card_pack().clone();
    let mut selections = Vec::new();
    for following in following {
        let (choice, refused) = match following {
            ScriptStep::Action(choice) => (choice, false),
            ScriptStep::Refused { action, .. } => (action, true),
            _ => return Ok(None),
        };
        if choice.verb != ScriptVerb::Choose
            || choice.bot as u32 != actor.0
            || choice.arguments.iter().any(|arg| arg.key.is_some())
        {
            return Ok(None);
        }
        let handles = scenario.read_recipient(actor, |recipient| {
            choice
                .positional()
                .map(|name| {
                    let spec = ObjectSpec::parse(name);
                    if spec.holder.is_some_and(|holder| holder != actor)
                        || spec.zone.is_some_and(|scope| scope != zone)
                    {
                        return None;
                    }
                    let candidates = card_handles(recipient, &pack, actor, zone, spec.name);
                    if spec.copy.is_none() && candidates.len() != 1 {
                        return None;
                    }
                    pick(&candidates, spec.copy).copied()
                })
                .collect::<Vec<_>>()
        })?;
        let objects = handles
            .into_iter()
            .map(|handle| {
                handle
                    .map(|handle| scenario.bind(actor, handle))
                    .transpose()
            })
            .collect::<Result<Vec<_>>>()?;
        selections.push(Selection {
            objects,
            refused,
            line: choice.line,
        });
        if !refused {
            return Ok(Some(FixedSelections(selections)));
        }
    }
    Ok(None)
}

pub(super) fn semantic_source_name<'a>(
    recipient: &vizier_magic::PlayerView,
    pack: &'a CardPack,
    reference: vizier_magic::SemanticObjectReference,
) -> Option<&'a str> {
    use vizier_magic::SemanticObjectReference;
    let graph = recipient.recipient().graph();
    let view = recipient.view();
    match reference {
        SemanticObjectReference::Snapshot(handle) => graph
            .snapshots
            .iter()
            .find(|row| row.handle == handle)
            .and_then(|row| {
                pack.catalog()
                    .registries
                    .card_names
                    .get(row.characteristics.name)
            })
            .map(|entry| entry.external_id.as_str()),
        SemanticObjectReference::Present(handle) => view
            .stack
            .iter()
            .find(|row| row.handle == handle.0)
            .and_then(|row| stack_name(recipient, pack, row))
            .or_else(|| {
                view.zones
                    .iter()
                    .flat_map(|zone| &zone.cards)
                    .find(|card| card.handle == handle.0)
                    .and_then(|card| pack.name_for_definition(card.definition))
            })
            .or_else(|| {
                graph
                    .battlefield
                    .iter()
                    .find(|row| row.handle == handle)
                    .and_then(|row| {
                        pack.catalog()
                            .registries
                            .card_names
                            .get(row.characteristics.name)
                    })
                    .map(|entry| entry.external_id.as_str())
            }),
    }
}

pub(super) fn special_offer(
    recipient: &vizier_magic::PlayerView,
    pack: &CardPack,
    name: &str,
) -> Result<Option<vizier_magic::SemanticEffectHandle>> {
    use vizier_magic::VisibleActionKind;
    let view = recipient.view();
    let mut offers = view.actions.iter().filter_map(|offer| {
        let effect = offer
            .effect_handle
            .filter(|_| offer.kind == VisibleActionKind::TakeSpecialAction)?;
        effect_source_name(recipient, pack, effect)
            .is_some_and(|source| source.eq_ignore_ascii_case(name))
            .then_some((effect, offer))
    });
    let Some((mut first, initial)) = offers.next() else {
        return Ok(None);
    };
    for (effect, offer) in offers {
        if offer.label != initial.label {
            return Err(ComplianceError::unsupported(
                "different effect actions share the scripted source",
            ));
        }
        // Cantrip chooses the first offered occurrence of an ability.
        // Semantic effect handles preserve creation order.
        first = first.min(effect);
    }
    Ok(Some(first))
}

pub(super) fn effect_source_name<'a>(
    recipient: &vizier_magic::PlayerView,
    pack: &'a CardPack,
    effect: vizier_magic::SemanticEffectHandle,
) -> Option<&'a str> {
    use vizier_magic::SemanticCostSource;
    let graph = recipient.recipient().graph();
    let row = graph.effects.iter().find(|row| row.id == effect)?;
    let source = match row.source {
        SemanticCostSource::Object(source) => source,
        SemanticCostSource::Ability(handle) => {
            graph
                .ability_snapshots
                .iter()
                .find(|row| row.handle == handle)?
                .references
                .source?
        }
        SemanticCostSource::Rule(_) | SemanticCostSource::Format(_) => return None,
    };
    semantic_source_name(recipient, pack, source)
}
