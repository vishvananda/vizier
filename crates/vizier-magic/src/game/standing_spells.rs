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
    CastOrigin, ObjectPredicate, ProhibitedPlayers, SpellAbility, SpellChange, SpellFrequency,
    StandingSpan, StandingSpells,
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
        ..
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
pub(super) fn describes(
    query: RulesQuery<'_>,
    live: &LiveStaticRestriction,
    caster: PlayerId,
    object: Option<ObjectId>,
    spell: &AsCast<'_>,
    own: Option<ObjectId>,
    cast_event: bool,
) -> bool {
    let Some((rule, changes, predicate, words)) = standing(&live.restriction) else {
        return false;
    };
    let StaticRestriction::SpellRule { bound, .. } = &live.restriction else {
        return false;
    };
    if let Some(bound) = bound {
        // A counted grant is only meaningful for the committed cast, after
        // its payment and while the spell is on the stack.
        let Some(object) = object else { return false };
        let Some(predicate) = predicate else {
            return false;
        };
        if !cast_event
            || live.fixed_player.is_some()
            || rule.players != ProhibitedPlayers::Controller
            || rule.frequency != SpellFrequency::Every
            || rule.origin != Some(CastOrigin::Hand)
            || rule.span != StandingSpan::Static
            || !words.is_empty()
            || !matches!(bound, vizier_content_magic::RuleOperand::Counted { .. })
            || !vizier_content_magic::counted_cascade_predicate_is_supported(predicate, changes)
            || !query
                .object(object)
                .is_some_and(|state| matches!(state.role, ObjectRole::Spell(_)))
            || !super::prohibition::binds(query, live, rule.players, caster)
            || !cast_from(query, caster, object, CastOrigin::Hand)
        {
            return false;
        }
        let Some(number) = super::standing_bound::value(query, live, bound) else {
            return false;
        };
        return spell.satisfies_counted(query, live, predicate, number) == Some(true);
    }
    if let Some(ObjectPredicate::ManaSpentFrom {
        activation: false,
        source,
    }) = predicate
    {
        return cast_event
            && rule.frequency == SpellFrequency::FirstEachTurn
            && rule.origin.is_none()
            && **source == ObjectPredicate::Subtype(0)
            && words == ["Treasure"]
            && object.is_some_and(|spell| {
                super::filtered_history::first_treasure_cast(query, caster, spell)
            });
    }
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
    query.object(object).is_some_and(|value| {
        let from = if let ObjectRole::Spell(spell) = &value.role {
            spell.cast_from
        } else {
            value.location
        };
        match origin {
            CastOrigin::Hand => !super::cast_origin::outside_hand(query, caster, from),
            CastOrigin::OutsideHand => super::cast_origin::outside_hand(query, caster, from),
            CastOrigin::Exile => from.region == query.location(ZoneKind::Exile, None).region,
            CastOrigin::Graveyard => {
                from.region == query.location(ZoneKind::Graveyard, Some(caster)).region
            }
        }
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
        .filter(|live| {
            describes(
                query,
                live,
                caster,
                Some(object),
                spell,
                Some(object),
                false,
            )
        })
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
    if matches!(origin, Some(CastOrigin::Hand | CastOrigin::Graveyard)) {
        return false;
    }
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
        origin,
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
        live.retain(|rule| {
            describes(
                query,
                rule,
                caster,
                Some(object),
                &announced,
                Some(object),
                false,
            )
        });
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
    query
        .pack
        .catalog()
        .linked_ability_with_role(granting_ability(query, rule)?, GRANTED_SPELL_LINK_ROLE)
        .ok_or(EngineFault::AbilityDefinition)
}

/// Which ability of the live source supplies this rule.
pub(super) fn granting_ability(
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
        .map(|ability| ability.id)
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
        if !describes(
            query,
            rule,
            caster,
            Some(object),
            &spell,
            Some(object),
            true,
        ) {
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
                .any(|live| describes(query, live, caster, None, &spell, None, false))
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
                .any(|live| describes(query, live, caster, None, spell, None, false))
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

#[cfg(test)]
mod counted_tests {
    use crate::game::test_support::Driver;
    use crate::game::{MagicCommand, MagicEngine, ManaAbilityActivation, Target};
    use crate::state::ZoneKind;
    use crate::{PuzzleCard, PuzzleSetup};
    use vizier_core::{MatchId, ObjectId, PlayerId};

    const CARDS: &str = r#"{"oracle_id":"8dedb9a7-0afa-4dff-b124-2344c170f11a","name":"Abaddon the Despoiler","layout":"normal","mana_cost":"{2}{U}{B}{R}","type_line":"Legendary Creature — Astartes Warrior","oracle_text":"Trample\nMark of Chaos Ascendant — During your turn, spells you cast from your hand with mana value X or less have cascade, where X is the total amount of life your opponents have lost this turn.","keywords":["Mark of Chaos Ascendant","Trample"],"power":"5","toughness":"5"}
{"oracle_id":"00000000-0000-4000-8000-000000000ca2","name":"Metallic Sliver","layout":"normal","mana_cost":"{1}","type_line":"Artifact Creature — Sliver","oracle_text":"","power":"1","toughness":"1"}
{"oracle_id":"00000000-0000-4000-8000-000000000ca3","name":"Ornithopter","layout":"normal","mana_cost":"{0}","type_line":"Artifact Creature — Thopter","oracle_text":"Flying","keywords":["Flying"],"power":"0","toughness":"2"}
{"oracle_id":"00000000-0000-4000-8000-000000000cb0","name":"Sovereign's Bite","layout":"normal","mana_cost":"{1}{B}","type_line":"Sorcery","oracle_text":"Target opponent loses 3 life and you gain 3 life."}
{"oracle_id":"00000000-0000-4000-8000-000000000cb1","name":"Grizzly Bears","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2"}
{"oracle_id":"00000000-0000-4000-8000-000000000cb2","name":"Hill Giant","layout":"normal","mana_cost":"{3}{R}","type_line":"Creature — Giant","oracle_text":"","power":"3","toughness":"3"}
{"oracle_id":"00000000-0000-4000-8000-000000000cb6","name":"Yotian Soldier","layout":"normal","mana_cost":"{3}","type_line":"Artifact Creature — Soldier","oracle_text":"Vigilance","keywords":["Vigilance"],"power":"1","toughness":"4"}
{"oracle_id":"00000000-0000-4000-8000-000000000cb3","name":"Swamp","layout":"normal","type_line":"Basic Land — Swamp","oracle_text":"({T}: Add {B}.)"}
{"oracle_id":"00000000-0000-4000-8000-000000000cb4","name":"Forest","layout":"normal","type_line":"Basic Land — Forest","oracle_text":"({T}: Add {G}.)"}
{"oracle_id":"00000000-0000-4000-8000-000000000cb5","name":"Mountain","layout":"normal","type_line":"Basic Land — Mountain","oracle_text":"({T}: Add {R}.)"}
{"oracle_id":"00000000-0000-4000-8000-000000000ca4","name":"Wastes","layout":"normal","type_line":"Basic Land","oracle_text":"{T}: Add {C}."}"#;

    fn setup(subject: &str, source_controller: PlayerId) -> (MagicEngine, Driver) {
        let pack = crate::game::test_support::node_fixture_pack(CARDS);
        let player = PlayerId(1);
        let entries = [
            (
                "Abaddon the Despoiler",
                source_controller,
                ZoneKind::Battlefield,
            ),
            (subject, player, ZoneKind::Hand),
            ("Sovereign's Bite", player, ZoneKind::Hand),
            ("Swamp", player, ZoneKind::Battlefield),
            ("Forest", player, ZoneKind::Battlefield),
            ("Mountain", player, ZoneKind::Battlefield),
            ("Wastes", player, ZoneKind::Battlefield),
            ("Wastes", player, ZoneKind::Battlefield),
            ("Wastes", player, ZoneKind::Battlefield),
            ("Wastes", player, ZoneKind::Battlefield),
            ("Wastes", player, ZoneKind::Battlefield),
        ];
        let cards = entries
            .into_iter()
            .map(|(name, owner, zone)| PuzzleCard {
                definition: pack.id_for_name(name).unwrap(),
                owner,
                zone,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            })
            .collect();
        let engine = MagicEngine::new_puzzle(
            MatchId([86; 16]),
            [86; 32],
            pack,
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        (engine, Driver::new())
    }

    fn objects(engine: &MagicEngine, name: &str, zone: ZoneKind) -> Vec<ObjectId> {
        let owner = (zone == ZoneKind::Hand).then_some(PlayerId(1));
        let definition = engine.pack.id_for_name(name);
        engine
            .objects_in(engine.location(zone, owner))
            .iter()
            .copied()
            .filter(|object| engine.card_definition(*object) == definition)
            .collect()
    }

    fn mana(engine: &mut MagicEngine, driver: &mut Driver, object: ObjectId) {
        driver.commit(
            engine,
            PlayerId(1),
            MagicCommand::ActivateManaAbility {
                activation: ManaAbilityActivation {
                    source: object,
                    ability_ordinal: 0,
                    mana_kind: None,
                    sacrifice: None,
                    counters_removed: None,
                },
            },
        );
    }

    #[test]
    fn counted_grant_requires_controller_turn_and_zero_bound_matches_only_zero_value() {
        for (subject, controller, expected) in [
            ("Ornithopter", PlayerId(1), 2),
            ("Metallic Sliver", PlayerId(1), 1),
            ("Ornithopter", PlayerId(2), 1),
        ] {
            let (mut engine, mut driver) = setup(subject, controller);
            if subject == "Metallic Sliver" {
                let land = objects(&engine, "Wastes", ZoneKind::Battlefield)[0];
                mana(&mut engine, &mut driver, land);
            }
            let card = objects(&engine, subject, ZoneKind::Hand)[0];
            driver.commit(
                &mut engine,
                PlayerId(1),
                MagicCommand::CastSpell { object: card },
            );
            assert_eq!(
                engine.stack_objects().len(),
                expected,
                "{subject} {controller:?}"
            );
        }
    }

    #[test]
    fn counted_grant_reads_life_lost_before_cast_and_compares_stack_mana_value() {
        for (subject, expected) in [
            ("Grizzly Bears", 2),
            ("Yotian Soldier", 2),
            ("Hill Giant", 1),
        ] {
            let (mut engine, mut driver) = setup(subject, PlayerId(1));
            let wastes = objects(&engine, "Wastes", ZoneKind::Battlefield);
            let swamp = objects(&engine, "Swamp", ZoneKind::Battlefield)[0];
            mana(&mut engine, &mut driver, swamp);
            mana(&mut engine, &mut driver, wastes[0]);
            let bite = objects(&engine, "Sovereign's Bite", ZoneKind::Hand)[0];
            driver.cast_target(&mut engine, PlayerId(1), bite, Target::Player(PlayerId(2)));
            driver.resolve(&mut engine);
            assert_eq!(engine.player(PlayerId(2)).unwrap().life.get(), 17);
            if subject == "Grizzly Bears" {
                let forest = objects(&engine, "Forest", ZoneKind::Battlefield)[0];
                mana(&mut engine, &mut driver, forest);
                mana(&mut engine, &mut driver, wastes[1]);
            } else if subject == "Yotian Soldier" {
                for land in &wastes[1..4] {
                    mana(&mut engine, &mut driver, *land);
                }
            } else {
                let mountain = objects(&engine, "Mountain", ZoneKind::Battlefield)[0];
                mana(&mut engine, &mut driver, mountain);
                for land in &wastes[1..4] {
                    mana(&mut engine, &mut driver, *land);
                }
            }
            let card = objects(&engine, subject, ZoneKind::Hand)[0];
            driver.commit(
                &mut engine,
                PlayerId(1),
                MagicCommand::CastSpell { object: card },
            );
            assert_eq!(engine.stack_objects().len(), expected, "{subject}");
        }
    }
}
