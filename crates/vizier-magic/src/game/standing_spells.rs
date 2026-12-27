//! What a static rule of a permanent gives to the spells of a player (rules
//! 601.3b and 611.3): a permission to cast, an ability of the payment or a
//! quality of the spell on the stack. Each question reads the live static
//! rules once, and reads each face of one card once for each rule. A rule
//! about the first such spell of a turn also reads the facts of the turn once.

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{
    AbilityDefId, FaceDefId, GRANTED_SPELL_LINK_ROLE, ManaSymbol, StaticRestriction,
};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{
    CastOrigin, HistoryZone, ObjectPredicate, SpellAbility, SpellChange, SpellFrequency,
    StandingSpells,
};

use super::cost_spell_filter::AsCast;
use super::evaluator::PredicateInput;
use super::query::RulesQuery;
use super::turn::LiveStaticRestriction;
use super::{EngineFault, MagicEngine};
use crate::state::{ObjectReference, ObjectRole, ZoneKind};

/// The rules among `live` that make a wanted change to spells of `caster`.
pub(super) fn rules(
    query: RulesQuery<'_>,
    live: &[LiveStaticRestriction],
    caster: PlayerId,
    wanted: impl Fn(&SpellChange) -> bool,
) -> Vec<LiveStaticRestriction> {
    live.iter()
        .filter(|live| {
            standing(&live.restriction).is_some_and(|(rule, changes, _, _)| {
                changes.iter().any(&wanted)
                    && super::prohibition::binds(query, live, rule.players, caster)
            })
        })
        .cloned()
        .collect()
}

/// The rules that permit `caster` to cast as though a spell had flash. A rule
/// that cannot be read gives no permission.
fn flash_rules(engine: &MagicEngine, caster: PlayerId) -> Vec<LiveStaticRestriction> {
    let live = engine.live_static_restrictions().unwrap_or_default();
    if live.is_empty() {
        return Vec::new();
    }
    rules(engine.rules_query(), &live, caster, |change| {
        *change == SpellChange::AsThoughFlash
    })
}

type Standing<'a> = (
    StandingSpells,
    &'a [SpellChange],
    Option<&'a ObjectPredicate>,
    &'a [String],
);

fn standing(restriction: &StaticRestriction) -> Option<Standing<'_>> {
    let StaticRestriction::SpellRule {
        rule,
        changes,
        predicate,
        words,
    } = restriction
    else {
        return None;
    };
    Some((*rule, changes, predicate.as_ref(), words))
}

/// Whether the filter asks if the card is a commander (rule 903.3).
fn asks_commander(predicate: &ObjectPredicate) -> bool {
    matches!(
        predicate,
        ObjectPredicate::State(vizier_rules::ObjectStateFact::Commander)
    ) || predicate.children().iter().any(asks_commander)
}

/// Whether the rule describes the spell which `caster` casts. `object` is the
/// card or the spell; a permission that is asked about a face alone has none,
/// and no permission names a zone.
fn describes(
    query: RulesQuery<'_>,
    live: &LiveStaticRestriction,
    caster: PlayerId,
    object: Option<ObjectId>,
    spell: &AsCast<'_>,
    own: Option<ObjectId>,
) -> bool {
    let Some((rule, _, predicate, words)) = standing(&live.restriction) else {
        return false;
    };
    let known;
    let spell = match object.filter(|_| predicate.is_some_and(asks_commander)) {
        Some(card) => {
            known = spell.clone().of_card(query, card);
            &known
        }
        None => spell,
    };
    rule.origin
        .is_none_or(|origin| object.is_some_and(|object| cast_from(query, caster, object, origin)))
        && predicate.is_none_or(|predicate| {
            spell.satisfies_live(query, live, predicate, words) == Some(true)
        })
        && match rule.frequency {
            SpellFrequency::Every | SpellFrequency::EveryControlled => true,
            SpellFrequency::FirstEachTurn => {
                first_this_turn(query, live, caster, (predicate, rule.origin), words, own)
            }
        }
}

/// Whether `caster` casts `object` from this zone (rule 601.2a). A spell on
/// the stack keeps the zone that it left.
pub(super) fn cast_from(
    query: RulesQuery<'_>,
    caster: PlayerId,
    object: ObjectId,
    origin: CastOrigin,
) -> bool {
    let zone = match origin {
        CastOrigin::Hand => query.location(ZoneKind::Hand, Some(caster)),
        CastOrigin::Exile => query.location(ZoneKind::Exile, None),
        CastOrigin::Graveyard => query.location(ZoneKind::Graveyard, Some(caster)),
    };
    query.object(object).is_some_and(|value| {
        let from = if let ObjectRole::Spell(spell) = &value.role {
            spell.cast_from
        } else {
            value.location
        };
        from.region == zone.region
    })
}

/// Each wanted change that a rule among `live` makes to the spell `object`
/// which `caster` casts.
pub(super) fn changes_to(
    query: RulesQuery<'_>,
    live: &[LiveStaticRestriction],
    caster: PlayerId,
    object: ObjectId,
    spell: &AsCast<'_>,
    wanted: impl Fn(&SpellChange) -> bool,
) -> Vec<SpellChange> {
    live.iter()
        .filter(|live| describes(query, live, caster, Some(object), spell, Some(object)))
        .filter_map(|live| standing(&live.restriction))
        .flat_map(|(_, changes, _, _)| changes.iter())
        .filter(|change| wanted(change))
        .cloned()
        .collect()
}

/// Whether `caster` has cast no spell that the description accepts.
pub(super) fn first_this_turn(
    query: RulesQuery<'_>,
    live: &LiveStaticRestriction,
    caster: PlayerId,
    (predicate, origin): (Option<&ObjectPredicate>, Option<CastOrigin>),
    words: &[String],
    own: Option<ObjectId>,
) -> bool {
    // A record keeps the zone that a spell left and not the owner of a
    // graveyard, so only the shared exile zone is read.
    let from = match origin {
        None => None,
        Some(CastOrigin::Exile) => Some(HistoryZone::Exile),
        Some(CastOrigin::Hand | CastOrigin::Graveyard) => return false,
    };
    let source_object = ObjectReference::Live(live.source);
    let mut inputs = words
        .iter()
        .map(|word| PredicateInput::SubtypeName(word))
        .collect::<Vec<_>>();
    // A rule of a resolved effect reads nothing of its source.
    let substitutions = if live.fixed_player.is_some() {
        Vec::new()
    } else {
        let Ok(values) = query.current_characteristics_shared(live.source) else {
            return false;
        };
        inputs.push(PredicateInput::Object(&source_object));
        values.text_substitutions.clone()
    };
    super::filtered_history::cast_earlier(
        query,
        caster,
        predicate,
        &inputs,
        &substitutions,
        own,
        from,
    ) == Some(false)
}

/// Whether each cast of a spell with this change has the trigger. A
/// replicate or a casualty triggers only for the payments that its caster
/// elects, which `replicate_grant` offers, and a rebound triggers from
/// exile.
fn triggers_of_the_cast(change: &SpellChange) -> bool {
    change.grants_trigger()
        && *change != SpellChange::GrantAbility(SpellAbility::Replicate)
        && *change != SpellChange::GrantAbility(SpellAbility::Rebound)
        && !matches!(change, SpellChange::GrantAbility(SpellAbility::Casualty(_)))
}

/// The linked ability of the first static rule that gives the spells of
/// `caster` a rebound and describes `spell`. Without a spell, which has left
/// the stack, each such rule of the caster serves: more instances are
/// redundant (rule 702.88c). One pass over the permanents.
pub(super) fn rebound_rule(
    query: RulesQuery<'_>,
    caster: PlayerId,
    spell: Option<ObjectId>,
) -> Result<Option<AbilityDefId>, EngineFault> {
    if !query.pack.links_spell_triggers() {
        return Ok(None);
    }
    let granted = SpellChange::GrantAbility(SpellAbility::Rebound);
    let mut live = rules(
        query,
        &query.live_static_restrictions()?,
        caster,
        |change| *change == granted,
    );
    live.retain(|rule| rule.fixed_player.is_none());
    if let Some(object) = spell
        && !live.is_empty()
    {
        let characteristics = query
            .current_characteristics(object)
            .map_err(|_| EngineFault::Characteristics)?;
        let announced = super::cost_spell_filter::announced(
            query,
            object,
            None,
            &characteristics,
            &std::collections::BTreeMap::new(),
        )
        .ok_or(EngineFault::Characteristics)?;
        live.retain(|rule| describes(query, rule, caster, Some(object), &announced, Some(object)));
    }
    live.first()
        .map(|rule| linked_trigger(query, rule))
        .transpose()
}

/// The ability of the source which states the rule links the trigger.
pub(super) fn linked_trigger(
    query: RulesQuery<'_>,
    rule: &LiveStaticRestriction,
) -> Result<AbilityDefId, EngineFault> {
    let catalog = query.pack.catalog();
    let source = query
        .current_characteristics_shared(rule.source)
        .map_err(|_| EngineFault::Characteristics)?;
    source
        .abilities
        .iter()
        .filter_map(|ability| catalog.ability(*ability))
        .find(|ability| ability.programs.continuous.contains(&rule.program))
        .and_then(|ability| catalog.linked_ability_with_role(ability.id, GRANTED_SPELL_LINK_ROLE))
        .ok_or(EngineFault::AbilityDefinition)
}

/// The triggered abilities that the static rules give the spell `object` as
/// `caster` has cast it, one for each instance that a rule gives (rules
/// 702.40b and 702.85c). The history holds this cast already. One pass over
/// the permanents for the rules, and one pass over the facts of the turn for
/// each rule about the first spell.
pub(super) fn cast_triggers(
    query: RulesQuery<'_>,
    caster: PlayerId,
    object: ObjectId,
) -> Result<Vec<AbilityDefId>, EngineFault> {
    let mut live = rules(
        query,
        &query.live_static_restrictions()?,
        caster,
        triggers_of_the_cast,
    );
    // A rule of a resolved effect or of an emblem links no trigger.
    live.retain(|rule| rule.fixed_player.is_none());
    let mut granted = Vec::new();
    if live.is_empty() {
        return Ok(granted);
    }
    let characteristics = query
        .current_characteristics(object)
        .map_err(|_| EngineFault::Characteristics)?;
    let spell = super::cost_spell_filter::announced(
        query,
        object,
        None,
        &characteristics,
        &std::collections::BTreeMap::new(),
    )
    .ok_or(EngineFault::Characteristics)?;
    for rule in &live {
        if !describes(query, rule, caster, Some(object), &spell, Some(object)) {
            continue;
        }
        let linked = linked_trigger(query, rule)?;
        let instances = standing(&rule.restriction)
            .into_iter()
            .flat_map(|(_, changes, _, _)| changes)
            .filter(|change| triggers_of_the_cast(change));
        granted.extend(instances.map(|_| linked));
    }
    Ok(granted)
}

impl MagicEngine {
    /// Whether `caster` may cast this card as though it had flash. `chosen`
    /// is the face that the announcement names. Without one, a split card
    /// with no chosen half qualifies if one of its halves does.
    pub(in crate::game) fn flash_permitted(
        &self,
        caster: PlayerId,
        object: ObjectId,
        chosen: Option<FaceDefId>,
    ) -> bool {
        if super::rule_query_effect::cast_spells_as_flash(self, caster)
            || self.own_flash_permitted(caster, object, chosen)
            || self.granted_flash(object)
            || self
                .announced_faces(object, chosen)
                .into_iter()
                .any(|face| {
                    self.face_awaited(caster, object, face)
                        || super::play_permission::flashes(self, caster, object, face)
                })
        {
            return true;
        }
        let rules = flash_rules(self, caster);
        if rules.is_empty() {
            return false;
        }
        self.announced_faces(object, chosen)
            .into_iter()
            .any(|face| self.face_described(&rules, caster, face))
    }

    /// Whether the spell's own text lets `caster` cast it as though it had
    /// flash: one condition program of each such ability of the announced
    /// faces (rules 601.3b and 702.8a). The program reads public state and
    /// the caster.
    fn own_flash_permitted(
        &self,
        caster: PlayerId,
        object: ObjectId,
        chosen: Option<FaceDefId>,
    ) -> bool {
        self.announced_faces(object, chosen)
            .into_iter()
            .filter_map(|face| self.pack.catalog().face(face))
            .flat_map(|face| &face.abilities)
            .filter_map(|ability| self.pack.catalog().ability(*ability))
            .filter_map(|ability| self.pack.ability_flash_condition(ability))
            .any(|condition| {
                matches!(
                    super::condition_program::holds_for_player(
                        self.rules_query(),
                        condition,
                        caster,
                    ),
                    Ok(true)
                )
            })
    }

    /// Whether `caster` may cast a face-down spell as though it had flash
    /// (rule 708.4).
    pub(in crate::game) fn face_down_flash_permitted(
        &self,
        caster: PlayerId,
        object: ObjectId,
    ) -> bool {
        if super::rule_query_effect::cast_spells_as_flash(self, caster) {
            return true;
        }
        let rules = flash_rules(self, caster);
        let spell = AsCast::face_down(&self.pack).reading(&self.state);
        let query = self.rules_query();
        super::spell_change::awaited_flash(query, caster, object, &spell)
            || rules
                .iter()
                .any(|live| describes(query, live, caster, None, &spell, None))
    }

    /// Whether a static rule lets `caster` cast this face as though it had
    /// flash.
    pub(in crate::game) fn face_has_standing_flash(
        &self,
        caster: PlayerId,
        face: FaceDefId,
    ) -> bool {
        let rules = flash_rules(self, caster);
        !rules.is_empty() && self.face_described(&rules, caster, face)
    }

    pub(super) fn face_described(
        &self,
        rules: &[LiveStaticRestriction],
        caster: PlayerId,
        face_id: FaceDefId,
    ) -> bool {
        let query = self.rules_query();
        self.face_matches(face_id, |spell| {
            rules
                .iter()
                .any(|live| describes(query, live, caster, None, spell, None))
        })
    }

    /// Whether an effect that waits for the next spell lets `caster` cast
    /// this face as though it had flash.
    fn face_awaited(&self, caster: PlayerId, object: ObjectId, face_id: FaceDefId) -> bool {
        self.face_matches(face_id, |spell| {
            super::spell_change::awaited_flash(self.rules_query(), caster, object, spell)
        })
    }

    /// Whether the spell that this nonland face is cast as matches.
    fn face_matches(&self, face_id: FaceDefId, matches: impl Fn(&AsCast<'_>) -> bool) -> bool {
        let catalog = self.pack.catalog();
        if self.pack.is_land_face(face_id) {
            return false;
        }
        let Some(face) = catalog.face(face_id) else {
            return false;
        };
        let variable = catalog
            .cost(face.mana_cost)
            .is_none_or(|cost| cost.symbols.contains(&ManaSymbol::Variable));
        let mana_value = if variable {
            None
        } else {
            catalog.face_mana_value(face_id, 0)
        };
        AsCast::face(&self.pack, face_id, mana_value)
            .is_some_and(|spell| matches(&spell.reading(&self.state)))
    }

    /// The faces that the card can be cast with at this point of its
    /// announcement.
    pub(super) fn announced_faces(
        &self,
        object: ObjectId,
        chosen: Option<FaceDefId>,
    ) -> Vec<FaceDefId> {
        if let Some(face) =
            chosen.or_else(|| super::prepared::cast_face(self.rules_query(), object))
        {
            return vec![face];
        }
        let Some(definition) = self.card_definition(object) else {
            return Vec::new();
        };
        if self.chose_adventure_face(object) {
            return super::adventure_layout::spell_face(&self.pack, definition)
                .into_iter()
                .collect();
        }
        if let Some(halves) = self.pack.split_halves(definition) {
            return self
                .in_flight
                .as_ref()
                .filter(|pending| {
                    pending.subject == super::in_flight::InFlightSubject::Cast(object)
                })
                .and_then(|pending| pending.cast_face)
                .map_or_else(|| halves.to_vec(), |face| vec![face]);
        }
        self.pack
            .catalog()
            .card(definition)
            .map(|card| card.default_face)
            .into_iter()
            .collect()
    }
}
