use super::*;

const MAKER: &str = "00000000-0000-4000-8000-000000000901";
const CLONE: &str = "00000000-0000-4000-8000-000000000902";
const AURA: &str = "00000000-0000-4000-8000-000000000903";
const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000901","name":"Token Foundry","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{0}: Create a 1/1 colorless Insect artifact creature token named Wasp with flying, \"This token can't be enchanted.\", and \"{0}: Regenerate this permanent.\"\n{0}, Sacrifice this artifact: Add {C}."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000902","name":"Any Mimic","layout":"normal","mana_cost":"{0}","type_line":"Creature — Shapeshifter","oracle_text":"You may have this creature enter as a copy of any creature on the battlefield.","power":"0","toughness":"0"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000903","name":"Any Aura","layout":"normal","mana_cost":"{0}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature gets +1/+1."}"#,
);

fn engine() -> MagicEngine {
    let pack = CardPack::from_json_lines(CARDS).expect("token bodies compile and render");
    let maker = pack.id_for_oracle(MAKER).expect("maker");
    let clone = pack.id_for_oracle(CLONE).expect("clone");
    let aura = pack.id_for_oracle(AURA).expect("aura");
    MagicEngine::new_with_opening_hands(
        MatchId(*b"token-abilities!"),
        [61; 32],
        pack,
        [
            (PlayerId(1), vec![maker, clone, aura]),
            (PlayerId(2), vec![maker, clone, aura]),
        ],
        3,
    )
    .expect("engine")
}

fn assert_attachment_restriction(engine: &MagicEngine, token: ObjectId) {
    let aura = object_in(engine, Some(PlayerId(1)), ZoneKind::Hand, AURA);
    assert!(
        crate::state::aura_attachment_prohibited(
            &engine.state,
            engine.pack.catalog(),
            &engine.characteristic_rules,
            token,
            aura,
            true,
        )
        .expect("existing Aura restriction")
    );
}

fn activate(engine: &mut MagicEngine, command: &mut u64, source: ObjectId, ordinal: u32) {
    submit(
        engine,
        PlayerId(1),
        command,
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source,
                ability_ordinal: ordinal,
            },
        },
    );
}

fn resolve(engine: &mut MagicEngine, command: &mut u64) {
    pass(engine, PlayerId(1), command);
    pass(engine, PlayerId(2), command);
}

fn create_token(engine: &mut MagicEngine, command: &mut u64) -> (ObjectId, ObjectId) {
    let object = object_in(engine, Some(PlayerId(1)), ZoneKind::Hand, MAKER);
    submit(
        engine,
        PlayerId(1),
        command,
        MagicCommand::CastSpell { object },
    );
    resolve(engine, command);
    let maker = object_in(engine, None, ZoneKind::Battlefield, MAKER);
    activate(engine, command, maker, 0);
    resolve(engine, command);
    let token = engine
        .creatures()
        .into_iter()
        .find(|object| engine.card_definition(*object).is_none())
        .expect("created token");
    (maker, token)
}

#[test]
fn creator_provenance_selection_preserves_order_and_bounds_candidate_work() {
    use super::super::evaluator::{DestroySelection, EvaluationError, ProgramEffect};
    let mut engine = engine();
    let mut command = 1;
    let (maker, first) = create_token(&mut engine, &mut command);
    activate(&mut engine, &mut command, maker, 0);
    resolve(&mut engine, &mut command);
    let second = engine
        .creatures()
        .into_iter()
        .find(|object| *object != first)
        .expect("second token");
    let candidates = vec![second, maker, first];
    assert_eq!(
        selected_creations(&engine, ObjectReference::Live(maker), &candidates, 3),
        Ok(vec![ProgramEffect::Destroy {
            selection: DestroySelection::Objects(vec![
                ObjectReference::Live(second),
                ObjectReference::Live(first),
            ]),
            regeneration_allowed: true,
        }]),
    );
    let unrelated = object_in(&engine, Some(PlayerId(2)), ZoneKind::Hand, MAKER);
    assert_eq!(
        selected_creations(&engine, ObjectReference::Live(unrelated), &candidates, 3),
        Ok(vec![ProgramEffect::Destroy {
            selection: DestroySelection::Objects(Vec::new()),
            regeneration_allowed: true,
        }]),
    );
    assert_eq!(
        selected_creations(&engine, ObjectReference::Live(unrelated), &candidates, 2),
        Err(EvaluationError::SelectionBoundExceeded {
            actual: 3,
            maximum: 2
        }),
        "bound the scanned input even when the output would be empty",
    );
    assert!(matches!(
        selected_creations(
            &engine,
            ObjectReference::Live(maker),
            &[ObjectId::from_parts(u32::MAX, 1)],
            1
        ),
        Err(EvaluationError::MissingSelectorQuery(
            vizier_rules::SelectorKind::ObjectsInSetCreatedByObject
        )),
    ));
}

fn selected_creations(
    engine: &MagicEngine,
    creator: ObjectReference,
    candidates: &[ObjectId],
    maximum: u16,
) -> Result<Vec<super::super::evaluator::ProgramEffect>, super::super::evaluator::EvaluationError> {
    use super::super::evaluator::{RuntimeValue, evaluate};
    use vizier_rules::{
        ActionKind, Capability, Operation, Program, ProgramKind, Register, SelectorKind, ValueType,
    };
    let objects = Register::new(0, ValueType::ObjectSet);
    let source = Register::new(1, ValueType::Object);
    let selected = Register::new(2, ValueType::ObjectSet);
    let regenerate = Register::new(3, ValueType::Bool);
    let program = Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![objects, source],
        captures: Vec::new(),
        required_capabilities: std::collections::BTreeSet::from([
            Capability::CandidateSelection,
            Capability::CoreAction(ActionKind::DestroyObjects),
        ]),
        operations: vec![
            Operation::Select {
                out: selected,
                selector: SelectorKind::ObjectsInSetCreatedByObject,
                inputs: vec![objects, source],
                maximum,
            },
            Operation::ConstBool {
                out: regenerate,
                value: true,
            },
            Operation::ApplyAction {
                kind: ActionKind::DestroyObjects,
                inputs: vec![selected, regenerate],
                continuation_slot: None,
                item_bound: maximum,
            },
            Operation::Return,
        ],
    };
    evaluate(
        &engine.rules_query(),
        engine.pack.ruleset(),
        &program,
        vec![
            RuntimeValue::ObjectSet(
                candidates
                    .iter()
                    .copied()
                    .map(ObjectReference::Live)
                    .collect(),
            ),
            RuntimeValue::Object(creator),
        ],
    )
}

#[test]
fn permanent_selection_separates_payer_controller_creator_and_phasing() {
    use vizier_content_magic::{
        ResolutionObjectDefinition, ResolutionPermanentSelectionDefinition, TriggerPlayer,
    };
    let mut engine = engine();
    let initial = engine.state.clone();
    let mut command = 1;
    let (maker, token) = create_token(&mut engine, &mut command);
    activate(&mut engine, &mut command, maker, 0);
    let stack = *engine.stack_objects().last().expect("ability");
    let ObjectRole::StackAbility(mut ability) = engine
        .state
        .objects()
        .get(stack)
        .expect("stack")
        .role
        .clone()
    else {
        panic!("stack ability");
    };
    // Query a resolving ability controlled by a player other than the token's controller.
    // This context is a query input, not a mutation of the authoritative stack ability.
    ability.controller = PlayerId(2);
    let mut selection = ResolutionPermanentSelectionDefinition {
        card_types: Vec::new(),
        required_subtypes: Vec::new(),
        color: None,
        tapped: None,
        excluded_keywords: Vec::new(),
        controller: None,
        creator: Some(ResolutionObjectDefinition::Source),
        object: None,
    };
    let candidates = |engine: &MagicEngine, selection: &ResolutionPermanentSelectionDefinition| {
        super::super::resolution_permanent_selection::candidates(engine, &ability, selection)
            .expect("selection")
    };
    crate::state::profile::begin_transition_counts();
    let selected = candidates(&engine, &selection);
    let counts = crate::state::profile::finish_transition_counts();
    assert_eq!(selected, vec![token]);
    assert_eq!(
        counts.characteristic_lookups, 0,
        "provenance needs no characteristics"
    );
    selection.controller = Some(TriggerPlayer::AbilityController);
    assert!(candidates(&engine, &selection).is_empty());
    selection.controller = Some(TriggerPlayer::ActivePlayer);
    assert_eq!(candidates(&engine, &selection), vec![token]);
    selection.controller = None;
    selection.tapped = Some(true);
    assert!(candidates(&engine, &selection).is_empty());
    selection.tapped = None;
    selection.color = Some(vizier_content_magic::ManaColor::Blue);
    assert!(candidates(&engine, &selection).is_empty());
    selection.color = None;
    selection.creator = None;
    let all = candidates(&engine, &selection);
    assert!(all.contains(&maker) && all.contains(&token));
    selection.creator = Some(ResolutionObjectDefinition::Source);
    let mutations = crate::game::phasing::phase_out_mutations(&engine, &[token]).unwrap();
    let outcome = engine.commit(
        meta(&engine, PlayerId(1), command),
        crate::state::RulesSource::Rule(crate::state::RuleTag(702_026)),
        mutations,
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert!(candidates(&engine, &selection).is_empty());
    let restored =
        MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
            .expect("phased selection checkpoint");
    assert!(candidates(&restored, &selection).is_empty());
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

#[test]
fn token_owned_activation_survives_creator_loss_checkpoint_and_replay() {
    super::treasure_mana::a_treasure_tokens_own_ability_sacrifices_it_for_selected_mana();
    let mut engine = engine();
    let initial = engine.state.clone();
    let mut command = 1;
    let (maker, token) = create_token(&mut engine, &mut command);
    assert_eq!(
        super::super::object_provenance::created_by(
            engine.rules_query(),
            &ObjectReference::Live(token),
            &ObjectReference::Live(maker),
        ),
        Some(true),
    );
    assert_attachment_restriction(&engine, token);
    let ability = engine
        .effective_activated_ability_definition(token, 1)
        .expect("token activation");
    assert!(matches!(
        ability.owner,
        vizier_content_magic::AbilityOwner::Token(_)
    ));
    let activation = engine
        .available_mana_abilities(PlayerId(1))
        .into_iter()
        .find(|ability| ability.source == maker && ability.ability_ordinal == 1)
        .expect("sacrifice mana ability");
    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::ActivateManaAbility { activation },
    );
    assert!(
        engine.state.objects().get(maker).is_none(),
        "creator sacrificed for mana"
    );
    let substrate = &engine
        .state
        .objects()
        .get(token)
        .expect("token")
        .representation
        .card_like()
        .expect("card-like")
        .substrate;
    let crate::state::CardSubstrate::Token {
        created_by: ObjectReference::LastKnown(creator),
        ..
    } = substrate
    else {
        panic!("creator provenance must retain its retired incarnation")
    };
    assert_eq!(
        engine
            .state
            .last_known
            .get(*creator)
            .expect("creator LKI")
            .object
            .id,
        maker
    );
    let mut restored =
        MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
            .expect("token-owned checkpoint");
    let mut restored_command = command;
    let creator = ObjectReference::LastKnown(*creator);
    for (engine, command) in [
        (&mut engine, &mut command),
        (&mut restored, &mut restored_command),
    ] {
        assert_eq!(
            super::super::object_provenance::created_by(
                engine.rules_query(),
                &ObjectReference::Live(token),
                &creator,
            ),
            Some(true),
        );
        assert!(matches!(
            selected_creations(engine, creator.clone(), &[token], 1).as_deref(),
            Ok([super::super::evaluator::ProgramEffect::Destroy {
                selection: super::super::evaluator::DestroySelection::Objects(objects),
                ..
            }]) if objects == &[ObjectReference::Live(token)],
        ));
        let successor = object_in(engine, Some(PlayerId(1)), ZoneKind::Graveyard, MAKER);
        assert_eq!(
            super::super::object_provenance::created_by(
                engine.rules_query(),
                &ObjectReference::Live(token),
                &ObjectReference::Live(successor),
            ),
            Some(false),
            "the physical card's successor is not the creator",
        );
        assert_eq!(
            super::super::object_provenance::created_by(
                engine.rules_query(),
                &ObjectReference::Live(token),
                &ObjectReference::Live(maker),
            ),
            None,
            "a stale live reference must fail closed",
        );
        assert_eq!(
            super::super::object_provenance::created_by(engine.rules_query(), &creator, &creator,),
            Some(false),
            "a nontoken source has no token creator",
        );
        assert_attachment_restriction(engine, token);
        activate(engine, command, token, 1);
        let stack = *engine.stack_objects().last().expect("token stack ability");
        let ObjectRole::StackAbility(ability) =
            &engine.state.objects().get(stack).expect("stack").role
        else {
            panic!("stack ability")
        };
        assert_eq!(ability.source, ObjectReference::Live(token));
        resolve(engine, command);
        assert!(!engine.state.effects().is_empty(), "regeneration shield");
    }
    assert_eq!(engine.state, restored.state);
    assert_eq!(engine.batches(), restored.batches());
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

#[test]
fn copied_token_abilities_keep_their_definition_owner_and_use_the_copy_as_source() {
    crate::game::embalm_tests::exile_cost_and_copiable_exceptions_survive_resolution_and_checkpoint(
    );
    let mut engine = engine();
    let initial = engine.state.clone();
    let mut command = 1;
    let (_, token) = create_token(&mut engine, &mut command);
    let original = engine
        .current_characteristics(token)
        .expect("token characteristics");
    let clone = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, CLONE);
    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::CastSpell { object: clone },
    );
    pass(&mut engine, PlayerId(1), &mut command);
    let outcome = engine.submit(
        meta(&engine, PlayerId(2), command),
        MagicCommand::PassPriority,
    );
    let MagicOutcome::SuspendedObjectChoice(decision) = outcome else {
        panic!("copy choice: {outcome:?}")
    };
    committed(&engine.submit(
        meta(&engine, PlayerId(1), command),
        decision.choose(token).expect("token candidate"),
    ));
    command += 1;
    let clone = object_in(&engine, None, ZoneKind::Battlefield, CLONE);
    assert_attachment_restriction(&engine, clone);
    assert_eq!(
        engine
            .current_characteristics(clone)
            .expect("copied token characteristics"),
        original
    );
    activate(&mut engine, &mut command, clone, 1);
    let stack = *engine
        .stack_objects()
        .last()
        .expect("copied token activation");
    let ObjectRole::StackAbility(ability) = &engine.state.objects().get(stack).expect("stack").role
    else {
        panic!("stack ability")
    };
    assert_eq!(ability.source, ObjectReference::Live(clone));
    resolve(&mut engine, &mut command);
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

#[test]
fn simultaneous_token_and_creator_moves_preserve_retired_creator_identity() {
    use crate::state::{CardSubstrate, MagicEventKind, RegionPlacement, ZoneChangeRequest};
    for reversed in [false, true] {
        let mut engine = engine();
        let initial = engine.state.clone();
        let mut command = 1;
        let (maker, token) = create_token(&mut engine, &mut command);
        let objects = if reversed {
            [token, maker]
        } else {
            [maker, token]
        };
        let requests = objects.map(|object| {
            ZoneChangeRequest::move_to(
                object,
                engine.state.root_game,
                engine.location(ZoneKind::Hand, Some(PlayerId(1))),
                RegionPlacement::Top,
                ObjectRole::ZoneCard,
            )
        });
        let batch = engine.zone_batch(&requests).expect("simultaneous moves");
        let token_transition = batch
            .transitions
            .iter()
            .find(|transition| transition.old_object == token)
            .expect("token transition");
        let successor = token_transition.successors[0].object.id;
        let mut command_meta = meta(&engine, PlayerId(1), command);
        command_meta.origin = crate::CommandOrigin::System;
        committed(&engine.commit(
            command_meta,
            RulesSource::Rule(RuleTag(997)),
            vec![MagicEventKind::ZoneChanged(batch)],
        ));
        assert!(
            engine.state.objects().get(successor).is_none(),
            "token ceases outside the battlefield"
        );
        let retired = engine
            .state
            .last_known
            .iter()
            .find(|(_, last_known)| last_known.object.id == successor)
            .expect("retired token successor");
        let substrate = &retired
            .1
            .object
            .representation
            .card_like()
            .expect("card-like")
            .substrate;
        let CardSubstrate::Token {
            created_by: ObjectReference::LastKnown(creator),
            ..
        } = substrate
        else {
            panic!("no stale creator reference in successor")
        };
        assert_eq!(
            engine
                .state
                .last_known
                .get(*creator)
                .expect("creator")
                .object
                .id,
            maker
        );
        assert_eq!(
            MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
            engine.state
        );
    }
}
