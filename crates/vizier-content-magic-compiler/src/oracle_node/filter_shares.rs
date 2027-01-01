//! "Shares ... with": the candidate has a value of a quality in common with
//! one object or with the objects of a set (rules 105.2, 201.2a and 205).
//!
//! One object is an input of the predicate. A set is one input too: the
//! program computes it before the selection, and the engine reads its values
//! once for all candidates.

use oracle_ir_grammar::model::ir;
use vizier_content_magic::RegionCardType;
use vizier_rules::{ObjectPredicate, ObjectQuality, PresentSet, SharedQuality, SharedWith};

use super::{Input, Inputs};
use crate::oracle_node::bindings::Scope;
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability};
use crate::oracle_node::{attachment, objects, vocabulary};

/// A set is computed before the selection, so only a program can name it.
pub(super) const SET_AT_ANNOUNCEMENT: &str = "comparison with a set of an announcement or a rule";

/// The quality that a distinct property names, or what the engine cannot
/// compare.
pub(super) fn quality(
    lowering: &mut Lowering,
    property: &ir::DistinctProperty,
) -> Lowered<SharedQuality> {
    use ir::DistinctProperty as P;
    Ok(SharedQuality::Of(match property {
        P::Names => ObjectQuality::Name,
        P::CardTypes => ObjectQuality::CardType,
        P::CreatureTypes => ObjectQuality::CreatureType,
        P::Colors => ObjectQuality::Color,
        P::CounterTypes => ObjectQuality::CounterKind,
        // Rule 110.4.
        P::PermanentTypes => {
            return Ok(SharedQuality::CardTypeAmong(RegionCardType::PERMANENT_MASK));
        }
        P::Powers | P::Toughness | P::ManaValues => {
            return Err(lowering.refuse(
                "DistinctProperty",
                property,
                NodeCapability::Engine("shared number"),
            ));
        }
        P::BasicLandTypes | P::LandTypes => {
            return Err(lowering.refuse(
                "DistinctProperty",
                property,
                NodeCapability::Engine("shared land type"),
            ));
        }
        P::Owners | P::Controllers => {
            return Err(lowering.refuse(
                "DistinctProperty",
                property,
                NodeCapability::Engine("shared player"),
            ));
        }
        P::PlaneswalkerTypes | P::ManaCosts | P::ColorPairs | P::UnlockedDoorNames => {
            return Err(lowering.refuse(
                "DistinctProperty",
                property,
                NodeCapability::Engine("shared planeswalker type, mana cost, color pair or door"),
            ));
        }
    }))
}

/// "Shares an artifact, creature, or land type with": the card types that the
/// words name.
pub(super) fn card_types(
    lowering: &mut Lowering,
    filter: &ir::ObjectFilter,
    types: &[oracle_ir_grammar::model::mtg_types::CardType],
) -> Lowered<SharedQuality> {
    let mut mask = 0;
    for card_type in types {
        mask |= vocabulary::card_type(card_type)
            .ok_or_else(|| {
                lowering.refuse(
                    "CardType",
                    card_type,
                    NodeCapability::Engine("a card type without a runtime type bit"),
                )
            })?
            .runtime_bit();
    }
    if mask == 0 {
        return Err(lowering.refuse(
            "ObjectFilter",
            filter,
            NodeCapability::Engine("a shared quality that names no card type"),
        ));
    }
    Ok(SharedQuality::CardTypeAmong(mask))
}

/// Compare one property with that of an object. A mana value is one number:
/// sharing it is being equal to it (rule 202.3).
pub(super) fn property_of(
    lowering: &mut Lowering,
    scope: &mut Scope,
    inputs: &mut Inputs,
    filter: &ir::ObjectFilter,
    property: &ir::DistinctProperty,
    object: &ir::ObjectRef,
) -> Lowered<ObjectPredicate> {
    if matches!(property, ir::DistinctProperty::ManaValues) {
        let test = ir::NumberTest::Compare {
            comparison: ir::Comparison::Equal,
            value: ir::Expr::ObjectProperty {
                object: object.clone(),
                property: ir::Property::ManaValue,
                information: ir::Information::CurrentOrLastKnown,
            },
        };
        return super::property_test(lowering, scope, inputs, &ir::Property::ManaValue, &test);
    }
    let quality = quality(lowering, property)?;
    one(lowering, scope, inputs, filter, quality, object)
}

/// Compare with one object. The program that performs the predicate reads it
/// as the instruction runs; a target can read only its own source.
pub(super) fn one(
    lowering: &mut Lowering,
    scope: &mut Scope,
    inputs: &mut Inputs,
    filter: &ir::ObjectFilter,
    quality: SharedQuality,
    object: &ir::ObjectRef,
) -> Lowered<ObjectPredicate> {
    // A rule holds no computed set. "The exiled card" is a card on the
    // record of the source (rule 607.2a), which the test reads itself.
    if let ir::ObjectRef::Query { objects, index: 0 } = object
        && inputs.reads.source
        && !inputs.reads.computed
        && objects::cards_exiled_with_source(objects)
    {
        return Ok(shares_with_exiled(inputs, quality));
    }
    // A static selector holds no computed host register. Its source is an
    // input, and the only battlefield object with that source attached is the
    // host. If the source is unattached the present set has no member.
    if !inputs.reads.computed
        && inputs.reads.source
        && let ir::ObjectRef::AttachedTo(host) = object
        && matches!(host.as_ref(), ir::ObjectRef::Source)
    {
        let source = inputs.index(Input::Source);
        return Ok(ObjectPredicate::SharesWithPresent {
            quality,
            with: SharedWith::AnyOf,
            set: PresentSet::Battlefield,
            member: Box::new(ObjectPredicate::HasAttached(Box::new(
                ObjectPredicate::SameObject(source),
            ))),
        });
    }
    let reads_host = inputs.reads.computed || (scope.static_value && inputs.reads.source);
    let input = if let ir::ObjectRef::AttachedTo(host) = object
        && reads_host
    {
        // An unattached source leaves the register invalid and the whole
        // selection empty, so no disjunction and no negation may enclose it.
        if !inputs.conjunctive {
            return Err(lowering.refuse(
                "ObjectFilter",
                filter,
                NodeCapability::Engine("no comparison with a host that may be absent"),
            ));
        }
        let register = attachment::attached_host_object(lowering, scope, object, host)?;
        scope.reads_attached_value = true;
        Input::Register(register)
    } else if inputs.reads.computed
        && let Some(card) = super::super::payment_input::compared_hand_card(scope, object)
    {
        Input::Register(card)
    } else if inputs.reads.computed
        || (inputs.reads.source && matches!(object, ir::ObjectRef::Source))
    {
        super::object_input(lowering, scope, inputs.reads.computed, object)?
    } else {
        return Err(lowering.refuse(
            "ObjectFilter",
            filter,
            NodeCapability::Engine("comparison with an object of an announcement or a rule"),
        ));
    };
    Ok(ObjectPredicate::Shares {
        quality,
        with: SharedWith::Object,
        input: inputs.index(input),
    })
}

/// Compare with the objects of a set. Only the program that performs the
/// predicate can compute the set first.
pub(super) fn set(
    lowering: &mut Lowering,
    scope: &mut Scope,
    inputs: &mut Inputs,
    filter: &ir::ObjectFilter,
    (quality, with): (SharedQuality, SharedWith),
    others: &ir::ObjectSet,
) -> Lowered<ObjectPredicate> {
    // A set of one object is that object, which needs no computed set.
    // "Another of" it also leaves the object itself out.
    if let ir::ObjectSet::One(object) = others
        && matches!(with, SharedWith::AnyOf | SharedWith::AnotherOf)
    {
        let shared = one(lowering, scope, inputs, filter, quality, object)?;
        if with == SharedWith::AnotherOf
            && let ObjectPredicate::Shares { input, .. } = shared
        {
            return Ok(ObjectPredicate::All(vec![
                ObjectPredicate::Not(Box::new(ObjectPredicate::SameObject(input))),
                shared,
            ]));
        }
        return Ok(shared);
    }
    if !inputs.reads.computed
        && inputs.reads.source
        && with == SharedWith::AnyOf
        && objects::cards_exiled_with_source(others)
    {
        return Ok(shares_with_exiled(inputs, quality));
    }
    if !inputs.reads.computed {
        let compared = (quality, with);
        return super::present::shared(lowering, scope, inputs, filter, compared, others);
    }
    let others = lowering.field("set", |lowering| {
        objects::counted_set(lowering, scope, others)
    })?;
    Ok(ObjectPredicate::Shares {
        quality,
        with,
        input: inputs.index(Input::Register(others)),
    })
}

fn shares_with_exiled(inputs: &mut Inputs, quality: SharedQuality) -> ObjectPredicate {
    ObjectPredicate::SharesWithExiled {
        quality,
        input: inputs.index(Input::Source),
    }
}

/// "Shares a creature type with any of" a set. The words that name the
/// objects a cost used can mean each of them, which this atom does not ask.
pub(super) fn any_of(
    lowering: &mut Lowering,
    scope: &mut Scope,
    inputs: &mut Inputs,
    filter: &ir::ObjectFilter,
    quality: SharedQuality,
    others: &ir::ObjectSet,
) -> Lowered<ObjectPredicate> {
    if matches!(others, ir::ObjectSet::CostObjects { .. }) {
        return Err(lowering.refuse(
            "ObjectFilter",
            filter,
            NodeCapability::Engine("no comparison with each object that a cost used"),
        ));
    }
    set(
        lowering,
        scope,
        inputs,
        filter,
        (quality, SharedWith::AnyOf),
        others,
    )
}

/// "Is a Crab, Kraken or Whale": one subtype atom for each listed type. A
/// changeling has them all (rule 702.73a).
pub(super) fn any_creature_type(
    lowering: &mut Lowering,
    inputs: &mut Inputs,
    filter: &ir::ObjectFilter,
    allowed: &[oracle_ir_grammar::model::mtg_types::CreatureType],
) -> Lowered<ObjectPredicate> {
    let mut members = Vec::with_capacity(allowed.len());
    for kind in allowed {
        let name = serde_json::to_value(kind)
            .ok()
            .and_then(|value| {
                value
                    .as_str()
                    .and_then(vocabulary::registered_creature_type)
            })
            .ok_or_else(|| {
                lowering.refuse(
                    "ObjectFilter",
                    filter,
                    NodeCapability::Engine("a creature type outside the subtype registry"),
                )
            })?;
        members.push(ObjectPredicate::Subtype(
            inputs.index(Input::Subtype(name.to_owned())),
        ));
    }
    match members.len() {
        0 => Err(lowering.refuse(
            "ObjectFilter",
            filter,
            NodeCapability::Engine("a selection that matches no object"),
        )),
        1 => Ok(members.remove(0)),
        _ => Ok(ObjectPredicate::Any(members)),
    }
}

/// "Of the most prevalent creature type in your library": a creature type that
/// the most cards of that library have. Each type with that count qualifies.
pub(super) fn most_common_in_library(
    lowering: &mut Lowering,
    scope: &mut Scope,
    inputs: &mut Inputs,
    filter: &ir::ObjectFilter,
    player: &ir::PlayerRef,
) -> Lowered<ObjectPredicate> {
    let library = ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Players {
            zone: ir::EventZone::Library,
            players: ir::PlayerSet::One(player.clone()),
        },
        kind: ir::ObjectKind::Card,
        filter: ir::ObjectFilter::Any,
    };
    let compared = (
        SharedQuality::Of(ObjectQuality::CreatureType),
        SharedWith::MostCommonOf,
    );
    set(lowering, scope, inputs, filter, compared, &library)
}

#[cfg(test)]
mod equipped_host_tests {
    use super::*;
    use crate::oracle_node::filter::{self, Reads};

    #[test]
    fn static_sharing_reads_only_the_permanent_attached_to_source() {
        for (property, expected) in [
            ("Colors", ObjectQuality::Color),
            ("CreatureTypes", ObjectQuality::CreatureType),
        ] {
            let filter: ir::ObjectFilter = serde_json::from_value(serde_json::json!({
                "kind": "Shares", "args": { "property": property,
                    "with": {"kind":"AttachedTo", "args":{"kind":"Source"}} }
            }))
            .unwrap();
            let lowered = filter::lower_target_reading(
                &mut Lowering::default(),
                &mut Scope::default(),
                Reads {
                    source: true,
                    ..Reads::default()
                },
                &filter,
            )
            .unwrap();
            assert_eq!(lowered.inputs, vec![Input::Source]);
            assert_eq!(
                lowered.predicate,
                Some(ObjectPredicate::SharesWithPresent {
                    quality: SharedQuality::Of(expected),
                    with: SharedWith::AnyOf,
                    set: PresentSet::Battlefield,
                    member: Box::new(ObjectPredicate::HasAttached(Box::new(
                        ObjectPredicate::SameObject(0),
                    ))),
                })
            );
            assert!(
                filter::lower_target_reading(
                    &mut Lowering::default(),
                    &mut Scope::default(),
                    Reads::default(),
                    &filter,
                )
                .is_err()
            );
        }
    }
}

#[cfg(test)]
#[test]
fn printed_host_comparisons_roundtrip_artifact_and_display() {
    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../vizier-magic/tests/printed_recipient_roots/kondas_banner.jsonl"
    ))
    .lines()
    .next()
    .unwrap();
    let card: crate::CardSource = serde_json::from_str(source).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, crate::oracle_node::CompilePath::Node);
    let bytes =
        crate::artifact::encode_structured_fixture_artifact(vec![result.unwrap()], &rules).unwrap();
    let pack = crate::load_cardpack(&bytes).unwrap();
    let text = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
        .render_card(pack.catalog.cards[0].id)
        .plain_text(&pack.catalog)
        .unwrap();
    assert!(text.contains("share a color"), "{text:?}");
    assert!(text.contains("share a creature type"), "{text:?}");
    assert!(text.contains("legendary creature"), "{text:?}");
}
