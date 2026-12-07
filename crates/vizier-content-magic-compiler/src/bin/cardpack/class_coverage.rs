//! Template shape discovery from compiled definitions, not Oracle text.
//! This report is not foundation execution or publication evidence.

use super::{OsString, ToolError, path_argument, read_source, require_end};
use serde::Serialize;
use vizier_content_magic_compiler::{
    AbilityDefinition, CardDefId, CardSource, CardTypeId, CatalogRulesTextPolicy,
    DefinitionCatalog, FaceDefinition, Layout, ManaKind, ManaSymbol, NumberExpr,
    OracleGrammarCompiler, ReminderPolicy, RulesTextRenderer, SpellDraw, compile_catalog,
    decode_activated_pump, decode_activated_regenerate, decode_activated_tap_mana,
    decode_activated_tap_mana_any_color, decode_activated_tap_mana_choice,
    decode_activated_tap_mana_damage, decode_activated_tap_target, decode_attacks_each_combat,
    decode_attacks_self_pump, decode_block_only_flying, decode_bushido, decode_cant_be_blocked,
    decode_cant_block, decode_cycling, decode_dies_draw, decode_enters_draw, decode_enters_explore,
    decode_enters_gain_life, decode_enters_pump_target, decode_enters_scry, decode_enters_tapped,
    decode_equip_pump, decode_morph, decode_rampage_keyword, decode_source_entry_damage,
    decode_spell_damage_any_target, decode_spell_draw, decode_spell_pump_controlled,
    decode_spell_pump_target, decode_spell_pump_trample, default_ruleset, mana_symbol_text,
};

#[path = "class_coverage_entry_damage.rs"]
mod entry_damage;
use entry_damage::EntersDamageShape;

/// The typed parameters of the activated-pump shape, as the generator's text
/// pattern binds them: cost symbols in source spelling, the signed change and
/// whether the ability may be activated only once each turn.
#[derive(Debug, PartialEq, Eq, Serialize)]
struct ActivatedPumpShape {
    cost: Vec<String>,
    power: i64,
    toughness: i64,
    once_each_turn: bool,
}

/// The typed parameters of the activated-regenerate shape.
#[derive(Debug, PartialEq, Eq, Serialize)]
struct ActivatedRegenerateShape {
    cost: Vec<String>,
    once_each_turn: bool,
}

/// The typed parameters of the tap-target shape.
#[derive(Debug, PartialEq, Eq, Serialize)]
struct ActivatedTapTargetShape {
    cost: Vec<String>,
    taps_source: bool,
    once_each_turn: bool,
}

/// The typed parameters of the tap-mana shape: the one symbol the tap adds.
#[derive(Debug, PartialEq, Eq, Serialize)]
struct ActivatedTapManaShape {
    adds: Vec<String>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct ActivatedTapManaAnyColorShape {}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct ActivatedTapManaDamageShape {
    choices: Vec<String>,
    amount: i64,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct ActivatedTapManaChoiceShape {
    choices: Vec<String>,
}

/// The typed parameters of the target-pump spell shape.
#[derive(Debug, PartialEq, Eq, Serialize)]
struct SpellPumpTargetShape {
    power: i64,
    toughness: i64,
}

/// The typed parameters of the any-target damage spell shape.
#[derive(Debug, PartialEq, Eq, Serialize)]
struct SpellDamageAnyTargetShape {
    amount: i64,
}

/// The enters-tapped shape has no parameters; its presence is the report.
#[derive(Debug, PartialEq, Eq, Serialize)]
struct EntersTappedShape {}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct AttacksEachCombatShape {}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct CantBeBlockedShape {}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct CantBlockShape {}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct BlockOnlyFlyingShape {}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct EntersGainLifeShape {
    amount: i64,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct EntersDrawShape {
    count: i64,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct EntersExploreShape {}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct EntersScryShape {
    amount: i64,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct DiesDrawShape {
    count: u32,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct EntersPumpTargetShape {
    power: i64,
    toughness: i64,
}

/// The typed parameters of the plain-bonus Equipment shape, as the generator's
/// text pattern binds them: the Equip cost symbols in source spelling and the
/// bonus the equipped creature gets.
#[derive(Debug, PartialEq, Eq, Serialize)]
struct EquipPumpShape {
    cost: Vec<String>,
    power: i64,
    toughness: i64,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct CyclingShape {
    cost: Vec<String>,
}

/// The parameters of one decoded unit, serialized as the generator's
/// `compiled()` record for its shape.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(untagged)]
enum UnitParameters {
    Bushido(EntersGainLifeShape),
    Cycling(CyclingShape),
    Morph(CyclingShape),
    ActivatedPump(ActivatedPumpShape),
    ActivatedRegenerate(ActivatedRegenerateShape),
    ActivatedTapTarget(ActivatedTapTargetShape),
    ActivatedTapMana(ActivatedTapManaShape),
    ActivatedTapManaAnyColor(ActivatedTapManaAnyColorShape),
    ActivatedTapManaChoice(ActivatedTapManaChoiceShape),
    ActivatedTapManaDamage(ActivatedTapManaDamageShape),
    SpellPumpControlled(SpellPumpTargetShape),
    SpellPumpTarget(SpellPumpTargetShape),
    SpellPumpTrample(SpellPumpTargetShape),
    SpellDamageAnyTarget(SpellDamageAnyTargetShape),
    SpellDraw(SpellDraw),
    EntersTapped(EntersTappedShape),
    AttacksEachCombat(AttacksEachCombatShape),
    CantBeBlocked(CantBeBlockedShape),
    CantBlock(CantBlockShape),
    BlockOnlyFlying(BlockOnlyFlyingShape),
    EntersGainLife(EntersGainLifeShape),
    LandEntersGainLife(EntersGainLifeShape),
    EntersDraw(EntersDrawShape),
    EntersExplore(EntersExploreShape),
    EntersScry(EntersScryShape),
    DiesDraw(DiesDrawShape),
    EntersPumpTarget(EntersPumpTargetShape),
    AttacksSelfPump(EntersPumpTargetShape),
    EntersDamage(EntersDamageShape),
    EquipPump(EquipPumpShape),
}

impl UnitParameters {
    /// The generator's shape name (`card_class_shapes`) for these parameters.
    fn shape(&self) -> &'static str {
        match self {
            Self::Bushido(_) => "bushido",
            Self::Cycling(_) => "cycling",
            Self::Morph(_) => "morph",
            Self::ActivatedPump(_) => "activated-pump",
            Self::ActivatedRegenerate(_) => "activated-regenerate",
            Self::ActivatedTapTarget(_) => "activated-tap-target",
            Self::ActivatedTapMana(_) => "activated-tap-mana",
            Self::ActivatedTapManaAnyColor(_) => "activated-tap-mana-any-color",
            Self::ActivatedTapManaChoice(_) => "activated-tap-mana-choice",
            Self::ActivatedTapManaDamage(_) => "activated-tap-mana-damage",
            Self::SpellPumpControlled(_) => "spell-pump-controlled",
            Self::SpellPumpTarget(_) => "spell-pump-target",
            Self::SpellPumpTrample(_) => "spell-pump-trample",
            Self::SpellDamageAnyTarget(_) => "spell-damage-any-target",
            Self::SpellDraw(draw) => match (draw.power, draw.damage) {
                (Some(_), None) => "spell-pump-draw",
                (None, Some(_)) => "spell-damage-draw",
                (None, None) => "draw-a-card",
                (Some(_), Some(_)) => unreachable!("one primary effect"),
            },
            Self::EntersTapped(_) => "land-enters-tapped",
            Self::AttacksEachCombat(_) => "attacks-each-combat",
            Self::CantBeBlocked(_) => "cant-be-blocked",
            Self::CantBlock(_) => "cant-block",
            Self::BlockOnlyFlying(_) => "this-creature-can-block-only-creatures-with-4bec72",
            Self::EntersGainLife(_) => "enters-gain-life",
            Self::LandEntersGainLife(_) => "land-enters-gain-life",
            Self::EntersDraw(_) => "enters-draw",
            Self::EntersExplore(_) => "enters-explore",
            Self::EntersScry(_) => "when-this-creature-enters-scry-n",
            Self::DiesDraw(_) => "dies-draw",
            Self::EntersPumpTarget(_) => "enters-pump-target",
            Self::AttacksSelfPump(_) => "attacks-self-pump",
            Self::EntersDamage(_) => "enters-damage",
            Self::EquipPump(_) => "equip-pump",
        }
    }
}

/// One printed ability that decodes into a class unit: its one-based display
/// ordinal on the face (the case language's `ability printed N`, which counts
/// a keyword paragraph), its shape and its parameters.
#[derive(Debug, PartialEq, Eq, Serialize)]
struct PrintedUnit {
    index: u32,
    shape: &'static str,
    parameters: UnitParameters,
}

/// One card's compiled class shape: its printed keywords, supertype, constant
/// stats (a creature's; `None` on a land or a spell), a Rampage amount, and
/// every other printed ability as a decoded unit in face order.
#[derive(Debug, PartialEq, Eq, Serialize)]
struct CardShape {
    keywords: Vec<String>,
    legendary: bool,
    power: Option<i64>,
    toughness: Option<i64>,
    rampage_amount: Option<i64>,
    abilities: Vec<PrintedUnit>,
}

#[derive(Serialize)]
struct CardCoverage {
    oracle_id: String,
    shape: Option<CardShape>,
    render_complete: bool,
    reason: Option<String>,
}

#[derive(Serialize)]
struct Report {
    schema: u32,
    cards: Vec<CardCoverage>,
}

pub(super) fn command(arguments: &mut impl Iterator<Item = OsString>) -> Result<(), ToolError> {
    let path = path_argument(arguments.next())?;
    require_end(arguments)?;
    let source = read_source(&path)?;
    let ruleset = default_ruleset()?;
    let grammar = OracleGrammarCompiler::load()
        .map_err(|error| ToolError::OracleGrammar(error.to_string()))?;
    let mut cards = Vec::new();
    for line in source.lines().filter(|line| !line.trim().is_empty()) {
        let source: CardSource = serde_json::from_str(line)?;
        let oracle_id = source.oracle_id.clone();
        let compiled = grammar.compile(&source, &ruleset);
        let result = compiled
            .map_err(|error| format!("source: {:?}", error.diagnostics))
            .and_then(|card| {
                compile_catalog(
                    &ruleset,
                    vec![card],
                    None,
                    CatalogRulesTextPolicy::AllowSyntheticOverlay,
                )
                .map(|compiled| compiled.catalog)
                .map_err(|error| format!("catalog: {error}"))
            });
        cards.push(match result {
            Ok(catalog) => match subject(&catalog, &oracle_id) {
                Some(card) => coverage(&catalog, card),
                None => CardCoverage {
                    oracle_id,
                    shape: None,
                    render_complete: false,
                    reason: Some("catalog: the compiled catalog lacks the source card".to_string()),
                },
            },
            Err(reason) => CardCoverage {
                oracle_id,
                shape: None,
                render_complete: false,
                reason: Some(reason),
            },
        });
    }
    println!("{}", serde_json::to_string(&Report { schema: 6, cards })?);
    Ok(())
}

/// The compiled card for the source line, by Oracle ID: a catalog compiled from
/// one source may hold more cards than that source (a venture card brings its
/// dungeons, placed before it), so the subject is not simply the first card.
fn subject(catalog: &DefinitionCatalog, oracle_id: &str) -> Option<CardDefId> {
    catalog
        .cards
        .iter()
        .find(|card| card.oracle_id == oracle_id)
        .map(|card| card.id)
}

fn coverage(catalog: &DefinitionCatalog, card: CardDefId) -> CardCoverage {
    let rendering = RulesTextRenderer::new(catalog, ReminderPolicy::None).render_card(card);
    let render_complete = rendering.errors.is_empty();
    let shape = card_shape(catalog, card);
    let reason = if render_complete {
        shape.as_ref().err().cloned()
    } else {
        Some(format!("rendering: {:?}", rendering.errors))
    };
    CardCoverage {
        oracle_id: catalog
            .card(card)
            .map_or_else(String::new, |card| card.oracle_id.clone()),
        shape: shape.ok(),
        render_complete,
        reason,
    }
}

const OUTSIDE: &str = "compiled behavior is outside the class template contract";

fn outside() -> String {
    OUTSIDE.to_owned()
}

/// The card kinds a class template can cover, decided from the compiled type
/// line: each admits its own shape abilities.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Creature,
    Land,
    Spell,
    Equipment,
    Artifact,
}

/// The face's kind, when its card types are exactly a creature or a land (with
/// or without artifact), one of instant and sorcery, or an artifact with the
/// Equipment subtype.
fn kind(catalog: &DefinitionCatalog, face: &FaceDefinition) -> Option<Kind> {
    let types = &catalog.registries.card_types;
    let mut printed: Vec<CardTypeId> = face.type_line.card_types.to_vec();
    printed.sort_unstable();
    // A catalog registers only the types its cards print, so a name it lacks
    // is a type the face does not have, not a missing registry.
    let prints = |names: &[&str]| {
        names
            .iter()
            .map(|name| types.id_for(name))
            .collect::<Option<Vec<CardTypeId>>>()
            .is_some_and(|mut ids| {
                ids.sort_unstable();
                ids == printed
            })
    };
    if prints(&["Creature"])
        || prints(&["Artifact", "Creature"])
        || prints(&["Creature", "Enchantment"])
    {
        return Some(Kind::Creature);
    }
    if prints(&["Land"]) || prints(&["Artifact", "Land"]) {
        return Some(Kind::Land);
    }
    if prints(&["Instant"]) || prints(&["Sorcery"]) {
        return Some(Kind::Spell);
    }
    if prints(&["Artifact"])
        && catalog
            .registries
            .subtypes
            .id_for("Equipment")
            .is_some_and(|equipment| face.type_line.subtypes.contains(&equipment))
    {
        return Some(Kind::Equipment);
    }
    if prints(&["Artifact"]) {
        return Some(Kind::Artifact);
    }
    None
}

fn card_shape(catalog: &DefinitionCatalog, card: CardDefId) -> Result<CardShape, String> {
    let card = catalog.card(card).ok_or_else(outside)?;
    if card.layout != Layout::Normal
        || card.faces.as_slice() != [card.default_face]
        || !card.deck_restrictions.is_empty()
        || !card.casting_restrictions.is_empty()
    {
        return Err(outside());
    }
    let face = catalog.face(card.default_face).ok_or_else(outside)?;
    let kind = kind(catalog, face).ok_or_else(outside)?;
    let (power, toughness) = match (kind, &face.power, &face.toughness) {
        (
            Kind::Creature,
            Some(NumberExpr::Constant(power)),
            Some(NumberExpr::Constant(toughness)),
        ) if *toughness > 0 => (Some(*power), Some(*toughness)),
        (Kind::Land | Kind::Spell | Kind::Equipment | Kind::Artifact, None, None) => (None, None),
        _ => return Err(outside()),
    };
    if face.loyalty.is_some() || face.defense.is_some() {
        return Err(outside());
    }
    let shapes = shapes(catalog, kind, face)?;
    let legendary = catalog.registries.supertypes.id_for("Legendary");
    if face
        .type_line
        .supertypes
        .iter()
        .any(|kind| Some(*kind) != legendary)
    {
        return Err(outside());
    }
    // A placed subject's mana cost is a printed characteristic only: the
    // characteristics and keyword cases put a creature or a land onto the
    // battlefield and never cast it (card_class_cases.characteristics), so a
    // hybrid or Phyrexian symbol is nothing the cases must pay. A cast subject
    // (a spell or an equipment) is paid from the case's five-color fixture pool,
    // which covers only generic and single-color symbols; the template side
    // applies the same rule (card_agent_proven_features.Template.accepts).
    let cost = catalog.cost(face.mana_cost).ok_or_else(outside)?;
    if matches!(kind, Kind::Spell | Kind::Equipment)
        && cost
            .symbols
            .iter()
            .any(|symbol| !matches!(symbol, ManaSymbol::Generic(_) | ManaSymbol::Kind(_)))
    {
        return Err(outside());
    }
    let mut keywords = card
        .keywords
        .iter()
        .map(|keyword| {
            catalog
                .registries
                .keywords
                .get(*keyword)
                .map(|entry| entry.external_id.clone())
        })
        .collect::<Option<Vec<_>>>()
        .ok_or_else(outside)?;
    if shapes.abilities.iter().any(|unit| unit.shape == "bushido") {
        keywords.retain(|word| word != "Bushido");
    }
    keywords.sort();
    if keywords.windows(2).any(|pair| pair[0] == pair[1]) {
        return Err(outside());
    }
    // The numeric pilot proves Rampage alone. In particular, it must not
    // certify trample/Rampage by composing two independent keyword proofs.
    if (shapes.rampage_amount.is_some() && keywords != ["Rampage"])
        || (shapes.rampage_amount.is_none() && keywords.iter().any(|word| word == "Rampage"))
    {
        return Err(outside());
    }
    Ok(CardShape {
        keywords,
        legendary: !face.type_line.supertypes.is_empty(),
        power,
        toughness,
        rampage_amount: shapes.rampage_amount,
        abilities: shapes.abilities,
    })
}

/// A Rampage amount, or every printed ability as a unit.
#[derive(Default)]
struct Shapes {
    rampage_amount: Option<i64>,
    abilities: Vec<PrintedUnit>,
}

/// The face's printed abilities as the units its kind admits, in face order.
/// A creature's may be several, each decoded on its own: whether they compose
/// is the generator's decision, made by executing its templates. Rampage
/// stays alone, and a spell's one resolution is one unit. Granted templates
/// live on the owner, not in the face's printed ability list; the content
/// decoders follow and verify the graph.
fn shapes(
    catalog: &DefinitionCatalog,
    kind: Kind,
    face: &FaceDefinition,
) -> Result<Shapes, String> {
    let printed = face
        .abilities
        .iter()
        .map(|id| catalog.ability(*id))
        .collect::<Option<Vec<_>>>()
        .ok_or_else(outside)?;
    let mut shapes = Shapes::default();
    match (kind, printed.as_slice()) {
        (Kind::Creature, [ability])
            if let Some(rampage) = decode_rampage_keyword(catalog, ability) =>
        {
            shapes.rampage_amount = Some(rampage.amount);
        }
        (Kind::Creature, _) => {
            for ability in &printed {
                // Exalted and prowess print as keywords and reach the report
                // through `card.keywords`; their typed triggers are no units.
                if vizier_content_magic_compiler::is_exalted_keyword(catalog, ability)
                    || vizier_content_magic_compiler::is_prowess_keyword(catalog, ability)
                {
                    continue;
                }
                shapes
                    .abilities
                    .push(unit(ability, creature_unit(catalog, ability))?);
            }
        }
        (Kind::Spell, _) => {
            for ability in &printed {
                shapes.abilities.push(unit(
                    ability,
                    cycling_unit(catalog, ability).or_else(|| spell_unit(catalog, ability)),
                )?);
            }
        }
        (Kind::Land, _) => land_shapes(catalog, face, &printed, &mut shapes)?,
        (Kind::Artifact, [ability]) => {
            shapes
                .abilities
                .push(unit(ability, tap_mana_choice_shape(catalog, ability))?);
        }
        // An Equipment's two printed abilities, the static bonus and then its
        // Equip, are one unit at the bonus's position: the generator's text
        // pattern reads both paragraphs as one shape.
        (Kind::Equipment, [bonus, equip]) => {
            let parameters = decode_equip_pump(catalog, bonus, equip).map(|pump| {
                UnitParameters::EquipPump(EquipPumpShape {
                    cost: pump.cost.iter().map(mana_symbol_text).collect(),
                    power: pump.power,
                    toughness: pump.toughness,
                })
            });
            shapes.abilities.push(unit(bonus, parameters)?);
        }
        (Kind::Equipment | Kind::Artifact, _) => return Err(outside()),
    }
    // Face order: each unit at its own display position, ascending.
    if shapes
        .abilities
        .windows(2)
        .any(|pair| pair[0].index >= pair[1].index)
    {
        return Err(outside());
    }
    Ok(shapes)
}

/// The printed ability as a unit, or the reason naming the first ability
/// that did not decode.
fn unit(
    ability: &AbilityDefinition,
    parameters: Option<UnitParameters>,
) -> Result<PrintedUnit, String> {
    let index = ability.ordinal.checked_add(1).ok_or_else(outside)?;
    let parameters =
        parameters.ok_or_else(|| format!("{OUTSIDE}: printed ability {index} is no class unit"))?;
    Ok(PrintedUnit {
        index,
        shape: parameters.shape(),
        parameters,
    })
}

fn creature_unit(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<UnitParameters> {
    if let Some(amount) = decode_bushido(catalog, ability) {
        return Some(UnitParameters::Bushido(EntersGainLifeShape { amount }));
    }
    if let Some(cost) = decode_morph(catalog, ability) {
        return Some(UnitParameters::Morph(CyclingShape {
            cost: cost.iter().map(mana_symbol_text).collect(),
        }));
    }
    if let Some(cycling) = cycling_unit(catalog, ability) {
        return Some(cycling);
    }
    if let Some(pump) = pump_shape(catalog, ability) {
        return Some(UnitParameters::ActivatedPump(pump));
    }
    if let Some(regenerate) = regenerate_shape(catalog, ability) {
        return Some(UnitParameters::ActivatedRegenerate(regenerate));
    }
    if let Some(mana) = tap_mana_shape(catalog, ability) {
        return Some(UnitParameters::ActivatedTapMana(mana));
    }
    if let Some(mana) = tap_mana_choice_shape(catalog, ability) {
        return Some(mana);
    }
    if let Some(gain) = decode_enters_gain_life(catalog, ability) {
        return Some(UnitParameters::EntersGainLife(EntersGainLifeShape {
            amount: gain.amount,
        }));
    }
    if let Some(draw) = decode_enters_draw(catalog, ability) {
        return Some(UnitParameters::EntersDraw(EntersDrawShape {
            count: draw.count,
        }));
    }
    if decode_dies_draw(catalog, ability) {
        return Some(UnitParameters::DiesDraw(DiesDrawShape { count: 1 }));
    }
    if decode_enters_explore(catalog, ability) {
        return Some(UnitParameters::EntersExplore(EntersExploreShape {}));
    }
    if let Some(amount) = decode_enters_scry(catalog, ability) {
        return Some(UnitParameters::EntersScry(EntersScryShape {
            amount: i64::from(amount),
        }));
    }
    if decode_attacks_each_combat(catalog, ability) {
        return Some(UnitParameters::AttacksEachCombat(AttacksEachCombatShape {}));
    }
    if decode_cant_be_blocked(catalog, ability) {
        return Some(UnitParameters::CantBeBlocked(CantBeBlockedShape {}));
    }
    if decode_block_only_flying(catalog, ability) {
        return Some(UnitParameters::BlockOnlyFlying(BlockOnlyFlyingShape {}));
    }
    if decode_cant_block(catalog, ability) {
        return Some(UnitParameters::CantBlock(CantBlockShape {}));
    }
    if let Some(pump) = decode_enters_pump_target(catalog, ability) {
        return Some(UnitParameters::EntersPumpTarget(EntersPumpTargetShape {
            power: pump.power,
            toughness: pump.toughness,
        }));
    }
    if let Some((power, toughness)) = decode_attacks_self_pump(catalog, ability) {
        return Some(UnitParameters::AttacksSelfPump(EntersPumpTargetShape {
            power,
            toughness,
        }));
    }
    if let Some((recipient, amount)) = decode_source_entry_damage(catalog, ability) {
        return Some(UnitParameters::EntersDamage(EntersDamageShape {
            amount,
            recipient,
        }));
    }
    tap_target_shape(catalog, ability).map(UnitParameters::ActivatedTapTarget)
}

fn spell_unit(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> Option<UnitParameters> {
    if let Some(draw) = decode_spell_draw(catalog, ability) {
        return Some(UnitParameters::SpellDraw(draw));
    }
    if let Some(pump) = decode_spell_pump_trample(catalog, ability) {
        return Some(UnitParameters::SpellPumpTrample(SpellPumpTargetShape {
            power: pump.power,
            toughness: pump.toughness,
        }));
    }
    if let Some(pump) = decode_spell_pump_controlled(catalog, ability) {
        return Some(UnitParameters::SpellPumpControlled(SpellPumpTargetShape {
            power: pump.power,
            toughness: pump.toughness,
        }));
    }
    if let Some(pump) = decode_spell_pump_target(catalog, ability) {
        return Some(UnitParameters::SpellPumpTarget(SpellPumpTargetShape {
            power: pump.power,
            toughness: pump.toughness,
        }));
    }
    decode_spell_damage_any_target(catalog, ability).map(|damage| {
        UnitParameters::SpellDamageAnyTarget(SpellDamageAnyTargetShape {
            amount: damage.amount,
        })
    })
}

/// The mana kinds a land's basic land types add intrinsically (CR 305.6).
fn basic_land_kinds(catalog: &DefinitionCatalog, face: &FaceDefinition) -> Vec<ManaKind> {
    [
        ("Plains", ManaKind::White),
        ("Island", ManaKind::Blue),
        ("Swamp", ManaKind::Black),
        ("Mountain", ManaKind::Red),
        ("Forest", ManaKind::Green),
    ]
    .into_iter()
    .filter(|(subtype, _)| {
        catalog
            .registries
            .subtypes
            .id_for(subtype)
            .is_some_and(|id| face.type_line.subtypes.contains(&id))
    })
    .map(|(_, kind)| kind)
    .collect()
}

/// A land's units once any intrinsic mana ability the compiler printed is set
/// aside, one against each of its basic land types (the engine gives a typed
/// land its mana whether or not the face lists it): each other printed
/// ability, in face order, is the tapped-entry replacement or, on a land with
/// no basic type, a printed tap-mana ability, or a fixed entry life gain.
/// A land with none is no shape.
fn land_shapes(
    catalog: &DefinitionCatalog,
    face: &FaceDefinition,
    printed: &[&AbilityDefinition],
    shapes: &mut Shapes,
) -> Result<(), String> {
    let typed = basic_land_kinds(catalog, face);
    let mut intrinsic = typed.clone();
    let mut others = Vec::new();
    for ability in printed {
        match decode_activated_tap_mana(catalog, ability) {
            Some(mana) if intrinsic.contains(&mana.kind) => {
                intrinsic.retain(|kind| *kind != mana.kind);
            }
            _ => others.push(*ability),
        }
    }
    if others.is_empty() {
        return Err(outside());
    }
    for ability in others {
        let parameters = if let Some(cycling) = cycling_unit(catalog, ability) {
            Some(cycling)
        } else if decode_enters_tapped(catalog, ability) {
            Some(UnitParameters::EntersTapped(EntersTappedShape {}))
        } else if let Some(gain) = decode_enters_gain_life(catalog, ability) {
            Some(UnitParameters::LandEntersGainLife(EntersGainLifeShape {
                amount: gain.amount,
            }))
        } else if typed.is_empty() {
            tap_mana_shape(catalog, ability)
                .map(UnitParameters::ActivatedTapMana)
                .or_else(|| tap_mana_damage_shape(catalog, ability))
                .or_else(|| tap_mana_choice_shape(catalog, ability))
        } else {
            None
        };
        shapes.abilities.push(unit(ability, parameters)?);
    }
    Ok(())
}

fn cycling_unit(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<UnitParameters> {
    decode_cycling(catalog, ability).map(|cost| {
        UnitParameters::Cycling(CyclingShape {
            cost: cost.iter().map(mana_symbol_text).collect(),
        })
    })
}

fn tap_mana_shape(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<ActivatedTapManaShape> {
    let mana = decode_activated_tap_mana(catalog, ability)?;
    Some(ActivatedTapManaShape {
        adds: vec![mana_symbol_text(&ManaSymbol::Kind(mana.kind))],
    })
}

fn tap_mana_damage_shape(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<UnitParameters> {
    let (choices, amount) = decode_activated_tap_mana_damage(catalog, ability)?;
    Some(UnitParameters::ActivatedTapManaDamage(
        ActivatedTapManaDamageShape {
            choices: choices
                .into_iter()
                .map(|kind| mana_symbol_text(&ManaSymbol::Kind(kind)))
                .collect(),
            amount,
        },
    ))
}

fn tap_mana_choice_shape(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<UnitParameters> {
    if decode_activated_tap_mana_any_color(catalog, ability).is_some() {
        return Some(UnitParameters::ActivatedTapManaAnyColor(
            ActivatedTapManaAnyColorShape {},
        ));
    }
    let choices = decode_activated_tap_mana_choice(catalog, ability)?;
    Some(UnitParameters::ActivatedTapManaChoice(
        ActivatedTapManaChoiceShape {
            choices: choices
                .into_iter()
                .map(|kind| mana_symbol_text(&ManaSymbol::Kind(kind)))
                .collect(),
        },
    ))
}

fn tap_target_shape(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<ActivatedTapTargetShape> {
    let tap = decode_activated_tap_target(catalog, ability)?;
    Some(ActivatedTapTargetShape {
        cost: tap.cost.iter().map(mana_symbol_text).collect(),
        taps_source: tap.taps_source,
        once_each_turn: tap.once_each_turn,
    })
}

fn regenerate_shape(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<ActivatedRegenerateShape> {
    let regenerate = decode_activated_regenerate(catalog, ability)?;
    Some(ActivatedRegenerateShape {
        cost: regenerate.cost.iter().map(mana_symbol_text).collect(),
        once_each_turn: regenerate.once_each_turn,
    })
}

fn pump_shape(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<ActivatedPumpShape> {
    let pump = decode_activated_pump(catalog, ability)?;
    Some(ActivatedPumpShape {
        cost: pump.cost.iter().map(mana_symbol_text).collect(),
        power: pump.power,
        toughness: pump.toughness,
        once_each_turn: pump.once_each_turn,
    })
}

#[cfg(test)]
#[path = "class_coverage_tests.rs"]
mod tests;
