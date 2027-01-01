//! Public linked exile records (rules 400.7 and 607.2a). A live entry
//! binds the exact card in exile. Never follow it to the next incarnation.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::{BTreeMap, BTreeSet};
use vizier_content_magic::{AbilityZone, CardDefId, FaceDefId, StaticPlayPermission};
use vizier_core::PlayerId;
use vizier_rules::{PlayFrequency, PlayPermissionCards, PlayWindow, PlayZone};

use super::{functions_in, owner_allows, recipient_spent, rows};
use crate::game::{play_gate, play_grant};
use crate::state::{
    Duration, EffectKind, RuleQueryKind, TextWordSubstitution, TypedValue, ZoneKind, exile_record,
};
use crate::{
    AnalysisHandle, CardPack, MagicView, SemanticCostSource, SemanticEffectState,
    SemanticObjectReference, SemanticObjectState, SemanticPriorityState, SemanticReferenceGraph,
    VisibleActionKind,
};

type Card = SemanticObjectState<AnalysisHandle>;

fn source_matches(
    graph: &SemanticReferenceGraph,
    pack: &CardPack,
    effect: &SemanticEffectState,
) -> bool {
    let grants = |id| {
        pack.catalog()
            .ability(id)
            .is_some_and(|ability| ability.programs.resolution == Some(effect.program))
    };
    let held = match effect.source {
        SemanticCostSource::Object(SemanticObjectReference::Present(handle)) => graph
            .battlefield
            .iter()
            .chain(graph.zones.iter().flat_map(|zone| &zone.cards))
            .chain(graph.stack.iter().filter_map(|entry| entry.spell.as_ref()))
            .find(|card| card.handle == handle)
            .is_some_and(|card| card.characteristics.abilities.iter().copied().any(grants)),
        SemanticCostSource::Object(SemanticObjectReference::Snapshot(handle)) => graph
            .snapshots
            .iter()
            .find(|card| card.handle == handle)
            .is_some_and(|card| card.characteristics.abilities.iter().copied().any(grants)),
        SemanticCostSource::Ability(handle) => graph
            .ability_snapshots
            .iter()
            .find(|row| row.handle == handle)
            .is_some_and(|row| {
                row.references
                    .activated
                    .as_ref()
                    .is_some_and(|a| grants(a.definition))
                    || row
                        .references
                        .triggered
                        .as_ref()
                        .is_some_and(|a| grants(a.definition))
            }),
        SemanticCostSource::Rule(_) | SemanticCostSource::Format(_) => false,
    };
    held || lost_grant(graph, pack, effect)
}

/// A permanent loses an ability that an effect granted when that effect
/// ends (rule 611.2a), and what its resolution gave stays. No face prints
/// such an ability, so its holder cannot show it any more.
fn lost_grant(
    graph: &SemanticReferenceGraph,
    pack: &CardPack,
    effect: &SemanticEffectState,
) -> bool {
    let holder = match effect.source {
        SemanticCostSource::Object(SemanticObjectReference::Present(handle)) => {
            graph.battlefield.iter().any(|card| card.handle == handle)
        }
        SemanticCostSource::Object(SemanticObjectReference::Snapshot(handle)) => {
            graph.snapshots.iter().any(|card| card.handle == handle)
        }
        SemanticCostSource::Ability(_)
        | SemanticCostSource::Rule(_)
        | SemanticCostSource::Format(_) => false,
    };
    let catalog = pack.catalog();
    holder
        && catalog.abilities.iter().any(|ability| {
            ability.programs.resolution == Some(effect.program)
                && catalog
                    .intrinsic_abilities(ability.owner)
                    .is_some_and(|printed| !printed.contains(&ability.id))
        })
}

/// A shared play uses one effect per arrival, even when no card was on
/// top. Neither a hidden offer nor a reconstructed graph may turn the
/// one use into two, move the deadline or change the permitted player.
type SharedPlays<'a> = BTreeMap<
    (
        crate::SemanticSnapshotHandle,
        vizier_content_magic::ProgramId,
    ),
    (&'a SemanticEffectState, bool),
>;

fn valid_shared_play<'a>(
    graph: &SemanticReferenceGraph,
    pack: &CardPack,
    effect: &'a SemanticEffectState,
    seen: &mut SharedPlays<'a>,
) -> bool {
    let rule = match &effect.kind {
        EffectKind::Query(rule) => rule,
        EffectKind::Continuous(_)
        | EffectKind::Replacement(_)
        | EffectKind::Prevention(_)
        | EffectKind::Scheduled(_)
        | EffectKind::DelayedTrigger(_) => return true,
    };
    if rule.query != play_grant::PLAY_GRANTED_CARD {
        return true;
    }
    let Some(program) = pack.catalog().program(effect.program) else {
        return false;
    };
    let Some(grant) = play_gate::shared_play(&program.operations) else {
        return true;
    };
    let Some(fields) = play_grant::grant_fields(&effect.captured) else {
        return false;
    };
    let (player, flow) = match &effect.duration {
        Duration::UntilNextStep {
            player, step, flow, ..
        } => {
            if *step != crate::state::StepKind::Cleanup {
                return false;
            }
            (player, flow)
        }
        Duration::Permanent
        | Duration::UntilEndOfTurn(_)
        | Duration::UntilEndOfCombat(_)
        | Duration::WhileSource(_)
        | Duration::WhileSourceControlled(_)
        | Duration::DuringNextTurn { .. }
        | Duration::UntilNextTurn { .. }
        | Duration::ForecastReveal { .. }
        | Duration::MiracleReveal { .. }
        | Duration::UntilControllerUntap(_)
        | Duration::WhileSourceRemainsTapped { .. }
        | Duration::UntilEvent(_)
        | Duration::Uses(_)
        | Duration::UntilOccurrence { .. } => return false,
    };
    if rule.kind != RuleQueryKind::Permission
        || rule.priority != 0
        || rule.predicate.is_some()
        || effect.controller != Some(*player)
        || effect.flow.as_ref() != Some(flow)
        || fields.code != play_grant::action_code(grant.actions)
        || fields.terms != grant.terms
        || fields.remaining != Some(1)
        || !source_matches(graph, pack, effect)
    {
        return false;
    }
    // One departed incarnation can pay for its own exile only once.
    // Splitting the timestamps would turn its two arrivals into separate uses.
    match effect.source {
        SemanticCostSource::Object(SemanticObjectReference::Snapshot(source)) => {
            let key = (source, effect.program);
            if let Some((first, paired)) = seen.get_mut(&key) {
                if *paired
                    || first.created_at != effect.created_at
                    || first.duration != effect.duration
                    || first.controller != effect.controller
                    || first.captured.first() == effect.captured.first()
                {
                    return false;
                }
                *paired = true;
            } else {
                seen.insert(key, (effect, false));
            }
        }
        SemanticCostSource::Object(SemanticObjectReference::Present(_))
        | SemanticCostSource::Ability(_) => {}
        SemanticCostSource::Rule(_) | SemanticCostSource::Format(_) => return false,
    }
    match fields.card {
        // A card which left can no longer be played by this grant.
        SemanticObjectReference::Snapshot(handle) => {
            graph.snapshots.iter().any(|card| card.handle == *handle)
        }
        SemanticObjectReference::Present(handle) => graph.zones.iter().any(|zone| {
            graph.locations.regions.iter().any(|region| {
                region.handle == zone.location.region
                    && region.configuration.kind == ZoneKind::Exile
            }) && zone.cards.iter().any(|card| {
                card.handle == *handle && card.representation.card_definition().is_some()
            })
        }),
    }
}

/// An offer can also be justified by another permission. Check the actor,
/// owner, action and receipt when a shared record is its permission.
pub(crate) fn valid(
    graph: &SemanticReferenceGraph,
    pack: &CardPack,
    view: Option<&MagicView>,
) -> bool {
    let mut shared = SharedPlays::new();
    if !graph
        .effects
        .iter()
        .all(|effect| valid_shared_play(graph, pack, effect, &mut shared))
    {
        return false;
    }
    let Ok(private) = hidden_cards(graph, pack) else {
        return false;
    };
    if private.is_empty() && !pack.reads_exile_record() {
        return true;
    }
    let mut entries = graph
        .battlefield
        .iter()
        .flat_map(|host| {
            host.designations
                .iter()
                .filter(|entry| entry.kind == exile_record::EXILED_WITH_DESIGNATION)
                .map(move |entry| (host, entry))
        })
        .peekable();
    if private.is_empty() && entries.peek().is_none() {
        return true;
    }
    let exiled = graph
        .zones
        .iter()
        .filter(|zone| {
            graph.locations.regions.iter().any(|region| {
                region.handle == zone.location.region
                    && region.configuration.kind == ZoneKind::Exile
            })
        })
        .flat_map(|zone| &zone.cards)
        .map(|card| (card.handle, card))
        .collect::<BTreeMap<_, _>>();
    let mut linked = BTreeMap::new();
    let mut seen = BTreeSet::new();
    for (host, entry) in entries {
        let handle = match &entry.value {
            TypedValue::Object(SemanticObjectReference::Present(handle)) => handle,
            TypedValue::Object(SemanticObjectReference::Snapshot(_))
            | TypedValue::Bool(_)
            | TypedValue::Integer(_)
            | TypedValue::Player(_)
            | TypedValue::Component(_)
            | TypedValue::AbilityDefinition(_)
            | TypedValue::BasicLandType(_)
            | TypedValue::CardDefinition(_)
            | TypedValue::CardName(_)
            | TypedValue::CreatureType(_)
            | TypedValue::CardType(_)
            | TypedValue::Color(_)
            | TypedValue::KeywordAbility(_)
            | TypedValue::Rule(_) => return false,
        };
        if entry.duration != Duration::Permanent
            || entry.slot != 0
            || entry.source != SemanticCostSource::Rule(exile_record::EXILED_WITH_RULE)
            || !exiled.contains_key(handle)
            || !seen.insert((host.handle, *handle))
        {
            return false;
        }
        linked.entry(handle.0).or_insert_with(Vec::new).push(host);
    }
    view.is_none_or(|view| offers_valid(graph, pack, view, &exiled, &linked, &private))
}

fn offers_valid(
    graph: &SemanticReferenceGraph,
    pack: &CardPack,
    view: &MagicView,
    exiled: &BTreeMap<AnalysisHandle, &Card>,
    linked: &BTreeMap<u64, Vec<&Card>>,
    private: &BTreeMap<AnalysisHandle, PlayerId>,
) -> bool {
    for action in &view.actions {
        let Some(id) = action.source else { continue };
        let holders = linked.get(&id);
        let grant = private.get(&AnalysisHandle(id));
        if holders.is_none() && grant.is_none() {
            continue;
        }
        let Some(&card) = exiled.get(&AnalysisHandle(id)) else {
            return false;
        };
        let back = match action.kind {
            VisibleActionKind::CastSpell | VisibleActionKind::PlayLand => false,
            VisibleActionKind::PlayBackFace => true,
            VisibleActionKind::ActivateAbility
            | VisibleActionKind::ActivateManaAbility
            | VisibleActionKind::PlayFirst
            | VisibleActionKind::DrawFirst
            | VisibleActionKind::KeepOpeningHand
            | VisibleActionKind::Mulligan
            | VisibleActionKind::TakeSpecialAction
            | VisibleActionKind::PassPriority
            | VisibleActionKind::DeclareAttackers
            | VisibleActionKind::DeclareBlockers
            | VisibleActionKind::AssignCombatDamage
            | VisibleActionKind::Concede => continue,
        };
        let Some(definition) = card.representation.card_definition() else {
            return false;
        };
        let Some(face) = (if back {
            pack.cast_back_face(definition)
        } else {
            pack.default_face(definition).map(|face| face.id)
        }) else {
            return false;
        };
        let land = pack.is_land_face(face);
        if !back && land != (action.kind == VisibleActionKind::PlayLand) {
            return false;
        }
        let offer = Offer {
            graph,
            pack,
            player: view.viewer,
            card,
            definition,
            face,
            land,
        };
        if let Some(holders) = holders
            && !offer.valid(holders)
        {
            return false;
        }
        if let Some(player) = grant
            && (*player != view.viewer
                || !offer.in_window()
                || !graph.effects.iter().any(|effect| offer.granted(effect)))
        {
            return false;
        }
    }
    true
}

/// The grant and the look permission share one move receipt. Validate the
/// receipt's public terms even for an opaque card, with no hypothesis yet.
/// This also binds the looker to the effect controller after the source
/// changes hands or leaves play.
pub(in crate::game) fn hidden_cards(
    graph: &SemanticReferenceGraph,
    pack: &CardPack,
) -> Result<BTreeMap<AnalysisHandle, PlayerId>, crate::SimulationError> {
    use crate::SimulationError::InvalidObservation;
    let mut known_by = BTreeMap::new();
    for effect in &graph.effects {
        let rule = match &effect.kind {
            EffectKind::Query(rule) => rule,
            EffectKind::Continuous(_)
            | EffectKind::Replacement(_)
            | EffectKind::Prevention(_)
            | EffectKind::Scheduled(_)
            | EffectKind::DelayedTrigger(_) => continue,
        };
        if rule.query != play_grant::PLAY_GRANTED_CARD {
            continue;
        }
        let fields = play_grant::grant_fields(&effect.captured).ok_or(InvalidObservation)?;
        let Some(expected) = play_grant::hidden::printed(pack, effect.program) else {
            if fields.code < -4 {
                return Err(InvalidObservation);
            }
            continue;
        };
        let handle = match *fields.card {
            SemanticObjectReference::Present(handle) => handle,
            SemanticObjectReference::Snapshot(_) => return Err(InvalidObservation),
        };
        let player = effect.controller.ok_or(InvalidObservation)?;
        if rule.kind != RuleQueryKind::Permission
            || rule.priority != 0
            || rule.predicate.is_some()
            || effect.flow.is_none()
            || effect.duration != Duration::Permanent
            || fields.remaining.is_some()
            || expected != (fields.code, fields.terms)
            || !graph.players.iter().any(|row| row.id == player)
            || !source_matches(graph, pack, effect)
            || known_by.insert(handle, player).is_some()
        {
            return Err(InvalidObservation);
        }
    }
    if !known_by.is_empty() {
        let mut verified = 0;
        for card in graph.zones.iter().flat_map(|zone| &zone.cards) {
            let Some(player) = known_by.get(&card.handle) else {
                continue;
            };
            if card.representation.face_down_rule()
                != Some(crate::game::face_down_cast::FACE_DOWN_EXILED_CARD)
                || card.representation.card_definition().is_some() != (*player == graph.viewer)
                || !graph.locations.regions.iter().any(|region| {
                    region.handle == card.location.region
                        && region.configuration.kind == ZoneKind::Exile
                })
            {
                return Err(InvalidObservation);
            }
            verified += 1;
        }
        if verified != known_by.len() {
            return Err(InvalidObservation);
        }
    }
    Ok(known_by)
}

/// Every candidate must justify this particular action. Never combine the
/// controller of one source with a different source's terms or receipt.
struct Offer<'a> {
    graph: &'a SemanticReferenceGraph,
    pack: &'a CardPack,
    player: PlayerId,
    card: &'a Card,
    definition: CardDefId,
    face: FaceDefId,
    land: bool,
}

impl Offer<'_> {
    fn in_window(&self) -> bool {
        let priority = match &self.graph.priority {
            SemanticPriorityState::Window { holder, .. } => *holder == self.player,
            SemanticPriorityState::Unavailable | SemanticPriorityState::TriggerPlacement { .. } => {
                false
            }
        };
        priority
            && (!self.land
                || self.own_turn()
                    && self.graph.stack.is_empty()
                    && self.graph.turn.step.is_none()
                    && (self.graph.turn.phase == crate::state::PhaseKind::PrecombatMain
                        || self.graph.turn.phase == crate::state::PhaseKind::PostcombatMain))
    }

    fn valid(&self, holders: &[&Card]) -> bool {
        if !self.in_window() {
            return false;
        }
        let mut reader = false;
        for holder in holders {
            for ability in holder
                .characteristics
                .abilities
                .iter()
                .filter_map(|id| self.pack.catalog().ability(*id))
                .filter(|ability| functions_in(ability, AbilityZone::Battlefield))
            {
                for (program, row) in rows(self.pack, ability) {
                    let grant = row.permission;
                    let owner = match grant.cards {
                        PlayPermissionCards::ExiledWith(owner) => owner,
                        PlayPermissionCards::OwnCard
                        | PlayPermissionCards::ZoneCards
                        | PlayPermissionCards::Granted
                        | PlayPermissionCards::Marked(_) => continue,
                    };
                    reader = true;
                    let available = match grant.frequency {
                        PlayFrequency::Unlimited => true,
                        PlayFrequency::OnceEachTurn => !recipient_spent(
                            self.graph,
                            self.player,
                            holder.handle,
                            ability.id,
                            program,
                        ),
                        // Total uses are carried by a resolution's effect.
                        PlayFrequency::Total(_) => false,
                    };
                    // A condition of the ability ("as long as an opponent
                    // lost life this turn") is not evaluated here. The view
                    // does not contradict the offer, so it stands.
                    if available
                        && holder
                            .permanent
                            .as_ref()
                            .is_some_and(|status| !status.phased_out)
                        && owner_allows(owner, self.player, Some(self.card.owner))
                        && self.admits(
                            &row,
                            holder.characteristics.controller,
                            &holder.characteristics.text_substitutions,
                        )
                    {
                        return true;
                    }
                }
            }
        }
        // Other links can be read solely by a resolution, without any
        // static record permission. Their own admission remains independent.
        !reader
            || self.own_permission()
            || self.graph.effects.iter().any(|effect| self.granted(effect))
    }

    fn own_turn(&self) -> bool {
        self.graph.turn.player.active() == Some(self.player)
    }

    fn admits(
        &self,
        row: &StaticPlayPermission<'_>,
        controller: Option<PlayerId>,
        substitutions: &[TextWordSubstitution],
    ) -> bool {
        let grant = row.permission;
        let controls_source = controller == Some(self.player);
        let open = match grant.window {
            PlayWindow::OwnTurn => controls_source && self.own_turn(),
            PlayWindow::EachPlayersTurn => self.own_turn(),
            // Only the controller can use the permission. The record does not
            // hold the witness of a window that states a condition.
            PlayWindow::AnyTurn
            | PlayWindow::Attacked(_)
            | PlayWindow::AttackedWithSource
            | PlayWindow::Controls
            | PlayWindow::CastSpell
            | PlayWindow::LoreOnSource => controls_source,
        };
        if !open || grant.zone != PlayZone::Exile || !grant.is_supported() {
            return false;
        }
        if row.binds_source {
            return false;
        }
        let accepts = |face| {
            super::marked::face_predicate(row).is_none_or(|predicate| {
                let filter = crate::game::cost_spell_filter::PermissionFilter {
                    predicate,
                    words: row.words,
                    substitutions,
                    source: None,
                };
                if self
                    .pack
                    .default_face(self.definition)
                    .is_some_and(|front| front.id == face)
                    && self.pack.split_halves(self.definition).is_none()
                {
                    return crate::game::cost_spell_filter::shown_face_matches(
                        self.pack,
                        face,
                        &self.card.characteristics,
                        filter,
                    );
                }
                crate::game::cost_spell_filter::face_matches(
                    self.pack,
                    None,
                    face,
                    &BTreeMap::new(),
                    filter,
                )
            })
        };
        if self.land {
            grant.lands()
                && accepts(self.face)
                && super::land_faces(self.pack, self.definition).all(accepts)
        } else {
            grant.spells() && accepts(self.face)
        }
    }

    fn own_permission(&self) -> bool {
        self.card.owner == self.player
            && self
                .card
                .characteristics
                .abilities
                .iter()
                .filter_map(|id| self.pack.catalog().ability(*id))
                .filter(|ability| functions_in(ability, AbilityZone::Exile))
                .any(|ability| {
                    rows(self.pack, ability).any(|(_, row)| {
                        row.permission.cards == PlayPermissionCards::OwnCard
                            && self.admits(&row, Some(self.player), &[])
                    })
                })
    }

    fn granted(&self, effect: &SemanticEffectState) -> bool {
        let rule = match &effect.kind {
            EffectKind::Query(rule) => rule,
            EffectKind::Continuous(_)
            | EffectKind::Replacement(_)
            | EffectKind::Prevention(_)
            | EffectKind::Scheduled(_)
            | EffectKind::DelayedTrigger(_) => return false,
        };
        if effect.controller != Some(self.player)
            || effect.flow.is_none()
            || rule.kind != RuleQueryKind::Permission
            || rule.query != play_grant::PLAY_GRANTED_CARD
            || rule.priority != 0
            || rule.predicate.is_some()
        {
            return false;
        }
        let Some(fields) = play_grant::grant_fields(&effect.captured) else {
            return false;
        };
        let permits =
            |face| play_grant::code_permits(self.pack, self.definition, fields.code, face);
        if *fields.card != SemanticObjectReference::Present(self.card.handle)
            || !permits(self.face)
            || self.land && !super::land_faces(self.pack, self.definition).all(permits)
            || !self.active(effect)
            || !source_matches(self.graph, self.pack, effect)
        {
            return false;
        }
        if play_grant::hidden::spell_types(fields.code).is_some() {
            return fields.remaining.is_none()
                && play_grant::hidden::printed(self.pack, effect.program)
                    == Some((fields.code, fields.terms));
        }
        let Some(program) = self.pack.catalog().program(effect.program) else {
            return false;
        };
        // The engine applies the program's gate to every effect made by
        // the program. A second, ungated instruction cannot bypass it.
        if play_gate::has_gate(&program.operations) {
            return false;
        }
        play_gate::find_permission(&program.operations, &|grant, predicate, registers| {
            if grant.cards != PlayPermissionCards::Granted
                || !(grant.zone == PlayZone::Exile || grant.zone == PlayZone::GraveyardOrExile)
                || !grant.is_supported()
                || grant.window != PlayWindow::AnyTurn
                || grant.terms != fields.terms
            {
                return None;
            }
            let available = match grant.frequency {
                PlayFrequency::Unlimited => fields.remaining.is_none(),
                PlayFrequency::Total(limit) => fields.remaining.is_some_and(|left| left <= limit),
                PlayFrequency::OnceEachTurn => false,
            };
            let code = if let Some(predicate) = predicate {
                let words = registers
                    .iter()
                    .map(|register| {
                        play_gate::word(&program.operations, *register).map(str::to_owned)
                    })
                    .collect::<Option<Vec<_>>>()?;
                play_grant::filtered_code(self.pack, self.definition, grant.actions, |face| {
                    crate::game::cost_spell_filter::face_matches_words(
                        self.pack, None, face, predicate, &words,
                    )
                })?
            } else {
                play_grant::action_code(grant.actions)
            };
            (available && code == fields.code).then_some(())
        })
        .is_some()
    }

    fn active(&self, effect: &SemanticEffectState) -> bool {
        let turn = self.graph.turn.turn;
        match &effect.duration {
            Duration::Permanent => true,
            Duration::UntilEndOfTurn(scope) => scope.turn == turn,
            Duration::UntilEndOfCombat(scope) => scope.turn == turn && self.graph.combat.is_some(),
            Duration::WhileSource(source) | Duration::WhileSourceControlled(source) => {
                effect.source == SemanticCostSource::Object(*source)
                    && self.graph.battlefield.iter().any(|row| {
                        *source == SemanticObjectReference::Present(row.handle)
                            && row
                                .permanent
                                .as_ref()
                                .is_some_and(|state| !state.phased_out)
                            && (effect.duration == Duration::WhileSource(*source)
                                || row.characteristics.controller == Some(self.player))
                    })
            }
            Duration::DuringNextTurn {
                player,
                created_during,
                ..
            } => {
                *player == self.player
                    && self.own_turn()
                    && *created_during != turn
                    && self.graph.history.turns.contains(created_during)
            }
            Duration::UntilNextTurn { created_during, .. }
            | Duration::UntilNextStep { created_during, .. } => *created_during == turn,
            Duration::ForecastReveal { .. }
            | Duration::MiracleReveal { .. }
            | Duration::UntilControllerUntap(_)
            | Duration::WhileSourceRemainsTapped { .. }
            | Duration::UntilEvent(_)
            | Duration::Uses(_)
            | Duration::UntilOccurrence { .. } => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::graveyard_spell_permission::USED_GRAVEYARD_GRANT;
    use crate::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
    use crate::state::{GameInt, RuleQueryEffect, TurnIdRef};
    use crate::{
        MagicEngine, PuzzleCard, PuzzleSetup, SemanticDesignation, SemanticDesignationHandle,
        SemanticEffectHandle, SemanticLocation, SemanticRegionHandle, ViewerProjection,
    };
    use vizier_core::{Hash256, MatchId};

    const PLAYER: PlayerId = PlayerId(1);
    const OTHER: PlayerId = PlayerId(2);

    fn fixture() -> (CardPack, SemanticReferenceGraph, MagicView) {
        fixture_with("You may cast spells from among cards exiled with this creature.")
    }

    fn fixture_with(permission: &str) -> (CardPack, SemanticReferenceGraph, MagicView) {
        let keeper = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000d301",
            "name": "Generic Keeper",
            "layout": "normal",
            "mana_cost": "{2}",
            "type_line": "Creature — Human",
            "oracle_text": format!("{{T}}: Exile the top card of your library.\n{permission}"),
            "keywords": [],
            "power": "1",
            "toughness": "1",
        });
        let spoils = include_str!("../../tests/printed_recipient_roots/share-the-spoils.jsonl");
        let pack = CardPack::from_json_lines(&format!("{spoils}\n{keeper}")).unwrap();
        let cards = [
            ("Share the Spoils", OTHER, ZoneKind::Battlefield),
            ("Generic Keeper", PLAYER, ZoneKind::Battlefield),
            ("Forest", OTHER, ZoneKind::Exile),
            ("Grizzly Bears", OTHER, ZoneKind::Exile),
            ("Mountain", PLAYER, ZoneKind::Library),
            ("Mountain", OTHER, ZoneKind::Library),
        ]
        .map(|(name, owner, zone)| PuzzleCard {
            definition: pack.id_for_name(name).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .to_vec();
        let mut engine = MagicEngine::new_puzzle(
            MatchId([110; 16]),
            [110; 32],
            pack.clone(),
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        let mut driver = crate::game::test_support::Driver::new();
        driver.enter_main(&mut engine);
        // The enchantment entered during setup. Its trigger occupies
        // the stack until both players pass. Only then can a land be played.
        driver.resolve(&mut engine);
        assert!(
            engine
                .objects_in(engine.location(ZoneKind::Stack, None))
                .is_empty()
        );
        let cursor = ObservationCursor::new(
            StreamScope {
                session: engine.match_id().0,
                recipient: PLAYER,
                rules: pack.ruleset().hash(),
                content: pack.canonical_hash(),
                schema: CURSOR_SCHEMA,
            },
            Position {
                sequence: 0,
                digest: Hash256::ZERO,
            },
        )
        .unwrap();
        let player = engine
            .player_view(
                &mut ViewerProjection::for_player_view(PLAYER, 7),
                cursor,
                |player, kind| {
                    Some(SemanticLocation {
                        region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                        container: None,
                    })
                },
            )
            .unwrap();
        let mut graph = player.recipient().graph().clone();
        let mut view = player.view().clone();
        view.actions.truncate(1);
        let cards = ["Forest", "Grizzly Bears"].map(|name| {
            graph
                .zones
                .iter()
                .flat_map(|zone| &zone.cards)
                .find(|card| card.representation.card_definition() == pack.id_for_name(name))
                .unwrap()
                .handle
        });
        for source in &mut graph.battlefield {
            for (index, handle) in cards.iter().enumerate() {
                source.designations.push(SemanticDesignation {
                    id: SemanticDesignationHandle(index as u64 + 1),
                    kind: exile_record::EXILED_WITH_DESIGNATION,
                    slot: 0,
                    value: TypedValue::Object(SemanticObjectReference::Present(*handle)),
                    source: SemanticCostSource::Rule(exile_record::EXILED_WITH_RULE),
                    created_at: graph.history.turn_started_at,
                    duration: Duration::Permanent,
                });
            }
        }
        view.actions[0].source = Some(cards[0].0);
        view.actions[0].kind = VisibleActionKind::PlayLand;
        (pack, graph, view)
    }

    fn spend(graph: &mut SemanticReferenceGraph, pack: &CardPack) {
        let source = graph
            .battlefield
            .iter()
            .find(|card| card.owner == OTHER)
            .unwrap();
        let (ability, program) = source
            .characteristics
            .abilities
            .iter()
            .filter_map(|id| pack.catalog().ability(*id))
            .find_map(|ability| {
                rows(pack, ability)
                    .find(|(_, row)| row.permission.window == PlayWindow::EachPlayersTurn)
                    .map(|(program, _)| (ability.id, program))
            })
            .unwrap();
        graph.effects.push(SemanticEffectState {
            id: SemanticEffectHandle(1),
            game: (),
            flow: Some(()),
            source: SemanticCostSource::Object(SemanticObjectReference::Present(source.handle)),
            controller: Some(PLAYER),
            created_at: graph.history.turn_started_at,
            duration: Duration::UntilEndOfTurn(TurnIdRef {
                game: (),
                flow: (),
                turn: graph.turn.turn,
            }),
            program,
            kind: EffectKind::Query(RuleQueryEffect {
                kind: RuleQueryKind::Restriction,
                query: USED_GRAVEYARD_GRANT,
                predicate: None,
                priority: 0,
            }),
            captured: vec![TypedValue::AbilityDefinition(ability)],
        });
    }

    #[test]
    fn spent_shared_land_play_cannot_borrow_a_controller_only_spell_permission() {
        let (pack, mut graph, mut view) = fixture();
        assert!(valid(&graph, &pack, Some(&view)));
        let mut wrong_window = graph.clone();
        wrong_window.turn.phase = crate::state::PhaseKind::Combat;
        assert!(!valid(&wrong_window, &pack, Some(&view)));
        let mut wrong_priority = graph.clone();
        wrong_priority.priority = SemanticPriorityState::Unavailable;
        assert!(!valid(&wrong_priority, &pack, Some(&view)));
        view.actions[0].kind = VisibleActionKind::CastSpell;
        assert!(!valid(&graph, &pack, Some(&view)));
        view.actions[0].kind = VisibleActionKind::PlayBackFace;
        assert!(!valid(&graph, &pack, Some(&view)));
        view.actions[0].kind = VisibleActionKind::PlayLand;
        spend(&mut graph, &pack);
        assert!(!valid(&graph, &pack, Some(&view)));
        let keeper = graph
            .battlefield
            .iter()
            .position(|row| row.owner == PLAYER)
            .unwrap();
        let receipt = graph.effects[0].source;
        graph.effects[0].source = SemanticCostSource::Object(SemanticObjectReference::Present(
            graph.battlefield[keeper].handle,
        ));
        assert!(valid(&graph, &pack, Some(&view)));
        graph.effects[0].source = receipt;
        let bear = graph
            .zones
            .iter()
            .flat_map(|zone| &zone.cards)
            .find(|card| card.representation.card_definition() == pack.id_for_name("Grizzly Bears"))
            .unwrap();
        view.actions[0].source = Some(bear.handle.0);
        view.actions[0].kind = VisibleActionKind::CastSpell;
        assert!(valid(&graph, &pack, Some(&view)));
        graph.battlefield[keeper]
            .permanent
            .as_mut()
            .unwrap()
            .phased_out = true;
        assert!(!valid(&graph, &pack, Some(&view)));
        graph.battlefield[keeper]
            .permanent
            .as_mut()
            .unwrap()
            .phased_out = false;
        graph.battlefield[keeper].characteristics.controller = Some(OTHER);
        assert!(!valid(&graph, &pack, Some(&view)));
    }

    #[test]
    fn a_stated_condition_does_not_refute_the_controllers_offer() {
        let (pack, mut graph, mut view) = fixture_with(
            "During your turn, if an opponent lost life this turn, you may play lands and cast spells from among cards exiled with this creature.",
        );
        spend(&mut graph, &pack);
        assert!(valid(&graph, &pack, Some(&view)));
        let mut wrong_priority = graph.clone();
        wrong_priority.priority = SemanticPriorityState::Unavailable;
        assert!(!valid(&wrong_priority, &pack, Some(&view)));
        let keeper = graph
            .battlefield
            .iter()
            .position(|row| row.owner == PLAYER)
            .unwrap();
        let mut theirs = graph.clone();
        theirs.battlefield[keeper].characteristics.controller = Some(OTHER);
        assert!(!valid(&theirs, &pack, Some(&view)));
        view.actions[0].kind = VisibleActionKind::CastSpell;
        assert!(!valid(&graph, &pack, Some(&view)));
    }

    #[test]
    fn spent_record_needs_an_independent_live_grant_for_the_offered_face() {
        let (pack, mut graph, view) = fixture();
        spend(&mut graph, &pack);
        let mut grant = graph.effects[0].clone();
        grant.id = SemanticEffectHandle(2);
        grant.kind = EffectKind::Query(RuleQueryEffect {
            kind: RuleQueryKind::Permission,
            query: play_grant::PLAY_GRANTED_CARD,
            predicate: None,
            priority: 0,
        });
        let card =
            SemanticObjectReference::Present(AnalysisHandle(view.actions[0].source.unwrap()));
        grant.captured = vec![TypedValue::Object(card)];
        graph.effects.push(grant);
        assert!(!valid(&graph, &pack, Some(&view)));
        for (code, terms) in [(-2, 0), (2, 0), (-1, 255), (-1, 0)] {
            graph.effects[1].captured = vec![
                TypedValue::Object(card),
                TypedValue::Integer(GameInt::new(code)),
                TypedValue::Integer(GameInt::new(terms)),
            ];
            // Even valid land terms cannot come from the receipt's static program.
            assert!(!valid(&graph, &pack, Some(&view)));
        }
        let captures = &mut graph.effects[1].captured;
        assert!(play_grant::grant_fields(captures).is_some());
        captures.push(TypedValue::Integer(GameInt::ZERO));
        assert!(play_grant::grant_fields(captures).is_none());
        assert!(!valid(&graph, &pack, Some(&view)));
    }
}
