//! Battlefield zone-change replacements, checked against their runtime
//! contracts.
use oracle_ir::counter::CounterKind as OracleCounter;
use oracle_ir_grammar::model::ir;
use vizier_rules::{CounterKind, Operation, Program, ProgramKind, RestrictionKind};

use super::{Lowered, Lowering, NodeAbility, NodeCapability, modification};
use crate::oracle_node::bindings::{EventAmount, Scope, SourceBinding};
use crate::oracle_node::{filter, mechanic_cast, vocabulary};

pub(super) fn lower(
    lowering: &mut Lowering,
    event: &ir::ReplacementEvent,
    body: &ir::Program,
) -> Lowered<NodeAbility> {
    if !lowering.battlefield_only() {
        return Err(lowering.refuse(
            "ReplacementEvent",
            event,
            NodeCapability::Engine("no replacement from outside the battlefield"),
        ));
    }
    let merged = dies_or_card_from_elsewhere(event);
    let event = merged.as_ref().unwrap_or(event);
    let ir::ReplacementEvent::ZoneChange { from, to, objects } = event else {
        return Err(lowering.refuse(
            "ReplacementEvent",
            event,
            NodeCapability::Engine("no zone change replacement of this event"),
        ));
    };
    let exiled = exile_then_reflexive(body);
    let (destination, rest) = if let Some(follow) = &exiled {
        (&ir::Destination::Exile, std::slice::from_ref(follow))
    } else {
        let Some((instruction, rest)) = body.instructions.split_first() else {
            return Err(lowering.refuse(
                "Program",
                body,
                NodeCapability::Engine("no body run as a zone change is replaced"),
            ));
        };
        let Some(ir::EventChange::SetDestination(destination)) = modification(instruction) else {
            return Err(lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Engine("no zone change replacement but a new destination"),
            ));
        };
        (destination, rest)
    };
    let operands = super::gaps::event(event);
    let from_battlefield = match from {
        None => false,
        Some(ir::EventZone::Battlefield) => true,
        Some(_) => return Err(lowering.refuse("ReplacementEvent", event, operands)),
    };
    if !matches!(to, ir::EventZone::Graveyard) {
        return Err(lowering.refuse("ReplacementEvent", event, operands));
    }
    // "... with three egg counters on it" is part of the new destination.
    let (counted, rest) = match rest.split_first() {
        Some((first, others))
            if matches!(destination, ir::Destination::Exile)
                && let Some(counted) = exile_counters(first) =>
        {
            (Some(counted), others)
        }
        Some(_) | None => (None, rest),
    };
    let program = if matches!(destination, ir::Destination::Exile) {
        let counters = counted
            .map(|(kind, count)| vocabulary::counter_kind(lowering, kind).map(|kind| (kind, count)))
            .transpose()?;
        lowering.field("objects", |lowering| {
            graveyard_exile(lowering, from_battlefield, objects, counters)
        })?
    } else if from_battlefield && matches!(destination, ir::Destination::OwnersHand) {
        let subject = lowering.field("objects", |lowering| {
            filter::zone_replacement_subject(lowering, objects)
        })?;
        if !matches!(
            subject,
            filter::ZoneReplacementSubject::ControlledEnchantedCreatures
        ) {
            return Err(lowering.refuse("ReplacementEvent", event, operands));
        }
        mechanic_cast::restriction(RestrictionKind::EnchantedCreatureWouldDieReturnToHand, &[])
    } else if from_battlefield
        && matches!(objects, ir::ObjectFilter::SameObject(ir::ObjectRef::Source))
        && let Some(bottom) = library_end(destination)
    {
        mechanic_cast::restriction(RestrictionKind::DyingSourceToLibrary, &[i64::from(bottom)])
    } else {
        return Err(lowering.refuse("ReplacementEvent", event, operands));
    };
    if crate::decode_static_restriction(&program).is_err() {
        return Err(lowering.refuse(
            "ReplacementEvent",
            event,
            NodeCapability::Engine("no stored zone change replacement for this move"),
        ));
    }
    let event_body = if rest.is_empty() {
        None
    } else {
        // Only a move to exile from the battlefield is committed by a step
        // that queues the body.
        if !from_battlefield || !matches!(destination, ir::Destination::Exile) {
            return Err(lowering.refuse(
                "Program",
                body,
                NodeCapability::Engine("no body run as a zone change is replaced"),
            ));
        }
        Some(Box::new(super::event_body::lower_with_reflexive(
            lowering,
            rest,
            EventAmount::Unavailable,
        )?))
    };
    Ok(NodeAbility::Static(super::super::NodeStatic {
        contribution: None,
        effects: Vec::new(),
        zones: None,
        program,
        grant: None,
        additional_costs: Vec::new(),
        event_body,
    }))
}

/// "Exile it with a counter on it": the counters of the replaced move, as a
/// change of that move or as the instruction that puts them on the exiled
/// card (rule 122.6). The count is a fixed number.
fn exile_counters(instruction: &ir::Instruction) -> Option<(&OracleCounter, u8)> {
    let (kind, amount) =
        if let Some(ir::EventChange::AddCounters { kind, amount }) = modification(instruction) {
            (kind, amount)
        } else if let ir::Instruction::Effect {
            operation: ir::Operation::PutCounters { placements },
            ..
        } = instruction
            && let [placement] = placements.as_slice()
            && placement.selection.is_none()
            && let ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Query {
                objects,
                index: 0,
            })) = &placement.recipients
            && let ir::ObjectSet::InZone {
                objects,
                zone: ir::EventZone::Exile,
            } = objects.as_ref()
            && matches!(
                objects.as_ref(),
                ir::ObjectSet::One(ir::ObjectRef::EventDestination)
            )
        {
            (&placement.kind, &placement.amount)
        } else {
            return None;
        };
    let ir::Expr::Constant(count) = amount else {
        return None;
    };
    let count = u8::try_from(*count).ok().filter(|count| *count > 0)?;
    Some((kind, count))
}

/// "If a nontoken creature would die or a creature card not on the
/// battlefield would be put into a graveyard". Both halves are the one rule
/// for such a card from anywhere: a permanent that dies is read with its
/// characteristics on the battlefield, so a card that is not a creature there
/// is in neither half (rules 700.4 and 614.12).
pub(super) fn dies_or_card_from_elsewhere(
    event: &ir::ReplacementEvent,
) -> Option<ir::ReplacementEvent> {
    let ir::ReplacementEvent::Either(alternatives) = event else {
        return None;
    };
    let [
        ir::ReplacementEvent::ZoneChange {
            from: Some(ir::EventZone::Battlefield),
            to: ir::EventZone::Graveyard,
            objects: ir::ObjectFilter::AllOf(dying),
        },
        ir::ReplacementEvent::ZoneChange {
            from: None,
            to: ir::EventZone::Graveyard,
            objects: ir::ObjectFilter::AllOf(elsewhere),
        },
    ] = alternatives.as_slice()
    else {
        return None;
    };
    let nontoken = |part: &ir::ObjectFilter| matches!(part, ir::ObjectFilter::Not(inner) if matches!(inner.as_ref(), ir::ObjectFilter::Token));
    let off_battlefield = |part: &ir::ObjectFilter| {
        matches!(part, ir::ObjectFilter::Not(inner) if matches!(
            inner.as_ref(),
            ir::ObjectFilter::InZone(ir::ZoneScope::Shared(ir::EventZone::Battlefield))
        ))
    };
    let is_card = |part: &ir::ObjectFilter| matches!(part, ir::ObjectFilter::IsCard);
    if !dying.iter().any(nontoken)
        || !elsewhere.iter().any(off_battlefield)
        || !elsewhere.iter().any(is_card)
    {
        return None;
    }
    let mut shared = dying
        .iter()
        .filter(|part| !nontoken(part))
        .cloned()
        .collect::<Vec<_>>();
    // A filter has no equality, so the halves are compared as they print.
    let printed = |part: &ir::ObjectFilter| format!("{part:?}");
    let mut first = shared.iter().map(printed).collect::<Vec<_>>();
    let mut second = elsewhere
        .iter()
        .filter(|part| !off_battlefield(part) && !is_card(part))
        .map(printed)
        .collect::<Vec<_>>();
    first.sort();
    second.sort();
    if first != second {
        return None;
    }
    shared.push(ir::ObjectFilter::IsCard);
    Some(ir::ReplacementEvent::ZoneChange {
        from: None,
        to: ir::EventZone::Graveyard,
        objects: ir::ObjectFilter::AllOf(shared),
    })
}

/// "... exile it instead. When you do, ...": the move to exile is the new
/// destination, and the reflexive trigger follows each replaced move (rule
/// 603.12). The result is that trigger without the receipt of the move.
fn exile_then_reflexive(body: &ir::Program) -> Option<ir::Instruction> {
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::Move {
                    objects: ir::ObjectSet::One(ir::ObjectRef::EventSubject),
                    destination:
                        ir::MovementDestination::Exile {
                            visibility: ir::ExileVisibility::FaceUp,
                            arrival,
                        },
                    qualifiers,
                },
            result: moved,
        },
        ir::Instruction::Effect {
            operation:
                ir::Operation::ReflexiveTrigger {
                    performed: Some(performed),
                    condition: None,
                    announcement,
                    body: follow,
                },
            result,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    (performed.0 == moved.0
        && qualifiers.is_empty()
        && arrival.counters.is_empty()
        && arrival.states.is_empty())
    .then(|| ir::Instruction::Effect {
        operation: ir::Operation::ReflexiveTrigger {
            performed: None,
            condition: None,
            announcement: announcement.clone(),
            body: follow.clone(),
        },
        result: ir::ResultId(result.0),
    })
}

/// Whether the destination is the bottom of the owner's library. `None` is a
/// destination that is not one fixed end of it: a shuffle and a random order
/// need a step that a zone move does not have.
fn library_end(destination: &ir::Destination) -> Option<bool> {
    match destination {
        ir::Destination::OwnersLibraryTop => Some(false),
        ir::Destination::OwnersLibraryBottom => Some(true),
        ir::Destination::OwnersHand
        | ir::Destination::OwnersGraveyard
        | ir::Destination::Exile
        | ir::Destination::Battlefield(_)
        | ir::Destination::OwnersBattlefield
        | ir::Destination::OwnersLibraryShuffled
        | ir::Destination::OwnersLibraryFromTop(_)
        | ir::Destination::OwnersLibraryBottomRandom
        | ir::Destination::OwnersLibraryTopOrBottom
        | ir::Destination::Hand(_)
        | ir::Destination::CommandZone
        | ir::Destination::Ante
        | ir::Destination::OwnersPlanarDeck(_) => None,
    }
}

/// The program that exiles each described object instead. "A card" is a fact
/// of the object's representation, so it is an operand of the rule and the
/// rest of the filter is its predicate.
/// "A card or token" is every object that can stay in a graveyard. A copy of
/// a spell ceases to exist there (rule 704.5e).
fn card_or_token(part: &ir::ObjectFilter) -> bool {
    matches!(
        part,
        ir::ObjectFilter::AnyOf(alternatives)
            if matches!(
                alternatives.as_slice(),
                [ir::ObjectFilter::IsCard, ir::ObjectFilter::Token]
                    | [ir::ObjectFilter::Token, ir::ObjectFilter::IsCard]
            )
    )
}

fn graveyard_exile(
    lowering: &mut Lowering,
    from_battlefield: bool,
    objects: &ir::ObjectFilter,
    counters: Option<(CounterKind, u8)>,
) -> Lowered<Program> {
    let parts = if let ir::ObjectFilter::AllOf(parts) = objects {
        parts.as_slice()
    } else {
        std::slice::from_ref(objects)
    };
    let cards_only = parts
        .iter()
        .any(|part| matches!(part, ir::ObjectFilter::IsCard));
    let rest = parts
        .iter()
        .filter(|part| !matches!(part, ir::ObjectFilter::IsCard) && !card_or_token(part))
        .cloned()
        .collect::<Vec<_>>();
    let described = if rest.is_empty() {
        ir::ObjectFilter::Any
    } else {
        ir::ObjectFilter::AllOf(rest)
    };
    let mut scope = Scope::default();
    scope.bindings.source = SourceBinding::Available;
    let (lowered, host) =
        filter::lower_graveyard_exile(lowering, &mut scope, &described, from_battlefield)?;
    let bound = lowered.inputs.iter().all(|input| match input {
        filter::Input::Source | filter::Input::Controller => true,
        filter::Input::Subtype(name) => !vizier_content_magic::is_land_subtype(name),
        filter::Input::Register(register) => Some(*register) == host,
        filter::Input::ChosenX
        | filter::Input::Counted(_)
        | filter::Input::SourceSuccessor
        | filter::Input::EventAmount
        | filter::Input::EventSuccessor
        | filter::Input::DefendingPlayer
        | filter::Input::ActivePlayer
        | filter::Input::EventObject(_)
        | filter::Input::ControllerGraveyardSize
        | filter::Input::EventPlayer => false,
    });
    // A rule that names this object from anywhere is a rule of every zone,
    // which a battlefield rule does not claim. A subject from anywhere that
    // says no "card" is every object of its description: a permanent, a
    // spell or a card (rule 109.2).
    let names_source = lowered.inputs.contains(&filter::Input::Source);
    if !bound || lowered.zone.is_some() || (!from_battlefield && names_source) {
        return Err(lowering.refuse(
            "ObjectFilter",
            objects,
            NodeCapability::Engine("no zone change replacement for this subject"),
        ));
    }
    let inputs = filter::registers(lowering, &mut scope, lowered.inputs)?;
    scope.emitter.push(Operation::EmitGraveyardExile {
        predicate: lowered.predicate,
        inputs,
        cards_only,
        from_battlefield,
        counters,
    });
    Ok(scope.emitter.finish(ProgramKind::ContinuousContribution))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oracle_node::{CompilePath, context::Lowering, tests::probe_source};
    use vizier_content_magic::StaticRestriction;

    // The grammar represents prior damage as a turn history condition.
    fn attached_damage_filter() -> serde_json::Value {
        serde_json::json!({"kind":"AllOf","args":[
            {"kind":"CardType","args":"Creature"},
            {"kind":"Condition","args":{"kind":"Compare","args":{
                "left":{"kind":"EventHistory","args":{
                    "event":{"Damage":{
                        "grouping":"SourceRecipient","kind":"Any",
                        "recipients":{"Objects":{"kind":"SameObject","args":{"kind":"Candidate"}}},
                        "source_kind":"Permanent",
                        "sources":{"kind":"SameObject","args":{"kind":"AttachedTo","args":{"kind":"Source"}}},
                        "subject":"Recipient"}},
                    "measure":"Occurrences","window":"ThisTurn"}},
                "test":{"kind":"Compare","args":{"comparison":"GreaterOrEqual","value":{"kind":"Constant","args":1}}}
            }}}
        ]})
    }

    #[test]
    fn graveyard_exile_reads_current_attachment_for_damage_participation() {
        use vizier_rules::{ObjectPredicate, QueryKind, ValueType};

        let objects: ir::ObjectFilter = serde_json::from_value(attached_damage_filter()).unwrap();
        let program = graveyard_exile(&mut Lowering::default(), true, &objects, None).unwrap();
        let [source] = program.parameters.as_slice() else {
            panic!("the replacement binds its source");
        };
        assert_eq!(source.value_type, ValueType::Object);
        let [
            Operation::Query {
                out: host,
                kind: QueryKind::AttachedObject,
                inputs: query_inputs,
            },
            Operation::EmitGraveyardExile {
                predicate: Some(ObjectPredicate::All(parts)),
                inputs,
                cards_only,
                from_battlefield,
                counters,
            },
            Operation::Return,
        ] = program.operations.as_slice()
        else {
            panic!("expected the attachment query and graveyard replacement: {program:?}");
        };
        assert_eq!(query_inputs, &vec![*source]);
        assert_eq!(host.value_type, ValueType::Object);
        assert_eq!(inputs, &vec![*host]);
        assert!(
            parts
                .iter()
                .any(|part| matches!(part, ObjectPredicate::CardTypes(_)))
        );
        assert!(
            parts
                .iter()
                .any(|part| matches!(part, ObjectPredicate::DamagedThisTurnBy(0)))
        );
        assert_eq!(parts.len(), 2);
        assert!(!cards_only && *from_battlefield && counters.is_none());
    }

    #[test]
    fn graveyard_exile_without_attachment_keeps_existing_program() {
        let objects: ir::ObjectFilter = serde_json::from_value(serde_json::json!({
            "kind":"AllOf","args":[
                {"kind":"AnyOf","args":[
                    {"kind":"CardType","args":"Instant"},
                    {"kind":"CardType","args":"Sorcery"}
                ]},
                {"kind":"IsCard"}
            ]
        }))
        .unwrap();
        let program = graveyard_exile(&mut Lowering::default(), false, &objects, None).unwrap();
        assert_eq!(program, crate::compiler_graveyard_exile::spell_cards());
        let mut unexpected = program;
        unexpected
            .required_capabilities
            .insert(vizier_rules::Capability::StateQuery);
        assert!(crate::decode_static_restriction(&unexpected).is_err());
    }

    #[test]
    fn graveyard_exile_refuses_other_attachment_damage_readings() {
        for edit in 0..8 {
            let mut value = attached_damage_filter();
            let condition = &mut value["args"][1]["args"];
            let event = &mut condition["args"]["left"]["args"]["event"]["Damage"];
            match edit {
                0 => event["source_kind"] = "Any".into(),
                1 => event["sources"]["args"]["args"] = serde_json::json!({"kind":"Candidate"}),
                2 => event["sources"]["args"]["kind"] = "AttachedToCurrentOrLastKnown".into(),
                3 => event["subject"] = "Source".into(),
                4 => condition["args"]["left"]["args"]["window"] = "ThisGame".into(),
                5 => condition["args"]["test"]["args"]["comparison"] = "Equal".into(),
                6 => {
                    let original = condition.clone();
                    *condition = serde_json::json!({"kind":"Not","args":original});
                }
                7 => {}
                _ => unreachable!(),
            }
            let objects: ir::ObjectFilter = serde_json::from_value(value).unwrap();
            let result = graveyard_exile(&mut Lowering::default(), edit != 7, &objects, None);
            assert!(result.is_err(), "edit {edit}: {result:?}");
        }
    }

    #[test]
    fn graveyard_exile_attachment_is_admitted_as_a_stored_input() {
        let ability: ir::Ability = serde_json::from_value(serde_json::json!({
            "kind":"Replacement","args":{
                "active":"Battlefield",
                "event":{"ZoneChange":{"from":"Battlefield","to":"Graveyard","objects":attached_damage_filter()}},
                "body":{"instructions":[{"kind":"Effect","args":{
                    "operation":{"kind":"ModifyEvent","args":{"change":{"SetDestination":"Exile"}}},
                    "result":u32::MAX
                }}]}
            }
        })).unwrap();
        let NodeAbility::Static(ability) =
            super::super::lower_replacement(&mut Lowering::default(), &ability).unwrap()
        else {
            panic!("expected a static replacement");
        };
        let StaticRestriction::GraveyardExile(rule) =
            crate::decode_static_restriction(&ability.program).unwrap()
        else {
            panic!("expected a graveyard replacement");
        };
        assert_eq!(
            rule.inputs,
            vec![vizier_content_magic::GraveyardExileInput::AttachedObject]
        );
        assert!(rule.from_battlefield);

        let mut program = ability.program;
        program.required_capabilities.clear();
        assert!(crate::decode_static_restriction(&program).is_err());
        program.required_capabilities = [
            vizier_rules::Capability::StateQuery,
            vizier_rules::Capability::CandidateSelection,
        ]
        .into();
        assert!(crate::decode_static_restriction(&program).is_err());
    }

    #[test]
    fn battlefield_zone_replacement_normal_program_and_metadata() {
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        for (type_line, text, expected) in [
            (
                "Creature — Dryad Soldier",
                "If an instant or sorcery card would be put into a graveyard from anywhere, exile it instead.",
                crate::decode_static_restriction(&crate::compiler_graveyard_exile::spell_cards())
                    .unwrap(),
            ),
            (
                "Enchantment — Aura",
                "Enchant creature\nCreatures you control that are enchanted get +1/+1.\nIf a creature you control that's enchanted would die, return it to its owner's hand instead.",
                StaticRestriction::EnchantedCreatureWouldDieReturnToHand,
            ),
        ] {
            let mut source = probe_source(type_line, text);
            if type_line.contains("Creature") {
                source.power = Some("2".into());
                source.toughness = Some("1".into());
            }
            if type_line.contains("Aura") {
                source.keywords = vec!["Enchant".into()];
            }
            let (path, result) = compiler.compile_with_path(&source, &rules);
            assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
            let result_card = result.unwrap();
            let ability = result_card
                .abilities
                .iter()
                .find(|ability| {
                    crate::decode_static_restriction(&ability.program)
                        .is_ok_and(|found| same_kind(&found, &expected))
                })
                .unwrap();
            assert!(ability.display.is_some());
            let legacy = compiler.compile(&source, &rules).unwrap();
            assert!(legacy.abilities.iter().any(|ability| {
                crate::decode_static_restriction(&ability.program)
                    .is_ok_and(|found| same_kind(&found, &expected))
            }));
            let linked =
                crate::ruleset_for_cards(&rules, std::slice::from_ref(&result_card)).unwrap();
            let catalog = crate::build_catalog(vec![result_card], &linked).unwrap();
            vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        }
    }

    #[test]
    fn battlefield_zone_replacement_refuses_changed_operands() {
        let base = serde_json::json!({"kind":"Replacement","args":{
            "active":"Battlefield", "event":{"ZoneChange":{"from":null,"to":"Graveyard","objects":{"kind":"AllOf","args":[
                {"kind":"AnyOf","args":[{"kind":"CardType","args":"Instant"},{"kind":"CardType","args":"Sorcery"}]},
                {"kind":"OwnedBy","args":{"kind":"All"}},{"kind":"IsCard"}]} }},
            "body":{"instructions":[{"kind":"Effect","args":{"operation":{"kind":"ModifyEvent","args":{"change":{"SetDestination":"Exile"}}},"result":u32::MAX}}]}}});
        for edit in 0..5 {
            let mut value = base.clone();
            // A subject that says no "card" is every object of its
            // description (rule 109.2).
            if edit == 1 {
                value["args"]["event"]["ZoneChange"]["objects"]["args"]
                    .as_array_mut()
                    .unwrap()
                    .pop();
            }
            if edit == 2 {
                value["args"]["event"]["ZoneChange"]["to"] = "Exile".into();
            }
            if edit == 3 {
                value["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["change"]["SetDestination"] =
                    "OwnersHand".into();
            }
            if edit == 4 {
                value["args"]["event"]["ZoneChange"]["objects"]["args"]
                    .as_array_mut()
                    .unwrap()
                    .push(serde_json::json!({"kind":"State","args":"Goaded"}));
            }
            let ability: ir::Ability = serde_json::from_value(value).unwrap();
            let result = super::super::lower_replacement(&mut Lowering::default(), &ability);
            assert_eq!(result.is_ok(), edit <= 1, "edit {edit}");
        }
    }

    /// The same rule: the node compiler and the legacy compiler can order the
    /// card types of a predicate in different ways.
    fn same_kind(found: &StaticRestriction, expected: &StaticRestriction) -> bool {
        match (found, expected) {
            (StaticRestriction::GraveyardExile(found), StaticRestriction::GraveyardExile(rule)) => {
                found.cards_only == rule.cards_only
                    && found.from_battlefield == rule.from_battlefield
            }
            _ => found == expected,
        }
    }
    #[test]
    fn enchanted_subject_preserves_controller_relation_and_exclusions() {
        let base = serde_json::json!({"kind":"Replacement","args":{
            "active":"Battlefield","event":{"ZoneChange":{"from":"Battlefield","to":"Graveyard","objects":{"kind":"AllOf","args":[
                {"kind":"CardType","args":"Creature"},{"kind":"State","args":"Enchanted"},
                {"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"AbilityController"}}}]} }},
            "body":{"instructions":[{"kind":"Effect","args":{"operation":{"kind":"ModifyEvent","args":{"change":{"SetDestination":"OwnersHand"}}},"result":u32::MAX}}]}}});
        for edit in 0..6 {
            let mut value = base.clone();
            if edit == 1 {
                value["args"]["event"]["ZoneChange"]["objects"]["args"][2]["args"] =
                    serde_json::json!({"kind":"All"});
            }
            if edit == 2 {
                value["args"]["event"]["ZoneChange"]["objects"]["args"]
                    .as_array_mut()
                    .unwrap()
                    .remove(1);
            }
            if edit == 3 {
                value["args"]["event"]["ZoneChange"]["objects"]["args"]
                    .as_array_mut()
                    .unwrap()
                    .push(serde_json::json!({"kind":"Not","args":{"kind":"Token"}}));
            }
            if edit == 4 {
                value["args"]["event"]["ZoneChange"]["from"] = serde_json::Value::Null;
            }
            if edit == 5 {
                value["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["change"]["SetDestination"] =
                    "Exile".into();
            }
            let ability: ir::Ability = serde_json::from_value(value).unwrap();
            let result = super::super::lower_replacement(&mut Lowering::default(), &ability);
            assert_eq!(result.is_ok(), edit == 0, "edit {edit}");
        }
    }
}
