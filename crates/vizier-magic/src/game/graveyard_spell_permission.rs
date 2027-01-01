//! Source-scoped cast grants from a graveyard or a library top, and their
//! committed use receipts.

use super::play_permission::Grants;
use crate::state::TurnId;
use std::collections::BTreeSet;
use vizier_content_magic::AbilityDefId;
use vizier_core::{ObjectId, PlayerId};

/// A nested game and its flow have independent turn counters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct UsageScope {
    pub game: vizier_engine::ids::GameInstanceId,
    pub flow: vizier_engine::ids::FlowId,
}

/// One concrete ability of one battlefield incarnation, not a card name or
/// the current controller of the spell being cast.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct GrantKey {
    pub source: ObjectId,
    pub ability: AbilityDefId,
    pub player: PlayerId,
}

/// Typed source-controlled permission. It neither changes mana costs nor
/// changes the timing rules for the spell.
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct PermanentGraveyardGrant {
    pub key: GrantKey,
    pub maximum_mana_value: u32,
}

/// Inputs must be obtained from authoritative game state and the announced
/// spell face; `spell_mana_value` includes any announced X. Land plays are not
/// spells and must never set `permanent_spell`.
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct CastObservation {
    pub scope: UsageScope,
    pub player: PlayerId,
    pub active_player: PlayerId,
    pub turn: TurnId,
    pub card: ObjectId,
    pub graveyard_owner: PlayerId,
    /// Authenticated player's graveyard location at announcement.
    pub origin: crate::state::ObjectLocation,
    pub grant_live_and_controlled: bool,
    pub permanent_spell: bool,
    pub spell_mana_value: i64,
    /// The ordinary cast gate has accepted priority, timing and the chosen face.
    /// It must include legitimate flash permissions, not assume sorcery timing.
    pub ordinary_cast_gate: bool,
}

/// Only an event owner holding this prepared grant can record its use. A
/// preparation is not a receipt and changes no usage state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct PreparedUse {
    scope: UsageScope,
    key: GrantKey,
    turn: TurnId,
    card: ObjectId,
    origin: crate::state::ObjectLocation,
}

/// A prepared grant becomes a use only after the casting path records this
/// particular permission as selected. An intrinsic graveyard permission is a
/// different choice even if its committed zone transition looks identical.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct SelectedUse(PreparedUse);

#[cfg(test)]
impl PreparedUse {
    pub fn select(self, selected: Option<GrantKey>) -> Option<SelectedUse> {
        (selected == Some(self.key)).then_some(SelectedUse(self))
    }
}

/// Evidence from the cast owner after all choices and costs have committed.
/// A zone move carrying a Spell role alone is not proof of a completed cast.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct CompletedCastReceipt {
    scope: UsageScope,
    prepared: PreparedUse,
    stack: crate::state::ObjectLocation,
}

impl CompletedCastReceipt {
    pub fn from_request(
        selected: SelectedUse,
        scope: UsageScope,
        stack: crate::state::ObjectLocation,
        request: &crate::state::ZoneChangeRequest,
    ) -> Option<Self> {
        let prepared = selected.0;
        let crate::state::ZoneDestination::Move {
            game,
            location,
            role,
            ..
        } = &request.destination
        else {
            return None;
        };
        let crate::state::ObjectRole::Spell(spell) = role.as_ref() else {
            return None;
        };
        if scope != prepared.scope
            || !request.completed_cast
            || request.object != prepared.card
            || *game != scope.game
            || *location != stack
            || spell.controller != prepared.key.player
            || spell.cast_from != prepared.origin
            || matches!(spell.cast_via, crate::state::CastMethod::Copy)
        {
            return None;
        }
        Some(Self {
            scope,
            prepared,
            stack,
        })
    }
}

/// Scratch representation of committed uses. This is deliberately not added
/// to game state or wire until the event, hash and recipient contracts exist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct CommittedUses {
    scope: UsageScope,
    turn: TurnId,
    used: BTreeSet<GrantKey>,
}

impl CommittedUses {
    pub fn new(scope: UsageScope, turn: TurnId) -> Self {
        Self {
            scope,
            turn,
            used: BTreeSet::new(),
        }
    }

    /// Caller must invoke only while applying the turn transition.
    #[cfg(test)]
    pub fn begin_turn(&mut self, turn: TurnId) -> bool {
        if turn.0 <= self.turn.0 {
            return false;
        }
        self.turn = turn;
        self.used.clear();
        true
    }

    #[cfg(test)]
    pub fn prepare(
        &self,
        grant: PermanentGraveyardGrant,
        observed: CastObservation,
    ) -> Option<PreparedUse> {
        (self.scope == observed.scope
            && self.turn == observed.turn
            && grant.key.player == observed.player
            && observed.active_player == observed.player
            && observed.graveyard_owner == observed.player
            && observed.grant_live_and_controlled
            && observed.permanent_spell
            && observed.ordinary_cast_gate
            && (0..=i64::from(grant.maximum_mana_value)).contains(&observed.spell_mana_value)
            && !self.used.contains(&grant.key))
        .then_some(PreparedUse {
            scope: observed.scope,
            key: grant.key,
            turn: observed.turn,
            card: observed.card,
            origin: observed.origin,
        })
    }

    /// The event owner calls this only as part of committing the same batch.
    /// A copy, unrelated transition, wrong player or non-stack successor never
    /// consumes the grant. Persisting the result with the batch remains a
    /// separate integration gate.
    pub fn record_committed(
        &mut self,
        selected: SelectedUse,
        receipt: CompletedCastReceipt,
        turn: TurnId,
        batch: &crate::state::ZoneChangeBatch,
    ) -> bool {
        let prepared = selected.0;
        if receipt.scope != self.scope
            || receipt.prepared != prepared
            || batch.game != receipt.scope.game
        {
            return false;
        }
        let found = batch
            .transitions
            .iter()
            .filter(|transition| {
                transition.old_object == prepared.card
                    && transition.from.location == prepared.origin
            })
            .flat_map(|transition| transition.successors.iter())
            .filter_map(|successor| match &successor.object.role {
                crate::state::ObjectRole::Spell(spell)
                    if successor.object.location == receipt.stack
                        && spell.cast_from == prepared.origin =>
                {
                    match spell.cast_via {
                        crate::state::CastMethod::Normal
                        | crate::state::CastMethod::Alternative(_) => Some(spell.controller),
                        crate::state::CastMethod::Copy => None,
                    }
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        matches!(found.as_slice(), [player] if self.record_matched(prepared, *player, turn, prepared.card))
    }

    fn record_matched(
        &mut self,
        prepared: PreparedUse,
        player: PlayerId,
        turn: TurnId,
        card: ObjectId,
    ) -> bool {
        turn == self.turn
            && prepared.turn == turn
            && prepared.key.player == player
            && prepared.card == card
            && self.used.insert(prepared.key)
    }
}

/// The committed usage survives checkpointing and recipient reconstruction.
/// It is tied to the precise source incarnation, ability, and turn flow,
/// not to all spells cast from the graveyard.
pub(super) const USED_GRAVEYARD_GRANT: crate::state::RuleTag = crate::state::RuleTag(116_011);

pub(super) fn decode_grant(
    pack: &crate::CardPack,
    ability: AbilityDefId,
) -> Option<(vizier_content_magic::ProgramId, u16)> {
    let id = pack.catalog().ability(ability)?.primary_program()?;
    let (program, _) = pack.verified_program(id)?;
    let maximum = vizier_rules::graveyard_cast_permission::decode(program)?;
    Some((id, maximum))
}

fn grant_program(
    query: super::query::RulesQuery<'_>,
    ability: AbilityDefId,
) -> Option<vizier_content_magic::ProgramId> {
    decode_grant(query.pack, ability)
        .map(|(id, _)| id)
        .or_else(|| super::play_permission::limited_program(query.pack, ability))
        .or_else(|| super::offered_cost::limited_program(query.pack, ability))
}

/// Whether the recipient's public effects record this turn's use of the
/// permission of `ability` on the object at `handle`.
pub(crate) fn recipient_spent(
    graph: &crate::SemanticReferenceGraph,
    player: PlayerId,
    handle: crate::AnalysisHandle,
    ability: AbilityDefId,
    program: vizier_content_magic::ProgramId,
) -> bool {
    use crate::state::{Duration, EffectKind, RuleQueryKind, TypedValue};
    graph.effects.iter().any(|effect| {
        effect.source
            == crate::SemanticCostSource::Object(crate::SemanticObjectReference::Present(handle))
            && effect.controller == Some(player)
            && effect.program == program
            && matches!(&effect.duration, Duration::UntilEndOfTurn(turn) if turn.turn == graph.turn.turn)
            && matches!(&effect.kind, EffectKind::Query(rule)
                if rule.kind == RuleQueryKind::Restriction
                    && rule.query == USED_GRAVEYARD_GRANT
                    && rule.priority == 0
                    && rule.predicate.is_none())
            && matches!(&effect.captured[..], [TypedValue::AbilityDefinition(id)] if *id == ability)
    })
}

pub(super) fn spent_key(
    query: super::query::RulesQuery<'_>,
    effect: &crate::state::EffectState,
) -> Option<GrantKey> {
    use crate::state::{Duration, EffectKind, ObjectRole, RuleQueryKind, RulesSource, TypedValue};
    let (
        RulesSource::Object(source),
        Some(player),
        Duration::UntilEndOfTurn(turn),
        EffectKind::Query(rule),
        [TypedValue::AbilityDefinition(ability)],
    ) = (
        &effect.source,
        effect.controller,
        &effect.duration,
        &effect.kind,
        effect.captured.as_slice(),
    )
    else {
        return None;
    };
    if effect.game != query.address().game
        || effect.flow != Some(query.active_flow_id())
        || turn.game != effect.game
        || Some(turn.flow) != effect.flow
        || rule.kind != RuleQueryKind::Restriction
        || rule.query != USED_GRAVEYARD_GRANT
        || rule.priority != 0
        || rule.predicate.is_some()
        || Some(effect.program) != grant_program(query, *ability)
        || !query.duration_active(&effect.duration)
    {
        return None;
    }
    let source = query.reference_object(source)?;
    matches!(source.role, ObjectRole::Permanent(_)).then_some(GrantKey {
        source: source.id,
        ability: *ability,
        player,
    })
}

pub(super) fn spent(query: super::query::RulesQuery<'_>, grant: GrantKey) -> bool {
    query
        .rule_effects(USED_GRAVEYARD_GRANT)
        .any(|(_, effect)| spent_key(query, effect) == Some(grant))
}

/// Spell-face characteristics and announced mana value shared by the engine
/// and the recipient offer admission. This does not authorize the cast.
pub(super) fn permanent_spell_value(
    pack: &crate::CardPack,
    face: vizier_content_magic::FaceDefId,
    announced: &crate::state::StackChoices,
) -> Option<i64> {
    use vizier_content_magic::PermanentType;
    let catalog = pack.catalog();
    let face_row = catalog.face(face)?;
    let value = pack.mana_value(face, &announced.variables)?;
    let excluded = value.get() < 0
        || pack
            .land_type()
            .is_some_and(|kind| face_row.type_line.card_types.contains(&kind))
        || (catalog
            .registries
            .card_types
            .id_for("Battle")
            .is_none_or(|id| !face_row.type_line.card_types.contains(&id))
            && [
                PermanentType::Artifact,
                PermanentType::Creature,
                PermanentType::Enchantment,
                PermanentType::Planeswalker,
            ]
            .into_iter()
            .all(|kind| {
                pack.permanent_type_id(kind)
                    .is_none_or(|id| !face_row.type_line.card_types.contains(&id))
            }));
    (!excluded).then_some(value.get())
}

/// The permissions that this cast can use: all of them that allow it, less
/// those that the choice of a gift rules out.
pub(super) fn grants(
    engine: &super::MagicEngine,
    player: PlayerId,
    card: ObjectId,
    face: vizier_content_magic::FaceDefId,
    announced: &crate::state::StackChoices,
) -> Grants {
    let mut grants = every_grant(engine, player, card, face, announced);
    let elected = announced
        .offered
        .filter(|ability| super::play_rider::is_permission(&engine.pack, *ability));
    if elected.is_some() || !grants.termed.is_empty() {
        let plain = plain_library_cast(engine, player, card, face);
        let gives = |ability| super::play_rider::has(&engine.pack, ability);
        super::play_rider::settle(&mut grants, elected, gives, plain);
    }
    grants
}

/// Whether nothing but two or more permissions that the player chooses
/// between allows this cast, so that they name one as they announce it.
pub(super) fn permission_choice_only(
    engine: &super::MagicEngine,
    player: PlayerId,
    card: ObjectId,
    face: vizier_content_magic::FaceDefId,
    announced: &crate::state::StackChoices,
) -> bool {
    announced.offered.is_none()
        && permission_choices(engine, player, card, face, announced).len() > 1
        && !grants(engine, player, card, face, announced).allows_one()
}

/// The permissions that the player can name for this cast.
pub(super) fn permission_choices(
    engine: &super::MagicEngine,
    player: PlayerId,
    card: ObjectId,
    face: vizier_content_magic::FaceDefId,
    announced: &crate::state::StackChoices,
) -> Vec<AbilityDefId> {
    let grants = every_grant(engine, player, card, face, announced);
    if grants.once.len() + grants.termed.len() == 0 {
        return Vec::new();
    }
    super::play_rider::choosable(
        &grants,
        |ability| super::play_rider::has(&engine.pack, ability),
        plain_library_cast(engine, player, card, face),
    )
}

/// Whether a permission of card types alone lets the player cast the top card
/// of their library.
fn plain_library_cast(
    engine: &super::MagicEngine,
    player: PlayerId,
    card: ObjectId,
    face: vizier_content_magic::FaceDefId,
) -> bool {
    super::library_top_permission::is_top(engine, player, card)
        && super::library_top_permission::type_permission_allows(engine, player, card, face)
}

/// The permissions that allow this cast, from the graveyard or from the top
/// of the library. A caller must first establish a legal announcement or
/// preview the exact face with its current variable choices. This is only an
/// additional zone permission, never an alternate cost or a timing exception.
fn every_grant(
    engine: &super::MagicEngine,
    player: PlayerId,
    card: ObjectId,
    face: vizier_content_magic::FaceDefId,
    announced: &crate::state::StackChoices,
) -> Grants {
    let mut grants = super::play_permission::cast_grants(engine, player, card, face, announced);
    grants
        .once
        .extend(permanent_grants(engine, player, card, face, announced));
    grants.once.sort_unstable();
    // Two permissions of one ability allow the same: either one serves, and
    // the other stays unused.
    let mut abilities = BTreeSet::new();
    grants.once.retain(|key| abilities.insert(key.ability));
    grants.termed.sort_unstable();
    grants
        .termed
        .retain(|termed| abilities.insert(termed.key.ability));
    grants
}

/// Whether a permission to cast permanent spells lets `player` cast this card.
pub(super) fn casts_as_a_permanent_spell(
    engine: &super::MagicEngine,
    player: PlayerId,
    card: ObjectId,
) -> bool {
    let announced = crate::state::StackChoices::default();
    super::play_permission::announced_face(engine, card, false)
        .is_some_and(|face| !permanent_grants(engine, player, card, face, &announced).is_empty())
}

/// The unused once-each-turn permanent spell permissions.
fn permanent_grants(
    engine: &super::MagicEngine,
    player: PlayerId,
    card: ObjectId,
    face: vizier_content_magic::FaceDefId,
    announced: &crate::state::StackChoices,
) -> Vec<GrantKey> {
    use crate::state::{ObjectRole, ZoneKind};
    let query = engine.rules_query();
    if engine.active_player() != Some(player)
        || !engine.object_in_player_region(card, ZoneKind::Graveyard, player)
    {
        return Vec::new();
    }
    let Some(value) = permanent_spell_value(&engine.pack, face, announced) else {
        return Vec::new();
    };
    let sources = super::payment_memo::permission_sources(
        engine,
        super::payment_memo::PermissionKind::GraveyardSpell,
        || {
            engine
                .static_ability_source_candidates(|ability| {
                    decode_grant(&engine.pack, ability.id).is_some()
                })
                .sources
        },
    );
    let mut grants = Vec::new();
    for &source in sources.iter() {
        if !query
            .object(source)
            .is_some_and(|row| matches!(row.role, ObjectRole::Permanent(_)))
        {
            continue;
        }
        let Ok(current) = engine.current_characteristics(source) else {
            continue;
        };
        if current.controller != Some(player) {
            continue;
        }
        for ability in &current.abilities {
            let Some((_, maximum_mana_value)) = decode_grant(&engine.pack, *ability) else {
                continue;
            };
            let key = GrantKey {
                source,
                ability: *ability,
                player,
            };
            if value <= i64::from(maximum_mana_value) && !spent(query, key) {
                grants.push(key);
            }
        }
    }
    grants
}

/// Whether the available source can open an ordinary graveyard announcement.
/// The exact announced face and paid mana value are checked again before commit.
/// Limited permissions of two abilities are chosen between as the cast is
/// announced.
pub(super) fn can_start(
    engine: &super::MagicEngine,
    player: PlayerId,
    card: ObjectId,
    back: bool,
    choices: &crate::state::StackChoices,
) -> bool {
    let no_permission = super::play_permission::no_graveyard_permission(engine, card);
    if no_permission && !crate::state::verifying_memos() {
        return false;
    }
    let allowed = engine.object_in_player_region(card, crate::state::ZoneKind::Graveyard, player)
        && super::play_permission::announced_face(engine, card, back).is_some_and(|face| {
            let grants = grants(engine, player, card, face, choices);
            grants.allows_one() && payable_with_added_costs(engine, face, &grants)
                || permission_choice_only(engine, player, card, face, choices)
        });
    if no_permission && crate::state::verifying_memos() {
        assert!(!allowed, "missed a graveyard spell permission");
    }
    allowed
}

/// Whether one payment can fill the spell's own costs beside the costs that
/// the permission adds.
fn payable_with_added_costs(
    engine: &super::MagicEngine,
    face: vizier_content_magic::FaceDefId,
    grants: &Grants,
) -> bool {
    let catalog = engine.pack.catalog();
    let Some(added) = grants
        .termed_only()
        .and_then(|termed| catalog.ability(termed.key.ability))
    else {
        return true;
    };
    let mut costs = added.additional_costs.clone();
    for ability in engine.pack.abilities_of_face(face) {
        if ability.kind == vizier_content_magic::AbilityKind::Spell {
            costs.extend_from_slice(&ability.additional_costs);
        }
    }
    costs.len() < 2 || vizier_content_magic::cost_list_payable(&costs)
}

/// The entry record of the termed permission that allowed this cast, once the
/// spell is on the stack.
pub(super) fn entry_for_staged_cast(
    query: super::query::RulesQuery<'_>,
    request: &crate::state::ZoneChangeRequest,
    batch: &crate::state::ZoneChangeBatch,
) -> Result<Option<crate::state::MagicEventKind>, super::EngineFault> {
    use crate::state::{ObjectReference, ObjectRole, ZoneDestination};
    let Some(grant) = request.graveyard_cast_grant else {
        return Ok(None);
    };
    let invalid = super::EngineFault::InvalidResolutionEffect;
    let ZoneDestination::Move { role, .. } = &request.destination else {
        return Err(invalid);
    };
    let ObjectRole::Spell(spell) = role.as_ref() else {
        return Err(invalid);
    };
    let arrived = batch
        .transitions
        .iter()
        .find(|transition| transition.old_object == request.object)
        .and_then(|transition| transition.successors.first())
        .ok_or(invalid)?
        .object
        .id;
    let mut source = ObjectReference::Live(grant.source);
    query
        .resume_information_reference(&mut source)
        .ok_or(invalid)?;
    let key = GrantKey {
        source: grant.source,
        ability: grant.ability,
        player: spell.controller,
    };
    super::play_permission::entry_record(query, key, source, arrived)
}

/// Attach only a uniquely determined grant to the paid zone move. An
/// unlimited permission and other cast methods keep their own provenance and
/// never consume a limited one.
pub(super) fn bind_paid_request(
    engine: &super::MagicEngine,
    request: &mut crate::state::ZoneChangeRequest,
) -> bool {
    use crate::state::{CastMethod, ObjectRole, ZoneDestination, ZoneKind};
    let query = engine.rules_query();
    let ZoneDestination::Move { role, face, .. } = &request.destination else {
        return false;
    };
    let ObjectRole::Spell(spell) = role.as_ref() else {
        return false;
    };
    // An offered cost that applies once each turn records its use on the
    // permanent that offers it.
    if let Some(ability) = spell.choices.offered
        && super::offered_cost::limited_program(query.pack, ability).is_some()
    {
        let source = super::offered_cost::source_of(engine, spell.controller, ability);
        request.graveyard_cast_grant =
            source.map(|source| crate::state::GraveyardCastGrant { source, ability });
        return true;
    }
    let library = spell.cast_from == query.location(ZoneKind::Library, Some(spell.controller));
    let exile = spell.cast_from == query.location(ZoneKind::Exile, None);
    // A mutate cost is paid under the permission that lets the card be cast.
    // So is an alternative cost of the card, unless the card's own blitz
    // allows the cast from the graveyard.
    let ordinary = matches!(
        spell.cast_via,
        CastMethod::Normal | CastMethod::Alternative(super::mutate::MUTATE_CAST)
    );
    let card_cost = super::cast_method::pays_a_card_cost(spell)
        && !super::blitz::graveyard_allowed(engine, request.object, spell.controller);
    if !(ordinary || card_cost)
        || !(library
            || exile
            || spell.cast_from == query.location(ZoneKind::Graveyard, Some(spell.controller)))
    {
        return true;
    }
    // In exile only a permission for an exile record records a use or states
    // terms.
    if exile && !super::play_permission::records(engine, spell.controller, request.object) {
        return true;
    }
    let Some(physical) = query
        .object(request.object)
        .and_then(|row| row.representation.card_like())
    else {
        return false;
    };
    let face = request
        .chosen_split_face
        .or(request.face)
        .or(*face)
        .unwrap_or(physical.face.face);
    // A cast that a rule made free is the use of that rule, also where
    // something else lets the player cast the card for its cost.
    if exile && !spell.choices.waiver_declined {
        use super::play_permission::timed::{FreeRule, free_rule};
        match free_rule(engine, spell.controller, request.object, face) {
            Some(FreeRule::Once(effect)) => {
                request.used_rule = Some(effect);
                return true;
            }
            Some(FreeRule::Lasting) => return true,
            Some(FreeRule::Stated(key)) => {
                request.graveyard_cast_grant = Some(crate::state::GraveyardCastGrant {
                    source: key.source,
                    ability: key.ability,
                });
                return true;
            }
            None => {}
        }
    }
    // A cast that something else allows takes nothing from a record.
    if exile
        && super::exile_play_permission::allows_unrecorded(
            engine,
            spell.controller,
            request.object,
            engine
                .card_definition(request.object)
                .and_then(|definition| engine.pack.cast_back_face(definition))
                == Some(face),
        )
    {
        return true;
    }
    // A permission to cast card types from the library has no use limit.
    if library
        // A named permission is not one of card types.
        && (spell.choices.offered.is_none()
            || super::offered_cost::cost_of(query.pack, &spell.choices).is_some())
        && super::library_top_permission::type_permission_allows(
            engine,
            spell.controller,
            request.object,
            face,
        )
    {
        return true;
    }
    // Aftermath is its own permission to cast this half from the graveyard,
    // and it records no use (rule 702.127a).
    if !library && !exile && super::aftermath::has(query.pack, face) {
        return true;
    }
    let found = grants(
        engine,
        spell.controller,
        request.object,
        face,
        &spell.choices,
    );
    if found.unlimited {
        return true;
    }
    if let Some(termed) = found.termed_only() {
        request.graveyard_cast_grant = Some(crate::state::GraveyardCastGrant {
            source: termed.key.source,
            ability: termed.key.ability,
        });
        // An instant or sorcery spell reads the cost that was paid from its
        // choices, so the exiling method can take the place of that cost. A
        // permanent spell needs both, which one method cannot hold.
        if termed.terms.graveyard == vizier_rules::SpellGraveyard::Exile
            && !ordinary
            && query.pack.is_permanent_face(face)
        {
            return false;
        }
        if termed.terms.graveyard == vizier_rules::SpellGraveyard::Exile
            && let ZoneDestination::Move { role, .. } = &mut request.destination
            && let ObjectRole::Spell(spell) = role.as_mut()
        {
            spell.cast_via = CastMethod::Alternative(super::cast_method::OFFER_EXILE_CAST);
        }
        return true;
    }
    if found.once.is_empty()
        && found.termed.is_empty()
        && let Some(effect) = super::play_permission::timed::used(&found.timed)
    {
        request.used_rule = Some(effect);
        return true;
    }
    if let [key] = found.once.as_slice()
        && found.termed.is_empty()
        && found.timed.is_empty()
    {
        request.graveyard_cast_grant = Some(crate::state::GraveyardCastGrant {
            source: key.source,
            ability: key.ability,
        });
        return true;
    }
    let mut zero = spell.choices.clone();
    zero.variables.clear();
    let potential = grants(engine, spell.controller, request.object, face, &zero);
    found.once.is_empty()
        && found.termed.is_empty()
        && found.timed.is_empty()
        && !potential.unlimited
        && potential.timed.is_empty()
        && potential.once.is_empty()
        && potential.termed.is_empty()
}

/// Recreate the receipt from the marked request and the already-staged move.
pub(super) fn use_for_staged_cast(
    query: super::query::RulesQuery<'_>,
    request: &crate::state::ZoneChangeRequest,
    batch: &crate::state::ZoneChangeBatch,
) -> Result<Option<crate::state::MagicEventKind>, super::EngineFault> {
    use crate::state::{ObjectReference, ObjectRole, ZoneDestination, ZoneKind};
    let Some(grant) = request.graveyard_cast_grant else {
        return Ok(None);
    };
    // A termed permission without a use limit records no use.
    if grant_program(query, grant.ability).is_none() {
        return Ok(None);
    }
    let invalid = super::EngineFault::InvalidResolutionEffect;
    let ZoneDestination::Move { role, .. } = &request.destination else {
        return Err(invalid);
    };
    let ObjectRole::Spell(spell) = role.as_ref() else {
        return Err(invalid);
    };
    let scope = UsageScope {
        game: query.address().game,
        flow: query.active_flow_id(),
    };
    if spell.cast_from != query.location(ZoneKind::Graveyard, Some(spell.controller))
        && spell.cast_from != query.location(ZoneKind::Library, Some(spell.controller))
        && spell.cast_from != query.location(ZoneKind::Exile, None)
        && spell.cast_from != query.location(ZoneKind::Hand, Some(spell.controller))
    {
        return Err(invalid);
    }
    let selected = SelectedUse(PreparedUse {
        scope,
        key: GrantKey {
            source: grant.source,
            ability: grant.ability,
            player: spell.controller,
        },
        turn: query.active_flow().turn.turn,
        card: request.object,
        origin: spell.cast_from,
    });
    let receipt = CompletedCastReceipt::from_request(
        selected,
        scope,
        query.location(ZoneKind::Stack, None),
        request,
    )
    .ok_or(invalid)?;
    let mut source = ObjectReference::Live(grant.source);
    query
        .resume_information_reference(&mut source)
        .ok_or(invalid)?;
    committed_usage_event(query, selected, receipt, source, batch)
}

/// The record of one use of a permission this turn.
fn usage_record(
    query: super::query::RulesQuery<'_>,
    id: crate::state::EffectId,
    key: GrantKey,
    source: crate::state::ObjectReference,
) -> Result<crate::state::EffectState, super::EngineFault> {
    use crate::state::{
        Duration, EffectKind, EffectState, RuleQueryEffect, RuleQueryKind, RulesSource, TurnIdRef,
        TypedValue,
    };
    let game = query.address().game;
    let flow = query.active_flow_id();
    Ok(EffectState {
        id,
        game,
        flow: Some(flow),
        source: RulesSource::Object(source),
        controller: Some(key.player),
        created_at: query.next_timestamp(),
        duration: Duration::UntilEndOfTurn(TurnIdRef {
            game,
            flow,
            turn: query.active_flow().turn.turn,
        }),
        program: grant_program(query, key.ability)
            .ok_or(super::EngineFault::InvalidResolutionEffect)?,
        kind: EffectKind::Query(RuleQueryEffect {
            kind: RuleQueryKind::Restriction,
            query: USED_GRAVEYARD_GRANT,
            predicate: None,
            priority: 0,
        }),
        captured: vec![TypedValue::AbilityDefinition(key.ability)],
    })
}

/// The record of a land play that used a permission with a use limit, and
/// none for a permission without one.
pub(super) fn land_usage_event(
    query: super::query::RulesQuery<'_>,
    id: crate::state::EffectId,
    key: GrantKey,
) -> Result<Option<crate::state::MagicEventKind>, super::EngineFault> {
    if super::play_permission::limited_program(query.pack, key.ability).is_none() {
        return Ok(None);
    }
    let source = crate::state::ObjectReference::Live(key.source);
    let record = usage_record(query, id, key, source)?;
    Ok(Some(crate::state::MagicEventKind::EffectCreated(Box::new(
        record,
    ))))
}

/// Form the duration-scoped marker immediately after the exact paid cast.
/// The caller supplies the retained reference to the selected source if it
/// left through the cast's payments. The marker and the cast commit together.
pub(super) fn committed_usage_event(
    query: super::query::RulesQuery<'_>,
    selected: SelectedUse,
    receipt: CompletedCastReceipt,
    source: crate::state::ObjectReference,
    batch: &crate::state::ZoneChangeBatch,
) -> Result<Option<crate::state::MagicEventKind>, super::EngineFault> {
    use crate::state::MagicEventKind;
    let prepared = selected.0;
    let turn = query.active_flow().turn.turn;
    let scope = UsageScope {
        game: query.address().game,
        flow: query.active_flow_id(),
    };
    let mut used = CommittedUses::new(scope, turn);
    if spent(query, prepared.key) || !used.record_committed(selected, receipt, turn, batch) {
        return Ok(None);
    }
    let id = query
        .next_effect_ids(1)?
        .pop()
        .ok_or(super::EngineFault::EffectIdentity)?;
    let record = usage_record(query, id, prepared.key, source)?;
    if spent_key(query, &record) != Some(prepared.key) {
        return Err(super::EngineFault::InvalidResolutionEffect);
    }
    Ok(Some(MagicEventKind::EffectCreated(Box::new(record))))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> (PermanentGraveyardGrant, CastObservation) {
        let player = PlayerId(1);
        (
            PermanentGraveyardGrant {
                key: GrantKey {
                    source: ObjectId::from_parts(1, 1),
                    ability: AbilityDefId::from_index(0),
                    player,
                },
                maximum_mana_value: 2,
            },
            CastObservation {
                scope: UsageScope {
                    game: vizier_engine::ids::GameInstanceId::from_index(0),
                    flow: vizier_engine::ids::FlowId::from_parts(0, 1),
                },
                player,
                active_player: player,
                turn: TurnId(1),
                card: ObjectId::from_parts(2, 1),
                graveyard_owner: player,
                origin: crate::state::ObjectLocation {
                    region: vizier_engine::ids::RegionId::from_index(1),
                    container: None,
                },
                grant_live_and_controlled: true,
                permanent_spell: true,
                spell_mana_value: 2,
                ordinary_cast_gate: true,
            },
        )
    }
    #[test]
    fn selected_use_commits_once_and_rejects_unrelated_or_stale_casts() {
        let (grant, obs) = fixture();
        let mut uses = CommittedUses::new(obs.scope, obs.turn);
        let candidate = uses.prepare(grant, obs).unwrap();
        assert!(
            candidate.select(None).is_none(),
            "an independent graveyard permission does not select this grant"
        );
        let other = GrantKey {
            source: ObjectId::from_parts(9, 1),
            ..grant.key
        };
        assert!(candidate.select(Some(other)).is_none());
        let pending = candidate.select(Some(grant.key)).unwrap().0;
        assert!(
            uses.prepare(grant, obs).is_some(),
            "preparing does not spend the grant"
        );
        assert!(!uses.record_matched(pending, PlayerId(2), obs.turn, obs.card));
        assert!(!uses.record_matched(pending, obs.player, obs.turn, ObjectId::from_parts(3, 1)));
        assert!(uses.record_matched(pending, obs.player, obs.turn, obs.card));
        assert!(!uses.record_matched(pending, obs.player, obs.turn, obs.card));
        assert!(uses.prepare(grant, obs).is_none());
        let new_source = PermanentGraveyardGrant {
            key: GrantKey {
                source: ObjectId::from_parts(1, 2),
                ..grant.key
            },
            ..grant
        };
        assert!(
            uses.prepare(new_source, obs).is_some(),
            "a new incarnation has its own ability"
        );
        let other_ability = PermanentGraveyardGrant {
            key: GrantKey {
                ability: AbilityDefId::from_index(1),
                ..grant.key
            },
            ..grant
        };
        assert!(uses.prepare(other_ability, obs).is_some());
        assert!(!uses.begin_turn(obs.turn));
        assert!(!uses.begin_turn(TurnId(0)));
        assert!(uses.begin_turn(TurnId(2)));
        assert!(!uses.record_matched(pending, obs.player, obs.turn, obs.card));
        assert!(
            uses.prepare(
                grant,
                CastObservation {
                    turn: TurnId(2),
                    ..obs
                }
            )
            .is_some()
        );
    }
    #[test]
    fn scope_and_normal_timing_fail_closed_including_announced_x() {
        let (grant, obs) = fixture();
        let uses = CommittedUses::new(obs.scope, obs.turn);
        assert!(uses.prepare(grant, obs).is_some());
        for bad in [
            CastObservation {
                scope: UsageScope {
                    game: obs.scope.game,
                    flow: vizier_engine::ids::FlowId::from_parts(1, 1),
                },
                ..obs
            },
            CastObservation {
                active_player: PlayerId(2),
                ..obs
            },
            CastObservation {
                graveyard_owner: PlayerId(2),
                ..obs
            },
            CastObservation {
                grant_live_and_controlled: false,
                ..obs
            },
            CastObservation {
                permanent_spell: false,
                ..obs
            },
            CastObservation {
                ordinary_cast_gate: false,
                ..obs
            },
            CastObservation {
                spell_mana_value: 3,
                ..obs
            },
            CastObservation {
                spell_mana_value: -1,
                ..obs
            },
        ] {
            assert!(uses.prepare(grant, bad).is_none(), "{bad:?}");
        }
        assert!(
            uses.prepare(
                grant,
                CastObservation {
                    spell_mana_value: 0,
                    ..obs
                }
            )
            .is_some()
        );
        assert!(
            uses.prepare(
                PermanentGraveyardGrant {
                    key: GrantKey {
                        player: PlayerId(2),
                        ..grant.key
                    },
                    ..grant
                },
                obs
            )
            .is_none()
        );
    }
    #[test]
    fn cast_receipt_requires_completed_announcement_and_the_selected_grant() {
        use crate::state::{
            CastMethod, LockedCost, MagicCost, ObjectLocation, ObjectRole, PaymentRecord,
            RegionPlacement, SpellState, StackChoices, ZoneChangeBatch, ZoneChangeRequest,
        };
        let (grant, observed) = fixture();
        let mut uses = CommittedUses::new(observed.scope, observed.turn);
        let selected = uses
            .prepare(grant, observed)
            .unwrap()
            .select(Some(grant.key))
            .unwrap();
        let stack = ObjectLocation {
            region: vizier_engine::ids::RegionId::from_index(2),
            container: None,
        };
        let spell = SpellState {
            controller: observed.player,
            cast_from: observed.origin,
            cast_via: CastMethod::Normal,
            program: vizier_content_magic::ProgramId::from_index(0),
            choices: StackChoices::default(),
            cost: LockedCost::mana(Vec::new()),
            payment: PaymentRecord {
                payments: Vec::new(),
            },
            cast_event: vizier_core::EventSeq(0),
        };
        let request = ZoneChangeRequest::move_to(
            observed.card,
            observed.scope.game,
            stack,
            RegionPlacement::Top,
            ObjectRole::Spell(vizier_core::Shared::new(spell)),
        );
        assert!(
            CompletedCastReceipt::from_request(selected, observed.scope, stack, &request).is_none()
        );
        let request = request.with_completed_cast();
        let receipt =
            CompletedCastReceipt::from_request(selected, observed.scope, stack, &request).unwrap();
        let wrong_flow = UsageScope {
            game: observed.scope.game,
            flow: vizier_engine::ids::FlowId::from_parts(1, 1),
        };
        assert!(
            CompletedCastReceipt::from_request(selected, wrong_flow, stack, &request).is_none()
        );
        let mut wrong = request.clone();
        wrong.object = ObjectId::from_parts(20, 1);
        assert!(
            CompletedCastReceipt::from_request(selected, observed.scope, stack, &wrong).is_none()
        );
        let mut wrong = request.clone();
        if let crate::state::ZoneDestination::Move { role, .. } = &mut wrong.destination {
            let ObjectRole::Spell(spell) = role.as_mut() else {
                unreachable!()
            };
            spell.cast_via = CastMethod::Copy;
        }
        assert!(
            CompletedCastReceipt::from_request(selected, observed.scope, stack, &wrong).is_none()
        );
        let other_grant = PermanentGraveyardGrant {
            key: GrantKey {
                source: ObjectId::from_parts(9, 1),
                ..grant.key
            },
            ..grant
        };
        let other = uses
            .prepare(other_grant, observed)
            .unwrap()
            .select(Some(other_grant.key))
            .unwrap();
        let empty = ZoneChangeBatch {
            game: observed.scope.game,
            simultaneous: false,
            transitions: Vec::new(),
            relations: Vec::new(),
            records: Vec::new(),
            entry_attachment: None,
        };
        assert!(!uses.record_committed(other, receipt, observed.turn, &empty));
        assert!(
            !uses.record_committed(selected, receipt, observed.turn, &empty),
            "completed request without committed arrival must not consume the grant"
        );
        assert!(uses.prepare(grant, observed).is_some());
    }
    #[test]
    fn selected_grant_is_the_only_one_consumed_by_an_exact_cast_batch() {
        use crate::state::{
            CastMethod, CharacteristicRules, LockedCost, MagicCost, ObjectRole, PaymentRecord,
            RegionPlacement, SpellState, StackChoices, ZoneChangeContext, ZoneChangeRequest,
            ZoneKind, propose_zone_changes,
        };
        let pack = crate::CardPack::from_artifact(include_bytes!(
            "../../../../fixtures/cardpacks/vertical-slice.vzc"
        ))
        .unwrap();
        let setup = crate::PuzzleSetup {
            life: [20, 20],
            cards: vec![crate::PuzzleCard {
                definition: pack
                    .id_for_oracle("14c8f55d-d177-4c25-a931-ebeb9e6062a0")
                    .unwrap(),
                owner: PlayerId(1),
                zone: ZoneKind::Graveyard,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            }],
        };
        let engine = crate::MagicEngine::new_puzzle(
            vizier_core::MatchId([88; 16]),
            [88; 32],
            pack.clone(),
            &setup,
        )
        .unwrap();
        let state = engine.state();
        let flow = state.active_flow_context().unwrap();
        let graveyard = flow
            .location(ZoneKind::Graveyard, Some(PlayerId(1)))
            .unwrap();
        let stack = flow.location(ZoneKind::Stack, None).unwrap();
        let card = flow.objects_in(graveyard).unwrap()[0];
        let (mut first, mut observed) = fixture();
        observed.scope = UsageScope {
            game: flow.address().game,
            flow: flow.address().flow,
        };
        observed.turn = flow.flow().turn.turn;
        observed.card = card;
        observed.origin = graveyard;
        first.key.source = ObjectId::from_parts(44, 1);
        let second = PermanentGraveyardGrant {
            key: GrantKey {
                source: ObjectId::from_parts(45, 1),
                ..first.key
            },
            ..first
        };
        let mut uses = CommittedUses::new(observed.scope, observed.turn);
        let prepared = uses.prepare(first, observed).unwrap();
        assert!(
            prepared.select(None).is_none(),
            "an alternate permission does not spend either grant"
        );
        let selected = prepared.select(Some(first.key)).unwrap();
        let spell = SpellState {
            controller: observed.player,
            cast_from: graveyard,
            cast_via: CastMethod::Normal,
            program: vizier_content_magic::ProgramId::from_index(0),
            choices: StackChoices::default(),
            cost: LockedCost::mana(Vec::new()),
            payment: PaymentRecord {
                payments: Vec::new(),
            },
            cast_event: vizier_core::EventSeq(0),
        };
        let mut request = ZoneChangeRequest::move_to(
            card,
            observed.scope.game,
            stack,
            RegionPlacement::Top,
            ObjectRole::Spell(vizier_core::Shared::new(spell)),
        );
        request.completed_cast = true;
        let receipt =
            CompletedCastReceipt::from_request(selected, observed.scope, stack, &request).unwrap();
        let rules = CharacteristicRules::default();
        let batch = propose_zone_changes(
            state,
            &ZoneChangeContext {
                catalog: pack.catalog(),
                characteristic_rules: &rules,
            },
            &[request],
        )
        .unwrap();
        let other = uses
            .prepare(second, observed)
            .unwrap()
            .select(Some(second.key))
            .unwrap();
        assert!(!uses.record_committed(other, receipt, observed.turn, &batch));
        assert!(uses.record_committed(selected, receipt, observed.turn, &batch));
        assert!(uses.prepare(first, observed).is_none());
        assert!(
            uses.prepare(second, observed).is_some(),
            "another source retains its independent use"
        );
        assert!(!uses.record_committed(selected, receipt, observed.turn, &batch));
    }
}
