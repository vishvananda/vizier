#![forbid(unsafe_code)]
#![forbid(clippy::wildcard_enum_match_arm)]

//! Projects a Vizier `MagicEngine` + `MagicView` into a strictly redacted
//! per-viewer `magic_table_proto::SeatObservation`.

use std::collections::{BTreeMap, BTreeSet};

use magic_table_proto::{
    AttackTargetRef, CastMethodTag, CharacteristicsView, DayNightState, InFlightAnnouncement,
    KeywordInstance, LkiObjectView, LossReasonTag, ManaPoolView, ObjHandle, PermanentView,
    PlayerStatus, PlayerView, SeatId, SeatObservation, StackItemKind, StackItemView, TargetBinding,
    TargetRef, TurnHistoryFacts, ZoneKind, ZoneObjectView,
};
use vizier_content_magic::{CounterKind, ManaColor};
use vizier_core::{ObjectId, PlayerId};
use vizier_magic::state::{
    CurrentCharacteristics, ObjectReference, ObjectRole, PhaseKind as VPhase, StepKind as VStep,
};
use vizier_magic::{
    MagicEngine, MagicView, ViewerProjection, VisibleCard, VisibleDefender, VisibleMagicPlayer,
    VisiblePermanent, VisiblePermanentDefinition, VisibleStackObject, VisibleStackObjectKind,
    VisibleTarget,
};

use crate::cards::{card_ref, token_ref};
use crate::events::{
    card_ref_from_representation, is_face_down, map_end_reason_loss, map_phase_step, map_zone_kind,
    viewer_in_scope, zone_for_location,
};
use crate::handles::{ViewerStreamState, player_to_seat, seat_to_player};

const fn color_symbol(color: ManaColor) -> Option<&'static str> {
    match color {
        ManaColor::White => Some("W"),
        ManaColor::Blue => Some("U"),
        ManaColor::Black => Some("B"),
        ManaColor::Red => Some("R"),
        ManaColor::Green => Some("G"),
        ManaColor::Colorless => None,
    }
}

fn small(value: i64) -> i32 {
    i32::try_from(value).unwrap_or(0)
}

/// What the rules call a kind of counter, such as "+1/+1" or "loyalty".
fn counter_name(kind: u32) -> String {
    CounterKind::from_runtime_tag(i64::from(kind)).map_or_else(
        || format!("counter_{kind}"),
        |kind| kind.source_name().to_owned(),
    )
}

/// The name of a kind of counter and how many there are, if any.
fn counter(kind: u32, amount: i64) -> Option<(String, u32)> {
    let amount = u32::try_from(amount).ok().filter(|&count| count > 0)?;
    Some((counter_name(kind), amount))
}

/// One view of the engine together with the names this viewer's wire has for
/// what the view shows.
struct Scene<'a> {
    engine: &'a MagicEngine,
    view: MagicView,
    projection: ViewerProjection,
    viewer: Option<SeatId>,
    handles: BTreeMap<u64, ObjHandle>,
    attacking: BTreeMap<ObjHandle, AttackTargetRef>,
    blocking: BTreeMap<ObjHandle, Vec<ObjHandle>>,
}

/// What `viewer_state` may see of the engine: a seat, or the public when the
/// stream has no seat.
pub(crate) fn project_observation(
    engine: &MagicEngine,
    viewer_state: &mut ViewerStreamState,
    in_flight: Option<InFlightAnnouncement>,
) -> SeatObservation {
    let viewer = viewer_state.viewer();
    let mut projection = ViewerProjection::new(viewer.map_or(PlayerId(1), seat_to_player), 1);
    let view = engine.project_with(&mut projection);
    let handles = mint_handles(engine, &view, &projection, viewer_state);
    let (attacking, blocking) = build_combat_maps(&view, &handles);
    let scene = Scene {
        engine,
        view,
        projection,
        viewer,
        handles,
        attacking,
        blocking,
    };

    let in_pregame = is_pregame(&scene.view);
    let turn = &scene.view.turn;
    let (phase, step) = map_phase_step(turn.phase, turn.step, in_pregame);
    let active_seat = turn.active_player.map_or(SeatId(0), player_to_seat);
    let priority_seat = scene.view.priority.holder.map(player_to_seat);
    let players = scene.players();
    let (stack, lki_objects) = scene.stack(viewer_state);
    SeatObservation {
        viewer,
        turn: if in_pregame {
            0
        } else {
            u32::try_from(turn.ordinal).unwrap_or(0)
        },
        active_seat: if in_pregame { SeatId(0) } else { active_seat },
        priority_seat: if in_pregame { None } else { priority_seat },
        phase,
        step,
        passed_priority_seats: Vec::new(),
        day_night: DayNightState::Neither,
        extra_turns_queued: Vec::new(),
        in_flight,
        players,
        stack,
        lki_objects,
        global_effects: Vec::new(),
        extensions: BTreeMap::new(),
    }
}

/// Names every visible object in a fixed order, so the same engine and stream
/// always give the same handles.
fn mint_handles(
    engine: &MagicEngine,
    view: &MagicView,
    projection: &ViewerProjection,
    viewer_state: &mut ViewerStreamState,
) -> BTreeMap<u64, ObjHandle> {
    let viewer = viewer_state.viewer();
    let mut handles = BTreeMap::new();
    let mut mint = |handle: u64, zone: ZoneKind, owner: PlayerId| {
        if let Some(object) = projection.resolve(handle) {
            let key = viewer_state.key_for(object, zone, player_to_seat(owner));
            handles.insert(handle, viewer_state.handle_for(key));
        }
    };
    for permanent in &view.battlefield {
        mint(permanent.handle, ZoneKind::Battlefield, permanent.owner);
    }
    for item in view.stack.iter().rev() {
        mint(item.handle, ZoneKind::Stack, item.owner);
    }
    for player in &view.players {
        if viewer == Some(player_to_seat(player.id)) {
            for card in &player.hand {
                mint(card.handle, ZoneKind::Hand, player.id);
            }
        }
    }
    let shared = viewer
        .is_none()
        .then(|| cards_every_player_sees(engine, view, projection));
    for zone in &view.zones {
        let kind = map_zone_kind(zone.kind);
        if !matches!(
            kind,
            ZoneKind::Graveyard | ZoneKind::Exile | ZoneKind::Command
        ) {
            continue;
        }
        for card in &zone.cards {
            let public = shared.as_ref().is_none_or(|seen| {
                projection
                    .resolve(card.handle)
                    .is_some_and(|object| seen.contains(&object))
            });
            if public {
                mint(card.handle, kind, card.owner);
            }
        }
    }
    handles
}

/// The opening procedure runs inside the untap step of turn one, before any
/// player could have priority. Every viewer sees this alike, whoever decides.
fn is_pregame(view: &MagicView) -> bool {
    view.turn.ordinal == 1
        && view.turn.phase == VPhase::Beginning
        && view.turn.step == Some(VStep::Untap)
        && view.priority.holder.is_none()
}

/// The zone cards whose faces every player sees. A spectator borrows the view
/// of one player, and this keeps that player's private knowledge, such as a
/// card that only they may look at in exile, out of the public view.
fn cards_every_player_sees(
    engine: &MagicEngine,
    view: &MagicView,
    projection: &ViewerProjection,
) -> BTreeSet<ObjectId> {
    let mut shared = visible_zone_cards(view, projection);
    for player in &view.players {
        if player.id != view.viewer {
            let mut other = ViewerProjection::new(player.id, 1);
            let other_view = engine.project_with(&mut other);
            let seen = visible_zone_cards(&other_view, &other);
            shared.retain(|object| seen.contains(object));
        }
    }
    shared
}

fn visible_zone_cards(view: &MagicView, projection: &ViewerProjection) -> BTreeSet<ObjectId> {
    view.zones
        .iter()
        .flat_map(|zone| &zone.cards)
        .filter_map(|card| projection.resolve(card.handle))
        .collect()
}

fn build_combat_maps(
    view: &MagicView,
    handles: &BTreeMap<u64, ObjHandle>,
) -> (
    BTreeMap<ObjHandle, AttackTargetRef>,
    BTreeMap<ObjHandle, Vec<ObjHandle>>,
) {
    let mut attacking = BTreeMap::new();
    let mut blocking: BTreeMap<ObjHandle, Vec<ObjHandle>> = BTreeMap::new();
    if let Some(combat) = &view.combat {
        for atk in &combat.attackers {
            let Some(&ah) = handles.get(&atk.attacker) else {
                continue;
            };
            let target = match atk.attack_defender {
                Some(VisibleDefender::Player(p)) => AttackTargetRef::Player {
                    seat: player_to_seat(p),
                },
                Some(VisibleDefender::Planeswalker(pw)) => {
                    if let Some(&pwh) = handles.get(&pw) {
                        AttackTargetRef::Planeswalker { handle: pwh }
                    } else {
                        AttackTargetRef::Player {
                            seat: player_to_seat(atk.defender),
                        }
                    }
                }
                Some(VisibleDefender::Battle(battle)) => {
                    if let Some(&bh) = handles.get(&battle) {
                        AttackTargetRef::Battle { handle: bh }
                    } else {
                        AttackTargetRef::Player {
                            seat: player_to_seat(atk.defender),
                        }
                    }
                }
                None => AttackTargetRef::Player {
                    seat: player_to_seat(atk.defender),
                },
            };
            attacking.insert(ah, target);
        }
        for blk in &combat.blockers {
            let Some(&bh) = handles.get(&blk.blocker) else {
                continue;
            };
            let atks: Vec<ObjHandle> = blk
                .attackers
                .iter()
                .filter_map(|a| handles.get(a).copied())
                .collect();
            if !atks.is_empty() {
                blocking.insert(bh, atks);
            }
        }
    }
    (attacking, blocking)
}

impl Scene<'_> {
    fn players(&self) -> Vec<PlayerView> {
        self.view
            .players
            .iter()
            .map(|player| self.player(player))
            .collect()
    }

    fn player(&self, player: &VisibleMagicPlayer) -> PlayerView {
        let seat = player_to_seat(player.id);
        let amount = |value: i64| u32::try_from(value.max(0)).unwrap_or(0);
        let state = self
            .engine
            .state()
            .active_instance()
            .players
            .get(&player.id);
        PlayerView {
            seat,
            status: player_status(self.engine, player.id),
            controlled_by: self
                .engine
                .decision_authority_for(player.id)
                .map_or(seat, player_to_seat),
            life: i32::try_from(player.life).unwrap_or(0),
            starting_life: state.map_or(0, |state| {
                i32::try_from(state.starting_life.get()).unwrap_or(0)
            }),
            counters: BTreeMap::new(),
            designations: Vec::new(),
            mana_pool: ManaPoolView {
                white: amount(player.mana.white),
                blue: amount(player.mana.blue),
                black: amount(player.mana.black),
                red: amount(player.mana.red),
                green: amount(player.mana.green),
                colorless: amount(player.mana.colorless),
                restricted_units: Vec::new(),
            },
            hand_count: player.hand_size,
            library_count: player.library_size,
            sideboard_count: 0,
            hand: (self.viewer == Some(seat)).then(|| {
                player
                    .hand
                    .iter()
                    .filter_map(|card| self.zone_card(card))
                    .collect()
            }),
            known_hand_cards: Vec::new(),
            known_library: Vec::new(),
            battlefield: self
                .view
                .battlefield
                .iter()
                .filter(|permanent| permanent.controller == player.id)
                .filter_map(|permanent| self.permanent(permanent))
                .collect(),
            graveyard: self.zone_cards(ZoneKind::Graveyard, player.id),
            exile: self.zone_cards(ZoneKind::Exile, player.id),
            command: self.zone_cards(ZoneKind::Command, player.id),
            commander_damage_taken: BTreeMap::new(),
            turn_history: TurnHistoryFacts {
                lands_played: state.map_or(0, |state| amount(state.turn_usage.lands_played.get())),
                land_play_limit: 1,
                cards_drawn: 0,
                spells_cast: 0,
                noncreature_spells_cast: 0,
                creatures_died: 0,
                nonland_permanents_entered: 0,
                life_gained: 0,
                life_lost: 0,
                combat_damage_taken: 0,
                total_damage_taken: 0,
                attackers_declared_count: 0,
                descended: false,
                committed_crime: false,
            },
        }
    }

    fn zone_card(&self, card: &VisibleCard) -> Option<ZoneObjectView> {
        Some(ZoneObjectView {
            handle: *self.handles.get(&card.handle)?,
            owner: player_to_seat(card.owner),
            card: Some(card_ref(self.engine.card_pack(), card.definition)),
            face_down: false,
            counters: BTreeMap::new(),
            play_permissions: Vec::new(),
            commander_cast_count: None,
        })
    }

    fn zone_cards(&self, kind: ZoneKind, player: PlayerId) -> Vec<ZoneObjectView> {
        self.view
            .zones
            .iter()
            .filter(|zone| {
                map_zone_kind(zone.kind) == kind && zone.owner.is_none_or(|owner| owner == player)
            })
            .flat_map(|zone| &zone.cards)
            .filter(|card| card.owner == player)
            .filter_map(|card| self.zone_card(card))
            .collect()
    }

    fn permanent(&self, permanent: &VisiblePermanent) -> Option<PermanentView> {
        let handle = *self.handles.get(&permanent.handle)?;
        let controller = player_to_seat(permanent.controller);
        let sees_face = !permanent.face_down || self.viewer == Some(controller);
        let pack = self.engine.card_pack();
        let card = match permanent.definition {
            VisiblePermanentDefinition::Card(definition) if sees_face => {
                Some(card_ref(pack, definition))
            }
            VisiblePermanentDefinition::Token(definition) if sees_face => {
                Some(token_ref(pack, definition))
            }
            VisiblePermanentDefinition::Card(_)
            | VisiblePermanentDefinition::Token(_)
            | VisiblePermanentDefinition::FaceDown => None,
        };
        let detail = self
            .view
            .permanent_details
            .iter()
            .find(|detail| detail.handle == permanent.handle);
        let counters = detail
            .into_iter()
            .flat_map(|detail| &detail.counters)
            .filter_map(|seen| counter(seen.kind, seen.amount))
            .collect();
        Some(PermanentView {
            handle,
            owner: player_to_seat(permanent.owner),
            controller,
            controlled_since_turn: 0,
            card,
            copiable_card: None,
            derived: self.characteristics(permanent),
            counters,
            modifiers_summary: Vec::new(),
            attached_to: None,
            paired_with: None,
            linked_objects: Vec::new(),
            chosen_values: Vec::new(),
            attacking: self.attacking.get(&handle).copied(),
            became_blocked: false,
            blocked_by: Vec::new(),
            blocking: self.blocking.get(&handle).cloned().unwrap_or_default(),
            dealt_first_strike_damage: false,
            band_id: None,
            tapped: permanent.tapped,
            summoning_sick: detail.is_some_and(|detail| detail.summoning_sick),
            face_down: permanent.face_down,
            is_token: matches!(permanent.definition, VisiblePermanentDefinition::Token(_)),
            is_copy: false,
            phased_out: detail.is_some_and(|detail| detail.phased_out),
            transformed: false,
            flipped: false,
            damage_marked: u32::try_from(permanent.damage.max(0)).unwrap_or(0),
            deathtouch_damage_marked: false,
        })
    }

    fn characteristics(&self, permanent: &VisiblePermanent) -> CharacteristicsView {
        let mut out = CharacteristicsView::default();
        if let Some(current) = self
            .projection
            .resolve(permanent.handle)
            .and_then(|object| self.engine.current_characteristics(object).ok())
        {
            self.describe(&current, &mut out);
        }
        out.colors = permanent
            .colors
            .iter()
            .filter_map(|&color| color_symbol(color).map(str::to_owned))
            .collect();
        out.power = permanent.power.map(small);
        out.toughness = permanent.toughness.map(small);
        out
    }

    fn describe(&self, current: &CurrentCharacteristics, out: &mut CharacteristicsView) {
        out.colors = ManaColor::ALL
            .into_iter()
            .filter(|&color| current.colors.contains(color))
            .filter_map(|color| color_symbol(color).map(str::to_owned))
            .collect();
        out.power = current.power.map(|value| small(value.get()));
        out.toughness = current.toughness.map(|value| small(value.get()));
        let names = &self.engine.card_pack().catalog().registries;
        let line = &current.type_line;
        out.supertypes
            .extend(line.supertypes.as_slice().iter().filter_map(|&kind| {
                names
                    .supertypes
                    .get(kind)
                    .map(|entry| entry.external_id.clone())
            }));
        out.types
            .extend(line.card_types.as_slice().iter().filter_map(|&kind| {
                names
                    .card_types
                    .get(kind)
                    .map(|entry| entry.external_id.clone())
            }));
        out.subtypes
            .extend(line.subtypes.as_slice().iter().filter_map(|&kind| {
                names
                    .subtypes
                    .get(kind)
                    .map(|entry| entry.external_id.clone())
            }));
        out.keywords
            .extend(current.keywords.as_slice().iter().filter_map(|&keyword| {
                let entry = names.keywords.get(keyword)?;
                Some(KeywordInstance::Simple {
                    name: entry.external_id.to_ascii_lowercase().replace(' ', "_"),
                })
            }));
        out.loyalty = current.loyalty.map(|value| small(value.get()));
        out.defense = current.defense.map(|value| small(value.get()));
    }

    /// The stack from the top down, and the departed sources it still names.
    fn stack(
        &self,
        viewer_state: &mut ViewerStreamState,
    ) -> (Vec<StackItemView>, Vec<LkiObjectView>) {
        let mut stack = Vec::with_capacity(self.view.stack.len());
        let mut departed: Vec<LkiObjectView> = Vec::new();
        for (index, item) in self.view.stack.iter().rev().enumerate() {
            let Some(&handle) = self.handles.get(&item.handle) else {
                continue;
            };
            let kind = stack_item_kind(item.object_kind);
            let mut source_handle = None;
            if kind != StackItemKind::Spell {
                let seen = item.source.and_then(|source| self.handles.get(&source));
                source_handle = seen.copied().or_else(|| {
                    let view = match item.source {
                        Some(source) => self.emblem_source(item, source, viewer_state),
                        None => self.departed_source(item, viewer_state),
                    }?;
                    let handle = view.handle;
                    if departed.iter().all(|other| other.handle != handle) {
                        departed.push(view);
                    }
                    Some(handle)
                });
            }
            stack.push(self.stack_item(index, item, handle, kind, source_handle));
        }
        (stack, departed)
    }

    /// A source that exists but that no zone of the observation lists, which
    /// an emblem is. A spectator borrows the view of one player, and what only
    /// that player sees is no source to a spectator.
    fn emblem_source(
        &self,
        item: &VisibleStackObject,
        source: u64,
        viewer_state: &mut ViewerStreamState,
    ) -> Option<LkiObjectView> {
        let object = self.projection.resolve(source)?;
        let state = self.engine.state().active_object(object)?;
        let (zone, _) = zone_for_location(self.engine, state.location);
        if self.viewer.is_none() && zone != ZoneKind::Command {
            return None;
        }
        Some(LkiObjectView {
            handle: viewer_state.last_handle(object, zone, player_to_seat(item.owner)),
            last_zone: zone,
            owner: player_to_seat(item.owner),
            controller: player_to_seat(item.controller),
            card: item
                .source_definition
                .map(|definition| card_ref(self.engine.card_pack(), definition)),
            derived: CharacteristicsView::default(),
            counters: BTreeMap::new(),
        })
    }

    /// The source of an ability as it last was, if the viewer could see it
    /// then. A source that was face down stays unnamed.
    fn departed_source(
        &self,
        item: &VisibleStackObject,
        viewer_state: &mut ViewerStreamState,
    ) -> Option<LkiObjectView> {
        let state = self.engine.state();
        let ability = state.active_object(self.projection.resolve(item.handle)?)?;
        let ObjectRole::StackAbility(ability) = &ability.role else {
            return None;
        };
        let ObjectReference::LastKnown(id) = ability.source else {
            return None;
        };
        let known = state.last_known.get(id)?;
        let seen = viewer_in_scope(self.viewer, &known.visibility)
            || self.viewer.is_some() && item.source_definition.is_some();
        if !seen {
            return None;
        }
        let object = &known.object;
        let (zone, _) = zone_for_location(self.engine, object.location);
        let owner = player_to_seat(known.effective_owner);
        let mut view = LkiObjectView {
            handle: viewer_state.last_handle(object.id, zone, owner),
            last_zone: zone,
            owner,
            controller: known
                .characteristics
                .controller
                .map_or(owner, player_to_seat),
            card: None,
            derived: CharacteristicsView::default(),
            counters: object
                .counters
                .iter()
                .filter_map(|(kind, amount)| counter(kind.0, amount.get()))
                .collect(),
        };
        if !is_face_down(&object.representation) {
            view.card = card_ref_from_representation(self.engine, &object.representation);
            self.describe(&known.characteristics, &mut view.derived);
        }
        Some(view)
    }

    fn stack_item(
        &self,
        index: usize,
        item: &VisibleStackObject,
        handle: ObjHandle,
        kind: StackItemKind,
        source_handle: Option<ObjHandle>,
    ) -> StackItemView {
        let controller = player_to_seat(item.controller);
        let sees_card = !item.face_down || self.viewer == Some(controller);
        // A source that a spectator cannot see has no name for them either.
        let source_definition = item
            .source_definition
            .filter(|_| self.viewer.is_some() || source_handle.is_some());
        let below = self.view.stack.len().saturating_sub(1 + index);
        StackItemView {
            handle,
            position_from_top: u32::try_from(index).unwrap_or(0),
            position_from_bottom: u32::try_from(below).unwrap_or(0),
            kind,
            controller,
            owner: player_to_seat(item.owner),
            card: item
                .definition
                .or(source_definition)
                .filter(|_| sees_card)
                .map(|definition| card_ref(self.engine.card_pack(), definition)),
            source_handle,
            ability_ordinal: None,
            ability_text: None,
            cast_method: (kind == StackItemKind::Spell).then_some(CastMethodTag::Normal),
            modes_chosen: Vec::new(),
            x_value: item
                .variables
                .first()
                .map(|variable| u32::try_from(variable.value.get().max(0)).unwrap_or(0)),
            targets: item
                .targets
                .iter()
                .enumerate()
                .filter_map(|(slot, &target)| {
                    Some(TargetBinding {
                        slot_id: u16::try_from(slot).unwrap_or(0),
                        target: self.target(target)?,
                    })
                })
                .collect(),
            divisions: Vec::new(),
            paid_choices: Vec::new(),
        }
    }

    fn target(&self, target: VisibleTarget) -> Option<TargetRef> {
        match target {
            VisibleTarget::Player(player) => Some(TargetRef::Player {
                seat: player_to_seat(player),
            }),
            VisibleTarget::Handle(handle) => Some(TargetRef::Object {
                handle: *self.handles.get(&handle)?,
            }),
            VisibleTarget::Team(_) => None,
        }
    }
}

const fn stack_item_kind(kind: Option<VisibleStackObjectKind>) -> StackItemKind {
    match kind {
        Some(VisibleStackObjectKind::Spell) | None => StackItemKind::Spell,
        Some(VisibleStackObjectKind::ActivatedAbility) => StackItemKind::ActivatedAbility,
        Some(
            VisibleStackObjectKind::TriggeredAbility
            | VisibleStackObjectKind::ReflexiveTriggeredAbility,
        ) => StackItemKind::TriggeredAbility,
    }
}

fn player_status(engine: &MagicEngine, player: PlayerId) -> PlayerStatus {
    let Some(ps) = engine.state().active_instance().players.get(&player) else {
        return PlayerStatus::Active;
    };
    match ps.participation {
        vizier_magic::state::PlayerParticipation::Playing => PlayerStatus::Active,
        vizier_magic::state::PlayerParticipation::Lost { reason, .. } => PlayerStatus::Lost {
            reason: map_end_reason_loss(reason),
        },
        vizier_magic::state::PlayerParticipation::Conceded { .. }
        | vizier_magic::state::PlayerParticipation::Left { .. } => PlayerStatus::Lost {
            reason: LossReasonTag::Conceded,
        },
    }
}
