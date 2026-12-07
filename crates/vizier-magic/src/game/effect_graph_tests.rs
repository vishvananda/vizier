use super::*;

#[path = "effect_graph_payment_tests.rs"]
mod payment;
use crate::state::{AffectedSetPolicy, Duration, EffectKind, TypedValue};
use crate::{SemanticCostSource, SemanticEffectHandle, SemanticObjectReference, SimulationError};

pub(super) const BEAR: &str = "00000000-0000-4000-8000-000000009951";
pub(super) const GROWTH: &str = "00000000-0000-4000-8000-000000009952";
pub(super) const PATTERNED: &str = "00000000-0000-4000-8000-000000009953";
pub(super) const WINGS: &str = "00000000-0000-4000-8000-000000009954";
pub(super) const DEVICE: &str = "00000000-0000-4000-8000-000000009955";
pub(super) const KEEPER: &str = "00000000-0000-4000-8000-000000009956";
const TROLL: &str = "00000000-0000-4000-8000-000000009957";
const STONE: &str = "00000000-0000-4000-8000-000000009958";
const WARD: &str = "00000000-0000-4000-8000-000000009959";
const DODGE: &str = "00000000-0000-4000-8000-000000009960";
const BASILISK: &str = "00000000-0000-4000-8000-000000009961";
const BLOCKER: &str = "00000000-0000-4000-8000-000000009962";
const COFFIN: &str = "00000000-0000-4000-8000-000000009963";
const SCHEDULES: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009951","name":"Graph Bear","layout":"normal","mana_cost":"{0}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009961","name":"Graph Basilisk","layout":"normal","mana_cost":"{0}","type_line":"Creature — Basilisk","oracle_text":"Whenever this creature blocks or becomes blocked by a non-Wall creature, destroy that creature at end of combat.","power":"0","toughness":"1"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009962","name":"Graph Blocker","layout":"normal","mana_cost":"{0}","type_line":"Creature — Beast","oracle_text":"","power":"1","toughness":"5"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009963","name":"Graph Coffin","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"You may choose not to untap this artifact during your untap step.\n{0}, {T}: Exile target creature and all Auras attached to it. Note the number and kind of counters that were on that creature. When this artifact leaves the battlefield or becomes untapped, return that exiled card to the battlefield under its owner's control tapped with the noted number and kind of counters on it. If you do, return the other exiled cards to the battlefield under their owner's control attached to that permanent.\n{0}: Untap this artifact."}"#,
);
const QUERIES: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009951","name":"Graph Bear","layout":"normal","mana_cost":"{0}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009959","name":"Graph Regeneration Ward","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{T}: Target creature can't be regenerated this turn."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009960","name":"Graph Dodge Stone","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{T}: Target creature with power 2 or less can't be blocked this turn."}"#,
);
const SHIELDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009957","name":"Graph Troll","layout":"normal","mana_cost":"{0}","type_line":"Creature — Troll","oracle_text":"{0}: Regenerate this creature.","power":"2","toughness":"2"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009958","name":"Graph Healing Stone","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{T}: Prevent the next 1 damage that would be dealt to any target this turn."}"#,
);
pub(super) const PRODUCERS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009951","name":"Graph Bear","layout":"normal","mana_cost":"{0}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009953","name":"Graph Patterned Land","layout":"normal","type_line":"Land","oracle_text":"{0}: This land becomes a 3/5 Assembly-Worker artifact creature until end of turn. It's still a land."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009954","name":"Graph Wings","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{0}, {T}: Target creature gains flying until end of combat."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009955","name":"Graph Device","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{0}, {T}: Target creature gets +2/+2 for as long as this artifact remains tapped."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009956","name":"Graph Keeper","layout":"normal","mana_cost":"{0}","type_line":"Artifact Creature — Bear","oracle_text":"{0}: Gain control of target artifact for as long as you control this artifact.","power":"2","toughness":"2"}"#,
);
const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009951","name":"Graph Bear","layout":"normal","mana_cost":"{0}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009952","name":"Graph Growth","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Target creature gets +3/+3 until end of turn."}"#,
);

/// Deploys a creature and resolves two pumps on it. `library` fills both
/// libraries, so twins can differ only in hidden order.
fn pumped(library: &[&str]) -> MagicEngine {
    let pack = CardPack::from_json_lines(CARDS).expect("graph pack");
    let deck = |cards: &[&str]| {
        cards
            .iter()
            .map(|oracle| pack.id_for_oracle(oracle).expect("card"))
            .collect::<Vec<_>>()
    };
    let hand = [BEAR, GROWTH, GROWTH];
    let mut first = deck(library);
    first.extend(deck(&hand));
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"effect-graph-001"),
        [17; 32],
        pack.clone(),
        [(PlayerId(1), first), (PlayerId(2), deck(&[BEAR; 6]))],
        3,
    )
    .expect("engine");
    let mut command = 1;
    let bear = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, BEAR);
    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::CastSpell { object: bear },
    );
    pass(&mut engine, PlayerId(1), &mut command);
    pass(&mut engine, PlayerId(2), &mut command);
    let bear = object_in(&engine, None, ZoneKind::Battlefield, BEAR);
    for _ in 0..2 {
        let growth = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, GROWTH);
        cast_target(
            &mut engine,
            PlayerId(1),
            &mut command,
            growth,
            Target::Object(bear),
        );
        pass(&mut engine, PlayerId(1), &mut command);
        pass(&mut engine, PlayerId(2), &mut command);
    }
    engine
}

fn only_part_captures(
    effect: &crate::SemanticEffectState,
) -> &[crate::state::TypedValue<crate::SemanticObjectReference, crate::SemanticComponentReference>]
{
    let EffectKind::Continuous(continuous) = &effect.kind else {
        panic!("continuous effect");
    };
    assert_eq!(continuous.parts.len(), 1);
    continuous.parts[0]
        .captures(&effect.captured)
        .expect("part captures")
}

#[test]
fn continuous_effects_export_bound_recipients_captures_and_order() {
    let engine = pumped(&[BEAR, BEAR, BEAR]);
    let graph = engine.semantic_reference_graph(PlayerId(1)).expect("graph");
    let bear = graph
        .battlefield
        .iter()
        .find(|card| card.characteristics.power == Some(8.into()))
        .expect("twice-pumped bear");
    assert_eq!(graph.effects.len(), 2);
    for (index, effect) in graph.effects.iter().enumerate() {
        assert_eq!(effect.id, SemanticEffectHandle(index as u64 + 1));
        assert_eq!(effect.controller, Some(PlayerId(1)));
        let EffectKind::Continuous(continuous) = &effect.kind else {
            panic!("continuous effect");
        };
        assert_eq!(
            continuous.affected,
            AffectedSetPolicy::Locked(vec![SemanticObjectReference::Present(bear.handle)])
        );
        assert!(
            only_part_captures(effect)
                .iter()
                .any(|value| *value == TypedValue::Integer(3.into()))
        );
        // The resolved spell is a retained source, never its graveyard card.
        let SemanticCostSource::Object(SemanticObjectReference::Snapshot(source)) = effect.source
        else {
            panic!("retained spell source: {:?}", effect.source);
        };
        assert!(graph.snapshots.iter().any(|row| row.handle == source));
    }
    assert!(graph.effects[0].created_at < graph.effects[1].created_at);
    // Both recipients see the same public effects.
    let opponent = engine.semantic_reference_graph(PlayerId(2)).expect("graph");
    assert_eq!(opponent.effects, graph.effects);
}

#[test]
fn continuous_effects_are_identical_across_hidden_library_twins() {
    let first = pumped(&[BEAR, GROWTH, BEAR]);
    let second = pumped(&[GROWTH, BEAR, BEAR]);
    for viewer in [PlayerId(1), PlayerId(2)] {
        let left = first.semantic_reference_graph(viewer).expect("graph");
        let right = second.semantic_reference_graph(viewer).expect("graph");
        assert_eq!(left.effects, right.effects);
        assert_eq!(left.history, right.history);
    }
}

#[test]
fn continuous_effects_reject_unexplained_and_private_operands() {
    let engine = pumped(&[BEAR, BEAR, BEAR]);
    let id = engine
        .state
        .effects()
        .iter()
        .map(|(id, _)| id)
        .next()
        .expect("effect");

    // An extra value outside every part's operands could be private.
    let mut extra = engine.clone();
    extra
        .state
        .effects_mut()
        .get_mut(id)
        .expect("effect")
        .captured
        .push(TypedValue::Integer(7.into()));
    assert_eq!(
        extra.semantic_reference_graph(PlayerId(1)),
        Err(SimulationError::InvalidObservation)
    );

    // A recipient in a hidden zone is not disclosed by a public effect.
    let mut hidden = engine.clone();
    let card = object_in(&hidden, Some(PlayerId(2)), ZoneKind::Hand, BEAR);
    let EffectKind::Continuous(continuous) =
        &mut hidden.state.effects_mut().get_mut(id).expect("effect").kind
    else {
        panic!("continuous effect");
    };
    continuous.affected =
        AffectedSetPolicy::Locked(vec![crate::state::ObjectReference::Live(card)]);
    assert_eq!(
        hidden.semantic_reference_graph(PlayerId(1)),
        Err(SimulationError::IncompleteKnowledge)
    );

    // An unregistered operation has no operand shape to validate against.
    let mut unknown = engine.clone();
    let EffectKind::Continuous(continuous) = &mut unknown
        .state
        .effects_mut()
        .get_mut(id)
        .expect("effect")
        .kind
    else {
        panic!("continuous effect");
    };
    continuous.parts[0].operation = crate::state::EffectKindId(u32::MAX);
    assert_eq!(
        unknown.semantic_reference_graph(PlayerId(1)),
        Err(SimulationError::IncompleteKnowledge)
    );
    assert!(engine.semantic_reference_graph(PlayerId(1)).is_ok());
}

pub(super) fn activate(
    engine: &mut MagicEngine,
    command: &mut u64,
    oracle: &str,
    target: ObjectId,
) {
    let definition = engine.pack.id_for_oracle(oracle).expect("source");
    let source = object_in(engine, None, ZoneKind::Battlefield, oracle);
    let ability_ordinal = engine.pack.activated_ability_definitions(definition)[0].ordinal;
    let id = *command;
    let outcome = engine.submit(
        meta(engine, PlayerId(1), id),
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source,
                ability_ordinal,
            },
        },
    );
    if let MagicOutcome::Suspended(decision) = outcome {
        committed(
            &engine.submit(
                meta(engine, PlayerId(1), id),
                decision
                    .choose_single(Target::Object(target))
                    .expect("legal target"),
            ),
        );
    } else {
        committed(&outcome);
    }
    *command += 1;
    pass(engine, PlayerId(1), command);
    pass(engine, PlayerId(2), command);
}

/// Plays the producer fixture: an animated land, end-of-combat flying, a
/// remains-tapped pump and a source-bound control change.
pub(super) fn producer_engine() -> MagicEngine {
    let pack = payment::pack(PRODUCERS);
    let deck = |cards: &[&str]| {
        cards
            .iter()
            .map(|oracle| pack.id_for_oracle(oracle).expect("card"))
            .collect::<Vec<_>>()
    };
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"effect-graph-002"),
        [19; 32],
        pack.clone(),
        [
            (
                PlayerId(1),
                payment::deck(
                    &pack,
                    deck(&[BEAR, BEAR, PATTERNED, BEAR, WINGS, DEVICE, KEEPER]),
                ),
            ),
            (PlayerId(2), deck(&[BEAR; 7])),
        ],
        5,
    )
    .expect("engine");
    let mut command = 1;
    let land = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, PATTERNED);
    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::PlayLand { object: land },
    );
    for oracle in [BEAR, WINGS, DEVICE, KEEPER] {
        let object = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, oracle);
        submit(
            &mut engine,
            PlayerId(1),
            &mut command,
            MagicCommand::CastSpell { object },
        );
        pass(&mut engine, PlayerId(1), &mut command);
        pass(&mut engine, PlayerId(2), &mut command);
    }
    let land = object_in(&engine, None, ZoneKind::Battlefield, PATTERNED);
    let bear = object_in(&engine, None, ZoneKind::Battlefield, BEAR);
    let device = object_in(&engine, None, ZoneKind::Battlefield, DEVICE);
    activate(&mut engine, &mut command, PATTERNED, land);
    activate(&mut engine, &mut command, WINGS, bear);
    activate(&mut engine, &mut command, DEVICE, bear);
    activate(&mut engine, &mut command, KEEPER, device);

    engine
}

#[test]
fn continuous_effect_producers_export_durations_parts_and_conditions() {
    let engine = producer_engine();
    payment::assert_payment(&engine);
    let graph = engine.semantic_reference_graph(PlayerId(1)).expect("graph");
    let effects = &graph.effects;
    assert_eq!(effects.len(), 4);
    assert!(matches!(effects[0].duration, Duration::UntilEndOfTurn(_)));
    assert!(matches!(effects[1].duration, Duration::UntilEndOfCombat(_)));
    let device_handle = graph
        .battlefield
        .iter()
        .find(|card| card.representation.card_definition() == engine.pack.id_for_oracle(DEVICE))
        .expect("device")
        .handle;
    assert!(matches!(
        effects[2].duration,
        Duration::WhileSourceRemainsTapped {
            source: SemanticObjectReference::Present(source),
            ..
        } if source == device_handle
    ));
    assert!(matches!(effects[3].duration, Duration::WhileSource(_)));
    let parts = |index: usize| {
        let EffectKind::Continuous(continuous) = &effects[index].kind else {
            panic!("continuous effect");
        };
        continuous
    };
    // The land's type and P/T changes are grouped parts of one effect, and
    // the control change keeps its content-level duration condition.
    assert!(parts(0).parts.len() > 1);
    assert!(!parts(3).duration_conditions.is_empty());
    // Activated effects keep their resolved ability occurrence as source; the
    // land's own effect names the land.
    assert!(matches!(
        effects[0].source,
        SemanticCostSource::Object(SemanticObjectReference::Present(_))
    ));
    for effect in &effects[1..] {
        let SemanticCostSource::Ability(handle) = effect.source else {
            panic!("ability source: {:?}", effect.source);
        };
        let ability = graph
            .ability_snapshots
            .iter()
            .find(|row| row.handle == handle)
            .expect("ability row");
        assert!(ability.references.activated.is_some());
        assert!(matches!(
            ability.references.source,
            Some(SemanticObjectReference::Present(_))
        ));
    }
    assert_eq!(graph.ability_snapshots.len(), 3);
    let opponent = engine.semantic_reference_graph(PlayerId(2)).expect("graph");
    assert_eq!(opponent.effects, graph.effects);
    assert_eq!(opponent.ability_snapshots, graph.ability_snapshots);
}

#[test]
fn replacement_and_prevention_shields_export_with_their_layouts() {
    use crate::state::{
        DAMAGE_PREVENTION_REPLACEMENT_CLASS, LOCKED_DAMAGE_PREVENTION_PREDICATE,
        REGENERATION_DESTROY_PREDICATE, REGENERATION_REPLACEMENT_CLASS,
    };
    let pack = payment::pack(SHIELDS);
    let troll = pack.id_for_oracle(TROLL).expect("troll");
    let stone = pack.id_for_oracle(STONE).expect("stone");
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"effect-graph-003"),
        [23; 32],
        pack.clone(),
        [
            (
                PlayerId(1),
                payment::deck(&pack, vec![troll, troll, troll, stone]),
            ),
            (PlayerId(2), vec![troll; 4]),
        ],
        2,
    )
    .expect("engine");
    let mut command = 1;
    for oracle in [TROLL, STONE] {
        let object = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, oracle);
        submit(
            &mut engine,
            PlayerId(1),
            &mut command,
            MagicCommand::CastSpell { object },
        );
        pass(&mut engine, PlayerId(1), &mut command);
        pass(&mut engine, PlayerId(2), &mut command);
    }
    let creature = object_in(&engine, None, ZoneKind::Battlefield, TROLL);
    activate(&mut engine, &mut command, TROLL, creature);
    activate(&mut engine, &mut command, STONE, creature);

    payment::assert_payment(&engine);
    let graph = engine.semantic_reference_graph(PlayerId(1)).expect("graph");
    let troll = graph
        .battlefield
        .iter()
        .find(|card| card.representation.card_definition() == Some(troll))
        .expect("troll row")
        .handle;
    let [regeneration, shield] = graph.effects.as_slice() else {
        panic!("two shields: {:?}", graph.effects);
    };
    let EffectKind::Replacement(replacement) = &regeneration.kind else {
        panic!("regeneration replacement");
    };
    assert_eq!(replacement.priority, REGENERATION_REPLACEMENT_CLASS);
    assert_eq!(replacement.predicate, Some(REGENERATION_DESTROY_PREDICATE));
    assert_eq!(replacement.remaining, Some(1.into()));
    let EffectKind::Prevention(prevention) = &shield.kind else {
        panic!("prevention shield");
    };
    assert_eq!(prevention.priority, DAMAGE_PREVENTION_REPLACEMENT_CLASS);
    assert_eq!(
        prevention.predicate,
        Some(LOCKED_DAMAGE_PREVENTION_PREDICATE)
    );
    assert_eq!(prevention.shield, 1.into());
    for effect in [regeneration, shield] {
        assert_eq!(
            effect.captured,
            [TypedValue::Object(SemanticObjectReference::Present(troll))]
        );
        assert!(matches!(effect.source, SemanticCostSource::Ability(_)));
    }
    let opponent = engine.semantic_reference_graph(PlayerId(2)).expect("graph");
    assert_eq!(opponent.effects, graph.effects);

    // A shape the layout table does not list could hide a private operand.
    let mut malformed = engine.clone();
    let id = malformed
        .state
        .effects()
        .iter()
        .find(|(_, effect)| matches!(effect.kind, EffectKind::Prevention(_)))
        .expect("prevention")
        .0;
    malformed
        .state
        .effects_mut()
        .get_mut(id)
        .expect("shield")
        .captured = vec![TypedValue::Integer(1.into())];
    assert_eq!(
        malformed.semantic_reference_graph(PlayerId(1)),
        Err(SimulationError::InvalidObservation)
    );
}

#[test]
fn query_effects_export_with_their_layouts() {
    use crate::state::{RuleQueryKind, RuleTag};
    let pack = payment::pack(QUERIES);
    let bear = pack.id_for_oracle(BEAR).expect("bear");
    let ward = pack.id_for_oracle(WARD).expect("ward");
    let dodge = pack.id_for_oracle(DODGE).expect("dodge");
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"effect-graph-004"),
        [29; 32],
        pack.clone(),
        [
            (
                PlayerId(1),
                payment::deck(&pack, vec![bear, bear, bear, dodge, ward]),
            ),
            (PlayerId(2), vec![bear; 5]),
        ],
        3,
    )
    .expect("engine");
    let mut command = 1;
    for oracle in [BEAR, WARD, DODGE] {
        let object = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, oracle);
        submit(
            &mut engine,
            PlayerId(1),
            &mut command,
            MagicCommand::CastSpell { object },
        );
        pass(&mut engine, PlayerId(1), &mut command);
        pass(&mut engine, PlayerId(2), &mut command);
    }
    let creature = object_in(&engine, None, ZoneKind::Battlefield, BEAR);
    activate(&mut engine, &mut command, WARD, creature);
    activate(&mut engine, &mut command, DODGE, creature);

    payment::assert_payment(&engine);
    let graph = engine.semantic_reference_graph(PlayerId(1)).expect("graph");
    let handle = graph
        .battlefield
        .iter()
        .find(|card| card.characteristics.power.is_some())
        .expect("bear row")
        .handle;
    let queries = graph
        .effects
        .iter()
        .map(|effect| {
            let EffectKind::Query(query) = &effect.kind else {
                panic!("query effect: {:?}", effect.kind);
            };
            assert_eq!(query.kind, RuleQueryKind::Restriction);
            assert_eq!(
                effect.captured,
                [TypedValue::Object(SemanticObjectReference::Present(handle))]
            );
            query.query
        })
        .collect::<Vec<_>>();
    // Can't be regenerated, then can't be blocked.
    assert_eq!(queries, [RuleTag(42), RuleTag(41)]);
    let opponent = engine.semantic_reference_graph(PlayerId(2)).expect("graph");
    assert_eq!(opponent.effects, graph.effects);

    let mut unlisted = engine.clone();
    let id = unlisted.state.effects().iter().next().expect("query").0;
    let EffectKind::Query(query) = &mut unlisted
        .state
        .effects_mut()
        .get_mut(id)
        .expect("query")
        .kind
    else {
        panic!("query effect");
    };
    query.query = RuleTag(999_999);
    assert_eq!(
        unlisted.semantic_reference_graph(PlayerId(1)),
        Err(SimulationError::IncompleteKnowledge)
    );
}

/// Passes priority until `stop` holds, submitting nothing else.
fn pass_until(engine: &mut MagicEngine, command: &mut u64, stop: impl Fn(&MagicEngine) -> bool) {
    while !stop(engine) {
        let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
            panic!(
                "priority window expected at {:?}",
                engine.active_flow().turn.step
            );
        };
        pass(engine, holder, command);
    }
}

#[test]
fn delayed_and_scheduled_effects_export_through_the_closure() {
    use crate::state::StepKind;
    let pack = payment::pack(SCHEDULES);
    let deck = |cards: &[&str]| {
        cards
            .iter()
            .map(|oracle| pack.id_for_oracle(oracle).expect("card"))
            .collect::<Vec<_>>()
    };
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"effect-graph-005"),
        [31; 32],
        pack.clone(),
        [
            (
                PlayerId(1),
                payment::deck(&pack, deck(&[BEAR, BEAR, BEAR, BEAR, COFFIN, BASILISK])),
            ),
            (
                PlayerId(2),
                deck(&[BEAR, BEAR, BEAR, BEAR, BLOCKER, BLOCKER]),
            ),
        ],
        2,
    )
    .expect("engine");
    let mut command = 1;
    for oracle in [BASILISK, COFFIN] {
        let object = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, oracle);
        submit(
            &mut engine,
            PlayerId(1),
            &mut command,
            MagicCommand::CastSpell { object },
        );
        pass(&mut engine, PlayerId(1), &mut command);
        pass(&mut engine, PlayerId(2), &mut command);
    }
    advance_to_next_turn(&mut engine, &mut command);
    for _ in 0..2 {
        let object = object_in(&engine, Some(PlayerId(2)), ZoneKind::Hand, BLOCKER);
        submit(
            &mut engine,
            PlayerId(2),
            &mut command,
            MagicCommand::CastSpell { object },
        );
        pass(&mut engine, PlayerId(2), &mut command);
        pass(&mut engine, PlayerId(1), &mut command);
    }
    advance_to_next_turn(&mut engine, &mut command);
    let blockers = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|object| engine.card_definition(*object) == pack.id_for_oracle(BLOCKER))
        .collect::<Vec<_>>();
    activate(&mut engine, &mut command, COFFIN, blockers[1]);
    let basilisk = object_in(&engine, None, ZoneKind::Battlefield, BASILISK);
    pass_until(&mut engine, &mut command, |engine| {
        engine.active_flow().turn.step == Some(StepKind::DeclareAttackers)
    });
    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: vec![basilisk],
            defender: PlayerId(2),
            bands: Vec::new(),
        },
    );
    pass_until(&mut engine, &mut command, |engine| {
        engine.active_flow().turn.step == Some(StepKind::DeclareBlockers)
    });
    submit(
        &mut engine,
        PlayerId(2),
        &mut command,
        MagicCommand::DeclareBlockers {
            blocks: vec![crate::BlockAssignment {
                blocker: blockers[0],
                attacker: basilisk,
            }],
        },
    );
    pass_until(&mut engine, &mut command, |engine| {
        engine
            .state
            .effects()
            .iter()
            .any(|(_, effect)| matches!(effect.kind, EffectKind::DelayedTrigger(_)))
    });

    payment::assert_payment(&engine);
    let graph = engine.semantic_reference_graph(PlayerId(1)).expect("graph");
    let blocker = graph
        .battlefield
        .iter()
        .find(|card| card.representation.card_definition() == pack.id_for_oracle(BLOCKER))
        .expect("remaining blocker")
        .handle;
    let delayed = graph
        .effects
        .iter()
        .find(|effect| matches!(effect.kind, EffectKind::DelayedTrigger(_)))
        .expect("delayed destruction");
    assert_eq!(
        delayed.captured,
        [TypedValue::Object(SemanticObjectReference::Present(
            blocker
        ))]
    );
    let scheduled = graph
        .effects
        .iter()
        .find_map(|effect| match &effect.kind {
            EffectKind::Scheduled(scheduled) => Some((effect, scheduled)),
            _ => None,
        })
        .expect("linked return");
    assert_eq!(scheduled.1.tracked.len(), 1);
    assert!(matches!(
        scheduled.0.captured.as_slice(),
        [TypedValue::Object(SemanticObjectReference::Snapshot(_))]
    ));
    let opponent = engine.semantic_reference_graph(PlayerId(2)).expect("graph");
    assert_eq!(opponent.effects, graph.effects);

    // An integer capture's scheduling tag is not retained, so it is withheld.
    let mut integer = engine.clone();
    let id = integer
        .state
        .effects()
        .iter()
        .find(|(_, effect)| matches!(effect.kind, EffectKind::DelayedTrigger(_)))
        .expect("delayed")
        .0;
    integer
        .state
        .effects_mut()
        .get_mut(id)
        .expect("delayed")
        .captured = vec![TypedValue::Integer(2.into())];
    assert_eq!(
        integer.semantic_reference_graph(PlayerId(1)),
        Err(SimulationError::IncompleteKnowledge)
    );
}
