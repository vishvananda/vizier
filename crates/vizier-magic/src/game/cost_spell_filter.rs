//! A spell cost adjustment whose filter is the shared object predicate
//! (rule 601.2f).
//!
//! The total cost is determined after the face and X are chosen (rules
//! 601.2b and 601.2f), while the card can still be in the zone it is cast
//! from. The predicate therefore reads the spell as it will be on the stack.
//! One evaluation visits each predicate atom once: at most
//! `MAXIMUM_PREDICATE_NODES` per candidate modifier.

#![forbid(clippy::wildcard_enum_match_arm)]

use std::borrow::Cow;
use std::collections::BTreeMap;

use vizier_content_magic::{
    BasicLandType, CardDefId, ColorSet, FaceDefId, KeywordAbilityId, NumberExpr, RegionCardType,
    SpellCostPayer, SpellFilterWords, SubtypeId, Supertype, TypeLine, TypeList,
};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{
    CardProperty, ObjectPredicate, ObjectStateFact, RegionKind, Register, ValueType,
};

use super::MagicEngine;
use super::evaluator::{
    CastOriginRead, ChosenQuality, EvaluationError, PredicateInput, QualityValue, RuntimeQueries,
    StackTargets, chosen_quality, predicate_holds,
};
use super::in_flight::InFlightSubject;
use super::query::RulesQuery;
use crate::state::{
    CopiableValues, CurrentCharacteristics, GameInt, MagicState, ObjectLocation, ObjectReference,
    ObjectRole, StackChoices, TargetRef, TextWordSubstitution, VariableId,
};

/// The operands of one modifier and the permanent it comes from.
pub(super) struct Filter<'a> {
    pub source: ObjectId,
    pub payer: SpellCostPayer,
    pub predicate: Option<&'a ObjectPredicate>,
    pub words: SpellFilterWords<'a>,
    /// The inputs after the words: the source and the controller of the rule.
    pub bound: &'a [Register],
    /// A number that the rule computes, the input after the words.
    pub number: Option<i64>,
}

pub(super) fn matches(
    engine: &MagicEngine,
    subject: InFlightSubject,
    characteristics: &CurrentCharacteristics,
    filter: &Filter<'_>,
    caster: Option<PlayerId>,
    choices: &StackChoices,
) -> bool {
    matches_face(
        engine,
        subject,
        (characteristics, None),
        filter,
        caster,
        choices,
    )
}

/// `matches` for the spell of `face`, before the caster has chosen it.
pub(super) fn matches_face(
    engine: &MagicEngine,
    subject: InFlightSubject,
    (characteristics, face): (&CurrentCharacteristics, Option<FaceDefId>),
    filter: &Filter<'_>,
    caster: Option<PlayerId>,
    choices: &StackChoices,
) -> bool {
    let (InFlightSubject::Cast(object) | InFlightSubject::CastBack(object)) = subject else {
        return false;
    };
    let caster = caster.or(characteristics.controller);
    if !payer_applies(engine, filter, caster) {
        return false;
    }
    if filter.predicate.is_none() {
        return true;
    }
    let Some(mut spell) = announced(
        engine.rules_query(),
        object,
        face.or_else(|| chosen_face(engine, subject, object)),
        characteristics,
        &choices.variables,
    ) else {
        return false;
    };
    spell.kicked = Some(choices.times_kicked > 0);
    spell.adventure = Some(has_adventure(&engine.pack, engine.card_definition(object)));
    // The targets are chosen before the total cost is determined (rules
    // 601.2c and 601.2f). The card is still in the zone that it is cast from.
    let query = engine.rules_query();
    let mut targets = super::cast_record::stack_targets(query, choices);
    super::cost_stack_sources::add_targeted_source(engine, filter.source, choices, &mut targets);
    spell.targets = Some(targets);
    spell.origin = caster
        .zip(query.object(object))
        .and_then(|(caster, state)| super::cast_record::origin_read(query, state.location, caster));
    spell.others = Some(query);
    describes_from(engine, &spell, object, filter)
}

/// Whether a face-down spell that `caster` casts satisfies the filter. It has
/// no characteristics of its card and no targets (rules 708.2a and 708.4).
pub(super) fn matches_face_down(
    engine: &MagicEngine,
    object: ObjectId,
    filter: &Filter<'_>,
    caster: PlayerId,
) -> bool {
    if !payer_applies(engine, filter, Some(caster)) {
        return false;
    }
    let query = engine.rules_query();
    let mut spell = face_down_spell(query);
    spell.kicked = Some(false);
    spell.object = Some(object);
    spell.owner = query.owner(object);
    spell.others = Some(query);
    spell.origin = query
        .object(object)
        .and_then(|state| super::cast_record::origin_read(query, state.location, caster));
    describes_from(engine, &spell, object, filter)
}

fn payer_applies(engine: &MagicEngine, filter: &Filter<'_>, caster: Option<PlayerId>) -> bool {
    match filter.payer {
        SpellCostPayer::Any => true,
        SpellCostPayer::SourceController => caster
            .is_some_and(|player| engine.cost_source_controller(filter.source) == Some(player)),
        SpellCostPayer::Opponent => caster
            .zip(engine.cost_source_controller(filter.source))
            .is_some_and(|(player, controller)| {
                engine
                    .rules_query()
                    .players_are_opponents(controller, player)
            }),
        SpellCostPayer::Nonactive => {
            caster.is_some_and(|player| engine.active_player() != Some(player))
        }
        SpellCostPayer::SourceAttachedPlayer => {
            caster.is_some() && engine.rules_query().attached_player(filter.source) == caster
        }
    }
}

/// Whether the announced spell satisfies the predicate of the filter.
fn describes_from(
    engine: &MagicEngine,
    spell: &AsCast<'_>,
    object: ObjectId,
    filter: &Filter<'_>,
) -> bool {
    let Some(predicate) = filter.predicate else {
        return true;
    };
    // Color words of a permanent source can be changed (rule 612.2).
    // An emblem has no card characteristics or word changes (rule 114.5).
    let source;
    let text_substitutions: &[crate::state::TextWordSubstitution] = if matches!(
        engine
            .state
            .objects()
            .get(filter.source)
            .map(|object| &object.role),
        Some(ObjectRole::Emblem { .. })
    ) {
        &[]
    } else {
        let Ok(derived) = engine.current_characteristics_shared(filter.source) else {
            return false;
        };
        source = derived;
        &source.text_substitutions
    };
    // The inputs after the words are the source, whose choice an atom reads,
    // and the controller, whom a test of the targets reads.
    let controller = engine.cost_source_controller(filter.source);
    let source_object = ObjectReference::Live(filter.source);
    let mut inputs = filter
        .words
        .iter()
        .map(PredicateInput::SubtypeName)
        .collect::<Vec<_>>();
    inputs.extend(filter.number.map(PredicateInput::Int));
    for bound in filter.bound {
        if bound.value_type == ValueType::Player {
            let Some(controller) = controller else {
                return false;
            };
            inputs.push(PredicateInput::Player(controller));
        } else {
            inputs.push(PredicateInput::Object(&source_object));
        }
    }
    predicate_holds(
        spell,
        &ObjectReference::Live(object),
        predicate,
        &inputs,
        text_substitutions,
    )
    .unwrap_or(false)
}

fn has_adventure(pack: &crate::CardPack, definition: Option<CardDefId>) -> bool {
    definition.is_some_and(|card| super::adventure_layout::shows_adventure(pack, card))
}

/// Whether an announced spell satisfies the predicate of an effect that has
/// no source object, with `words` for its subtype inputs.
pub(super) fn describes(
    spell: &AsCast<'_>,
    object: ObjectId,
    predicate: &ObjectPredicate,
    words: &[&str],
) -> bool {
    let inputs = words
        .iter()
        .map(|word| PredicateInput::SubtypeName(word))
        .collect::<Vec<_>>();
    predicate_holds(
        spell,
        &ObjectReference::Live(object),
        predicate,
        &inputs,
        &[],
    )
    .unwrap_or(false)
}

/// The face that the caster chose, when it is not the card's current one.
pub(super) fn chosen_face(
    engine: &MagicEngine,
    subject: InFlightSubject,
    object: ObjectId,
) -> Option<FaceDefId> {
    let definition = engine.card_definition(object)?;
    if matches!(subject, InFlightSubject::CastBack(_)) {
        return engine.pack.cast_back_face(definition);
    }
    if engine.chose_adventure_face(object) {
        return super::adventure_layout::spell_face(&engine.pack, definition);
    }
    engine
        .in_flight
        .as_ref()
        .filter(|action| action.subject == subject)
        .and_then(|action| action.cast_face)
}

/// The announced spell (rules 601.2a-b): its characteristics, the face that
/// its caster chose while the card does not show it yet, its chosen X and
/// whether it is face down. The cost of a spell and the effect that receives
/// the cast spell both read it (rules 601.2e and 601.2i).
pub(super) fn announced<'a>(
    query: RulesQuery<'a>,
    object: ObjectId,
    chosen_face: Option<FaceDefId>,
    characteristics: &'a CurrentCharacteristics,
    variables: &BTreeMap<VariableId, GameInt>,
) -> Option<AsCast<'a>> {
    let reference = ObjectReference::Live(object);
    if let Some(face_id) = chosen_face {
        let mana_value = query
            .pack
            .mana_value(face_id, variables)
            .map(crate::state::GameInt::get);
        return AsCast::face(query.pack, face_id, mana_value).map(|mut spell| {
            spell.object = Some(object);
            spell.owner = query.owner(object);
            spell.reading(query.magic_state())
        });
    }
    let state = query.object(object)?;
    let card = state.representation.card_like()?;
    // A card outside the stack has X equal to zero. Read the chosen X.
    let plain = matches!(state.role, ObjectRole::ZoneCard)
        && card.face.face_down.is_none()
        && card.copy.is_none()
        && card
            .card_definition()
            .and_then(|definition| query.pack.split_halves(definition))
            .is_none();
    let mana_value = if plain {
        query.pack.mana_value(card.face.face, variables)
    } else {
        query.object_reference_mana_value(&reference)
    };
    Some(AsCast {
        state: Some(query.magic_state()),
        pack: query.pack,
        power: characteristics.power.map(crate::state::GameInt::get),
        toughness: characteristics.toughness.map(crate::state::GameInt::get),
        mana_value: mana_value.map(crate::state::GameInt::get),
        name: card
            .face
            .face_down
            .is_none()
            .then_some(characteristics.name),
        colors: characteristics.colors,
        type_line: Cow::Borrowed(&characteristics.type_line),
        keywords: Cow::Borrowed(&characteristics.keywords),
        face_down: card.face.face_down.is_some(),
        kicked: None,
        adventure: card
            .copy
            .is_none()
            .then(|| has_adventure(query.pack, card.card_definition())),
        targets: None,
        origin: None,
        others: None,
        object: Some(object),
        owner: query.owner(object),
        variable_cost: Some(
            card.face.face_down.is_none() && query.pack.face_has_variable_mana_cost(card.face.face),
        ),
        commander: query
            .object(object)
            .map(|state| crate::state::commander::is_commander(query.magic_state(), state)),
    })
}

/// The mana value of the announced spell, including its selected face.
pub(super) fn announced_mana_value(
    engine: &MagicEngine,
    subject: InFlightSubject,
    choices: &crate::state::StackChoices,
) -> Option<GameInt> {
    let object = subject.object();
    let characteristics = engine.current_characteristics(object).ok()?;
    let face = chosen_face(engine, subject, object);
    let spell = announced(
        engine.rules_query(),
        object,
        face,
        &characteristics,
        &choices.variables,
    )?;
    spell.mana_value.map(GameInt::new)
}

/// A card that is announced face down.
pub(super) fn face_down_spell(query: RulesQuery<'_>) -> AsCast<'_> {
    AsCast::face_down(query.pack).reading(query.magic_state())
}

/// `face_matches` for a predicate whose words were read from registers.
pub(super) fn face_matches_words(
    pack: &crate::CardPack,
    card: Option<(RulesQuery<'_>, ObjectId)>,
    face_id: FaceDefId,
    predicate: &ObjectPredicate,
    words: &[String],
) -> bool {
    let mana_value = pack
        .mana_value(face_id, &std::collections::BTreeMap::new())
        .map(crate::state::GameInt::get);
    let inputs = words
        .iter()
        .map(|word| PredicateInput::SubtypeName(word))
        .collect::<Vec<_>>();
    face_of(pack, card, face_id, mana_value).is_some_and(|card| {
        predicate_holds(
            &card,
            &ObjectReference::Live(ObjectId::from_parts(0, 1)),
            predicate,
            &inputs,
            &[],
        )
        .unwrap_or(false)
    })
}

/// The face that `card` would be cast or played with. The face that a card
/// in a zone shows reads its current characteristics, which the effects on
/// the cards of that zone changed (rules 601.3e and 613.1). Another face, and
/// a reading without a card, reads its printed values.
fn face_of<'a>(
    pack: &'a crate::CardPack,
    card: Option<(RulesQuery<'_>, ObjectId)>,
    face_id: FaceDefId,
    mana_value: Option<i64>,
) -> Option<AsCast<'a>> {
    let mut face = AsCast::face(pack, face_id, mana_value)?;
    let Some((query, card)) = card else {
        return Some(face);
    };
    if shows(query, card, face_id) {
        face.read(&*query.current_characteristics_shared(card).ok()?);
    }
    Some(face)
}

/// Whether the card in its zone shows this face, so that its current
/// characteristics are those of the face.
pub(super) fn shows(query: RulesQuery<'_>, card: ObjectId, face_id: FaceDefId) -> bool {
    query.object(card).is_some_and(|row| {
        matches!(row.role, ObjectRole::ZoneCard)
            && row.representation.card_like().is_some_and(|card| {
                card.copy.is_none()
                    && card.face.face_down.is_none()
                    && card.face.face == face_id
                    && card
                        .card_definition()
                        .and_then(|definition| query.pack.split_halves(definition))
                        .is_none()
            })
    })
}

impl AsCast<'_> {
    /// The values that effects give the card in place of the printed ones.
    fn read(&mut self, current: &CurrentCharacteristics) {
        self.colors = current.colors;
        self.type_line = Cow::Owned(current.type_line.clone());
        self.keywords = Cow::Owned(current.keywords.to_vec());
        self.power = current.power.map(crate::state::GameInt::get);
        self.toughness = current.toughness.map(crate::state::GameInt::get);
    }
}

/// The operands of one static play permission, including the source's
/// public creature type choice when its predicate binds that input.
#[derive(Clone, Copy)]
pub(super) struct PermissionFilter<'a> {
    pub predicate: &'a ObjectPredicate,
    pub words: SpellFilterWords<'a>,
    pub substitutions: &'a [TextWordSubstitution],
    pub source: Option<PredicateInput<'a>>,
}

/// Whether the face that a player plays from a zone satisfies the predicate
/// of a permission (rule 601.3e).
pub(super) fn face_matches(
    pack: &crate::CardPack,
    card: Option<(RulesQuery<'_>, ObjectId)>,
    face_id: FaceDefId,
    variables: &std::collections::BTreeMap<crate::state::VariableId, crate::state::GameInt>,
    filter: PermissionFilter<'_>,
) -> bool {
    let mana_value = pack
        .mana_value(face_id, variables)
        .map(crate::state::GameInt::get);
    face_of(pack, card, face_id, mana_value).is_some_and(|card| face_holds(&card, filter))
}

/// `face_matches` for a face that shows the values in `current`, as a
/// recipient has them for a card outside the battlefield.
pub(super) fn shown_face_matches(
    pack: &crate::CardPack,
    face_id: FaceDefId,
    current: &CurrentCharacteristics,
    filter: PermissionFilter<'_>,
) -> bool {
    let mana_value = pack
        .mana_value(face_id, &BTreeMap::new())
        .map(crate::state::GameInt::get);
    AsCast::face(pack, face_id, mana_value).is_some_and(|mut card| {
        card.read(current);
        face_holds(&card, filter)
    })
}

fn face_holds(card: &AsCast<'_>, filter: PermissionFilter<'_>) -> bool {
    let inputs = filter
        .words
        .iter()
        .map(PredicateInput::SubtypeName)
        .chain(filter.source)
        .collect::<Vec<_>>();
    // The subject is the face. Its object identity is never queried.
    predicate_holds(
        card,
        &ObjectReference::Live(ObjectId::from_parts(0, 1)),
        filter.predicate,
        &inputs,
        filter.substitutions,
    )
    .unwrap_or(false)
}

/// Whether a spell of this face has one of these region card types.
pub(super) fn face_has_card_type(pack: &crate::CardPack, face_id: FaceDefId, types: u8) -> bool {
    offered_face_holds(pack, face_id, &ObjectPredicate::CardTypes(types), &[])
}

/// Whether the spell that this face would be satisfies a predicate of the
/// face alone.
pub(super) fn offered_face_holds(
    pack: &crate::CardPack,
    face_id: FaceDefId,
    predicate: &ObjectPredicate,
    inputs: &[PredicateInput<'_>],
) -> bool {
    AsCast::face(pack, face_id, None).is_some_and(|spell| {
        predicate_holds(
            &spell,
            &ObjectReference::Live(ObjectId::from_parts(0, 1)),
            predicate,
            inputs,
            &[],
        )
        .unwrap_or(false)
    })
}

/// The characteristics of the one spell being cast. Every other query is
/// unknown, so a predicate cannot read past the spell, except for the choice
/// that the source of a rule recorded.
#[derive(Clone)]
pub(super) struct AsCast<'a> {
    pack: &'a crate::CardPack,
    /// Where a recorded choice is read. A permission reads the face alone.
    state: Option<&'a MagicState>,
    /// The name of the spell; a face-down spell has none (rule 708.2a).
    name: Option<vizier_content_magic::CardNameId>,
    colors: ColorSet,
    type_line: Cow<'a, TypeLine>,
    keywords: Cow<'a, [KeywordAbilityId]>,
    mana_value: Option<i64>,
    power: Option<i64>,
    toughness: Option<i64>,
    face_down: bool,
    /// Whether the announced spell will be kicked, which its caster chooses
    /// before the total cost is determined (rules 601.2b and 601.2f). `None`
    /// is a reading without the announcement.
    kicked: Option<bool>,
    /// The facts of the announcement that the card does not show: whether it
    /// has an Adventure, its targets and where it is cast from. `None` is a
    /// fact that this reading does not have.
    adventure: Option<bool>,
    targets: Option<StackTargets>,
    origin: Option<CastOriginRead>,
    /// The queries of the objects that the spell targets.
    others: Option<RulesQuery<'a>>,
    /// The owner of a card that a recipient reads outside the battlefield.
    owner: Option<PlayerId>,
    /// The announced spell object itself, so a shared-quality test against
    /// another object delegates that other object's read to `others`.
    object: Option<ObjectId>,
    /// Whether the mana cost of the announced face contains {X} (rule
    /// 107.3). `None` is a reading that does not have the face.
    variable_cost: Option<bool>,
    /// Whether the card that is cast is a commander (rule 903.3). `None` is a
    /// reading without the card.
    commander: Option<bool>,
}

fn printed_number(value: Option<&NumberExpr>) -> Option<i64> {
    if let Some(NumberExpr::Constant(value)) = value {
        Some(*value)
    } else {
        None
    }
}

impl<'a> AsCast<'a> {
    /// A spell of this face, with `mana_value` for its chosen X.
    pub(super) fn face(
        pack: &'a crate::CardPack,
        face_id: FaceDefId,
        mana_value: Option<i64>,
    ) -> Option<Self> {
        let face = pack.catalog().face(face_id)?;
        let mut type_line = face.type_line.clone();
        vizier_content_magic::apply_changeling(pack.catalog(), &mut type_line, &face.keywords);
        vizier_content_magic::apply_defined_subtypes(
            pack.catalog(),
            &face.abilities,
            &mut type_line,
        );
        Some(Self {
            pack,
            state: None,
            name: Some(face.name),
            colors: face.colors,
            type_line: Cow::Owned(type_line),
            keywords: Cow::Borrowed(&face.keywords),
            mana_value,
            power: printed_number(face.power.as_ref()),
            toughness: printed_number(face.toughness.as_ref()),
            face_down: false,
            kicked: None,
            adventure: None,
            targets: None,
            origin: None,
            others: None,
            owner: None,
            object: None,
            variable_cost: Some(pack.face_has_variable_mana_cost(face_id)),
            commander: None,
        })
    }

    /// A card of `owner` outside the battlefield with these values.
    pub(super) fn card(
        pack: &'a crate::CardPack,
        current: &'a CurrentCharacteristics,
        mana_value: Option<i64>,
        owner: PlayerId,
        face: FaceDefId,
    ) -> Self {
        Self {
            pack,
            state: None,
            name: Some(current.name),
            colors: current.colors,
            type_line: Cow::Borrowed(&current.type_line),
            keywords: Cow::Borrowed(&current.keywords),
            mana_value,
            power: current.power.map(crate::state::GameInt::get),
            toughness: current.toughness.map(crate::state::GameInt::get),
            face_down: false,
            kicked: None,
            adventure: None,
            targets: None,
            origin: None,
            others: None,
            owner: Some(owner),
            object: None,
            // The characteristics state no mana cost; the face does.
            variable_cost: Some(pack.face_has_variable_mana_cost(face)),
            commander: None,
        }
    }

    /// A spell with these values, as a copy of a card is cast with them.
    pub(super) fn values(
        pack: &'a crate::CardPack,
        values: &'a CopiableValues,
        mana_value: Option<i64>,
    ) -> Self {
        Self {
            pack,
            state: None,
            name: Some(values.name),
            colors: values.colors,
            type_line: Cow::Borrowed(&values.type_line),
            keywords: Cow::Borrowed(&values.keywords),
            mana_value,
            power: values.power.map(crate::state::GameInt::get),
            toughness: values.toughness.map(crate::state::GameInt::get),
            face_down: false,
            kicked: None,
            adventure: None,
            targets: None,
            origin: None,
            others: None,
            owner: None,
            object: None,
            // A copy has the mana cost of its values (rule 707.2).
            variable_cost: Some(
                values
                    .mana_cost
                    .is_some_and(|cost| pack.cost_contains_x(cost)),
            ),
            commander: None,
        }
    }

    /// A face-down spell is a 2/2 colorless creature with no name, subtypes,
    /// abilities or mana cost (rule 708.2a).
    pub(super) fn face_down(pack: &'a crate::CardPack) -> Self {
        let creature = pack.catalog().registries.card_types.id_for("Creature");
        Self {
            pack,
            state: None,
            name: None,
            colors: ColorSet::default(),
            type_line: Cow::Owned(TypeLine {
                supertypes: TypeList::default(),
                card_types: creature.into_iter().collect(),
                subtypes: TypeList::default(),
            }),
            keywords: Cow::Borrowed(&[]),
            mana_value: Some(0),
            power: Some(2),
            toughness: Some(2),
            face_down: true,
            kicked: None,
            // A face-down spell has no Adventure (rule 708.2a).
            adventure: Some(false),
            targets: None,
            origin: None,
            others: None,
            owner: None,
            object: None,
            variable_cost: Some(false),
            commander: None,
        }
    }

    pub(super) fn type_line(&self) -> &TypeLine {
        &self.type_line
    }

    /// The same spell, knowing whether `card` is a commander.
    pub(super) fn of_card(mut self, query: RulesQuery<'_>, card: ObjectId) -> Self {
        self.commander = query
            .object(card)
            .map(|object| crate::state::commander::is_commander(query.magic_state(), object));
        self
    }

    /// The same spell, for a rule whose filter can read its source's choice.
    pub(super) fn reading(mut self, state: &'a MagicState) -> Self {
        self.state = Some(state);
        self
    }

    /// The same spell with the queries of the other objects, when the
    /// predicate compares it with them.
    fn with_sets<'b>(
        &'b self,
        query: RulesQuery<'b>,
        predicate: &ObjectPredicate,
    ) -> Cow<'b, AsCast<'b>> {
        let mut reads = false;
        predicate.visit(&mut |atom| {
            reads |= matches!(
                atom,
                ObjectPredicate::SharesWithExiled { .. }
                    | ObjectPredicate::SharesWithPresent { .. }
                    | ObjectPredicate::ExtremeAmongPresent { .. }
            );
        });
        if !reads {
            return Cow::Borrowed(self);
        }
        let mut spell = self.clone();
        spell.others = Some(query);
        Cow::Owned(spell)
    }

    /// `None` when the predicate reads a value that is not yet chosen.
    pub(super) fn satisfies(
        &self,
        query: RulesQuery<'_>,
        source: ObjectId,
        predicate: &ObjectPredicate,
        words: &[String],
    ) -> Option<bool> {
        // Color words of the source can be changed (rule 612.2).
        let source_values = query.current_characteristics_shared(source).ok()?;
        // The input after the words is the source, whose choice an atom reads.
        let source_object = ObjectReference::Live(source);
        let mut inputs = words
            .iter()
            .map(|word| PredicateInput::SubtypeName(word))
            .collect::<Vec<_>>();
        inputs.push(PredicateInput::Object(&source_object));
        predicate_holds(
            &*self.with_sets(query, predicate),
            &ObjectReference::Live(source),
            predicate,
            &inputs,
            &source_values.text_substitutions,
        )
        .ok()
    }

    /// Apply the admitted counted predicate to the announced stack spell.
    /// Its only input is the computed integer, not a subtype word or source.
    pub(super) fn satisfies_counted(
        &self,
        query: RulesQuery<'_>,
        live: &super::turn::LiveStaticRestriction,
        predicate: &ObjectPredicate,
        number: i64,
    ) -> Option<bool> {
        let source_values = query.current_characteristics_shared(live.source).ok()?;
        predicate_holds(
            &*self.with_sets(query, predicate),
            &ObjectReference::Live(live.source),
            predicate,
            &[PredicateInput::Int(number)],
            &source_values.text_substitutions,
        )
        .ok()
    }

    /// The same spell, with the zone of `card` as the zone that `caster`
    /// casts or plays it from (rule 601.2a).
    pub(super) fn cast_from(
        mut self,
        query: RulesQuery<'_>,
        card: Option<ObjectId>,
        caster: PlayerId,
    ) -> Self {
        self.origin = card
            .and_then(|card| query.object(card))
            .and_then(|state| super::cast_record::origin_read(query, state.location, caster));
        self
    }

    /// Whether a live rule describes the spell. A rule of a resolved effect
    /// reads nothing of its source, which may be gone (rule 611.2c).
    pub(super) fn satisfies_live(
        &self,
        query: RulesQuery<'_>,
        live: &super::turn::LiveStaticRestriction,
        predicate: &ObjectPredicate,
        words: &[String],
    ) -> Option<bool> {
        if live.fixed_player.is_none() {
            return self.satisfies(query, live.source, predicate, words);
        }
        let inputs = words
            .iter()
            .map(|word| PredicateInput::SubtypeName(word))
            .collect::<Vec<_>>();
        predicate_holds(
            self,
            &ObjectReference::Live(live.source),
            predicate,
            &inputs,
            &[],
        )
        .ok()
    }
}
impl AsCast<'_> {
    /// The values of the spell itself (rules 105.2, 201.2a and 205).
    fn shared_values_as_cast(&self, quality: vizier_rules::SharedQuality) -> Vec<QualityValue> {
        use vizier_rules::{ObjectQuality, SharedQuality};
        let card_types = |mask: u8| {
            let admitted = RegionCardType::ALL
                .into_iter()
                .filter(|kind| mask & kind.runtime_bit() != 0)
                .filter_map(|kind| self.pack.region_card_type_id(kind))
                .collect::<Vec<_>>();
            self.type_line
                .card_types
                .iter()
                .filter(|kind| admitted.contains(kind))
                .map(|kind| QualityValue::CardType(*kind))
                .collect()
        };
        match quality {
            SharedQuality::Of(ObjectQuality::Name) => {
                self.name.map(QualityValue::Name).into_iter().collect()
            }
            SharedQuality::Of(ObjectQuality::CardType) => self
                .type_line
                .card_types
                .iter()
                .map(|kind| QualityValue::CardType(*kind))
                .collect(),
            SharedQuality::Of(ObjectQuality::CreatureType) => self
                .pack
                .creature_types
                .iter()
                .filter(|kind| self.type_line.subtypes.contains(kind))
                .map(|kind| QualityValue::CreatureType(*kind))
                .collect(),
            SharedQuality::Of(ObjectQuality::ColorSet) => {
                vec![QualityValue::ColorSet(self.colors.bits())]
            }
            SharedQuality::Of(ObjectQuality::CardTypeSet) => {
                QualityValue::card_type_set(&self.type_line.card_types)
                    .into_iter()
                    .collect()
            }
            SharedQuality::Of(ObjectQuality::Color) => [1, 2, 4, 8, 16]
                .into_iter()
                .filter(|bit| self.colors.bits() & bit != 0)
                .map(QualityValue::Color)
                .collect(),
            // A spell has no counters.
            SharedQuality::Of(ObjectQuality::CounterKind) => Vec::new(),
            SharedQuality::CardTypeAmong(mask) => card_types(mask),
        }
    }
}

impl RuntimeQueries for AsCast<'_> {
    fn object_has_card_property(
        &self,
        _: &ObjectReference,
        property: CardProperty,
    ) -> Option<bool> {
        if property == CardProperty::ManaCostContainsX {
            self.variable_cost
        } else {
            None
        }
    }

    fn object_has_any_region_card_type(
        &self,
        _: &ObjectReference,
        types: &[RegionCardType],
    ) -> Option<bool> {
        Some(
            types
                .iter()
                .filter_map(|kind| self.pack.region_card_type_id(*kind))
                .any(|kind| self.type_line.card_types.contains(&kind)),
        )
    }
    fn object_shared_values(
        &self,
        object: &ObjectReference,
        quality: vizier_rules::SharedQuality,
    ) -> Option<Vec<QualityValue>> {
        if let Some(self_object) = self.object
            && *object != ObjectReference::Live(self_object)
        {
            return self.others.as_ref()?.object_shared_values(object, quality);
        }
        Some(self.shared_values_as_cast(quality))
    }
    fn players_are_opponents(&self, left: PlayerId, right: PlayerId) -> Option<bool> {
        self.others
            .as_ref()
            .map(|others| others.players_are_opponents(left, right))
    }
    fn cards_exiled_with(&self, source: &ObjectReference) -> Option<Vec<ObjectReference>> {
        RuntimeQueries::cards_exiled_with(self.others.as_ref()?, source)
    }
    fn exiled_shared_values(
        &self,
        quality: vizier_rules::SharedQuality,
        source: &ObjectReference,
    ) -> Option<Vec<QualityValue>> {
        RuntimeQueries::exiled_shared_values(self.others.as_ref()?, quality, source)
    }
    fn object_has_supertype(&self, _: &ObjectReference, supertype: Supertype) -> Option<bool> {
        let id = self
            .pack
            .catalog()
            .registries
            .supertypes
            .id_for(supertype.oracle_name());
        Some(id.is_some_and(|id| self.type_line.supertypes.contains(&id)))
    }
    fn object_has_any_colors(&self, _: &ObjectReference, colors: ColorSet) -> Option<bool> {
        let current = self.colors;
        Some(if colors.bits() == 0 {
            current.bits() == 0
        } else {
            current.bits() & colors.bits() != 0
        })
    }
    fn object_has_keyword(
        &self,
        _: &ObjectReference,
        keyword: vizier_content_magic::GrantedKeyword,
    ) -> Option<bool> {
        let id = self
            .pack
            .catalog()
            .registries
            .keywords
            .id_for(keyword.oracle_name());
        Some(id.is_some_and(|id| self.keywords.contains(&id)))
    }
    fn resolve_card_name(
        &self,
        hash: vizier_core::Hash256,
    ) -> Option<vizier_content_magic::CardNameId> {
        vizier_content_magic::card_name_by_semantic_hash(self.pack.catalog(), hash)
            .map(|(name, _)| name)
    }
    fn object_has_card_name(
        &self,
        _: &ObjectReference,
        name: vizier_content_magic::CardNameId,
    ) -> Option<bool> {
        Some(self.name == Some(name))
    }
    fn chosen_quality(
        &self,
        source: &ObjectReference,
        kind: vizier_rules::EntryValueKind,
    ) -> Result<Option<ChosenQuality>, EvaluationError> {
        let (ObjectReference::Live(source), Some(state)) = (source, self.state) else {
            return Err(EvaluationError::MissingPredicateQuery);
        };
        Ok(state
            .objects()
            .get(*source)
            .and_then(|source| chosen_quality(state, self.pack, source, kind)))
    }
    fn object_has_state(&self, _: &ObjectReference, fact: ObjectStateFact) -> Option<bool> {
        if fact == ObjectStateFact::HasAdventure {
            return self.adventure;
        }
        if fact == ObjectStateFact::Kicked {
            return self.kicked;
        }
        if fact == ObjectStateFact::PowerBelowToughness {
            return Some(
                self.power
                    .zip(self.toughness)
                    .is_some_and(|(power, toughness)| power < toughness),
            );
        }
        if fact == ObjectStateFact::PowerEqualsToughness {
            return Some(
                self.power
                    .zip(self.toughness)
                    .is_some_and(|(power, toughness)| power == toughness),
            );
        }
        if fact == ObjectStateFact::Commander {
            return self.commander;
        }
        (fact == ObjectStateFact::FaceDown).then_some(self.face_down)
    }
    fn object_stack_targets(&self, _: &ObjectReference) -> Option<StackTargets> {
        self.targets.clone()
    }
    fn object_cast_origin(&self, _: &ObjectReference) -> Option<Option<CastOriginRead>> {
        self.origin.map(Some)
    }
    fn related_queries(&self) -> Option<&dyn RuntimeQueries> {
        self.others
            .as_ref()
            .map(|query| query as &dyn RuntimeQueries)
    }
    fn object_has_subtype_id(&self, _: &ObjectReference, subtype: SubtypeId) -> Option<bool> {
        Some(self.type_line.subtypes.contains(&subtype))
    }
    fn object_has_subtype(&self, object: &ObjectReference, subtype: &str) -> Option<bool> {
        self.pack
            .catalog()
            .registries
            .subtypes
            .id_for(subtype)
            .map_or(Some(false), |id| self.object_has_subtype_id(object, id))
    }
    fn object_mana_value(&self, _: &ObjectReference) -> Option<i64> {
        self.mana_value
    }
    fn object_power(&self, _: &ObjectReference) -> Option<i64> {
        self.power
    }
    fn object_toughness(&self, _: &ObjectReference) -> Option<i64> {
        self.toughness
    }
    // A spell that is being cast has its printed numbers (rule 208.4b).
    fn object_base_power_toughness(&self, _: &ObjectReference) -> Option<(i64, i64)> {
        self.power.zip(self.toughness)
    }
    fn region(&self, _: RegionKind, _: Option<PlayerId>) -> Option<ObjectLocation> {
        None
    }
    fn target_is_legal(&self, _: u32, _: &TargetRef) -> bool {
        false
    }
    fn object_controller(&self, _: &ObjectReference) -> Option<PlayerId> {
        None
    }
    fn object_owner(&self, _: &ObjectReference) -> Option<PlayerId> {
        self.owner
    }
    fn target_owner(&self, _: &TargetRef) -> Option<PlayerId> {
        None
    }
    fn players_of_the_game(&self) -> Option<Vec<PlayerId>> {
        None
    }
    fn players_in_turn_order(&self) -> Vec<PlayerId> {
        Vec::new()
    }
    fn object_chosen_basic_land_type(&self, _: &ObjectReference) -> Option<i64> {
        None
    }
    fn object_characteristic_count(&self, _: &ObjectReference, _: i64) -> Option<i64> {
        None
    }
    fn player_life_total(&self, _: PlayerId) -> Option<i64> {
        None
    }
    fn controlled_basic_land_count(&self, _: PlayerId, _: BasicLandType) -> Option<i64> {
        None
    }
    fn player_damage_this_turn(&self, _: PlayerId) -> Option<i64> {
        None
    }
    fn object_counter_count(&self, _: &TargetRef, _: i64) -> Option<i64> {
        None
    }
    fn creatures_died_this_turn(&self) -> Option<i64> {
        None
    }
    fn target_controller(&self, _: &TargetRef) -> Option<PlayerId> {
        None
    }
    fn target_power(&self, _: &TargetRef) -> Option<i64> {
        None
    }
}
