//! The subjects and costs of observed activations (rules 106.12 and 603.2).
use super::context::{Lowered, Lowering, NodeCapability};
use super::trigger::{self, NodeTrigger};
use crate::gather::Gather as _;
use crate::{
    TriggerActivationKindFilter, TriggerControllerScope, TriggerEventKind, TriggerSubject,
    activation_keyword,
};
use oracle_ir_grammar::model::ir;

pub(super) fn lower(lowering: &mut Lowering, event: &ir::EventSpec) -> Lowered<NodeTrigger> {
    // A card in a graveyard observes a count of activations, which needs no
    // permanent as the observer (rule 113.6k).
    let counted = matches!(event, ir::EventSpec::Activated { abilities, .. }
        if named_kind(abilities).is_some());
    if !lowering.battlefield_only() && !(counted && lowering.graveyard_only()) {
        return Err(lowering.refuse(
            "EventSpec",
            event,
            NodeCapability::Engine("activation observer outside the battlefield"),
        ));
    }
    let ir::EventSpec::Activated { players, abilities } = event else {
        return Err(lowering.refuse("EventSpec", event, NodeCapability::Lowering));
    };
    let controller_scope = trigger::scope_of(players).ok_or_else(|| {
        lowering.field("players", |lowering| {
            lowering.refuse(
                "PlayerSet",
                players,
                NodeCapability::Slot("activation player"),
            )
        })
    })?;
    if let Some((kind, cost)) = attached_ability(lowering, abilities) {
        let mut spec = trigger::spec(
            TriggerEventKind::AbilityActivated,
            TriggerSubject::AttachedObject,
        );
        spec.controller_scope = controller_scope;
        spec.activation_kind_filter = kind;
        spec.activation_cost_filter = cost;
        return Ok(NodeTrigger::single(spec, true));
    }
    if let Some(kind) = graveyard_ability(abilities) {
        let mut spec = trigger::spec(TriggerEventKind::AbilityActivated, TriggerSubject::Any);
        spec.controller_scope = controller_scope;
        spec.activation_kind_filter = kind;
        spec.from_zone = Some(crate::AbilityZone::Graveyard);
        spec.observation_condition =
            Some(crate::TriggerObservationCondition::FromSourceControllersZone);
        return Ok(NodeTrigger::single(spec, true));
    }
    if let Some((kind, source)) = permanent_ability(abilities) {
        let mut spec = trigger::spec(TriggerEventKind::AbilityActivated, TriggerSubject::Any);
        spec.controller_scope = controller_scope;
        spec.activation_kind_filter = kind;
        // The activated ability is one of a permanent.
        spec.from_zone = Some(crate::AbilityZone::Battlefield);
        spec.object_filter = source;
        return Ok(NodeTrigger::single(spec, true));
    }
    if let Some(mut spec) = keyword_ability(abilities) {
        spec.controller_scope = controller_scope;
        return Ok(NodeTrigger::single(spec, true));
    }
    if let Some(kind) = named_kind(abilities) {
        let mut spec = trigger::spec(TriggerEventKind::AbilityActivated, TriggerSubject::Any);
        spec.controller_scope = controller_scope;
        spec.activation_kind_filter = kind;
        return Ok(NodeTrigger::single(spec, true));
    }
    if !matches!(abilities, ir::ObjectFilter::Not(filter) if matches!(filter.as_ref(), ir::ObjectFilter::OnStack(ir::StackTrait::Mana)))
    {
        return super::event_stack_object::activation(lowering, players, abilities);
    }
    let mut spec = trigger::spec(TriggerEventKind::AbilityActivated, TriggerSubject::Any);
    spec.controller_scope = controller_scope;
    spec.activation_kind_filter = TriggerActivationKindFilter::NonMana;
    Ok(NodeTrigger::single(spec, true))
}

/// The kinds of ability that a description names alone. A keyword ability
/// keeps its kind also where it is a mana ability.
pub(super) fn named_kind(filter: &ir::ObjectFilter) -> Option<TriggerActivationKindFilter> {
    let ir::ObjectFilter::OnStack(named) = filter else {
        return None;
    };
    if matches!(named, ir::StackTrait::Loyalty) {
        Some(TriggerActivationKindFilter::Loyalty)
    } else if matches!(named, ir::StackTrait::Keyword(ir::AbilityKeyword::Exhaust)) {
        Some(TriggerActivationKindFilter::Exhaust)
    } else if matches!(named, ir::StackTrait::Keyword(ir::AbilityKeyword::PowerUp)) {
        Some(TriggerActivationKindFilter::PowerUp)
    } else {
        None
    }
}

/// "A boast ability", "an embalm or eternalize ability" or "this creature's
/// outlast ability": the trigger on an activation of one of these keywords.
/// `None` is another description.
fn keyword_ability(filter: &ir::ObjectFilter) -> Option<crate::TriggerSpec> {
    use ir::ObjectFilter as F;
    let mut mask = 0;
    let mut own = false;
    for part in conjuncts(filter) {
        if let F::AbilityOf(subject) = part
            && matches!(subject.as_ref(), F::SameObject(ir::ObjectRef::Source))
            && !own
        {
            own = true;
        } else if mask == 0 {
            mask = keyword_mask(part)?;
        } else {
            return None;
        }
    }
    let subject = if own {
        TriggerSubject::Source
    } else {
        TriggerSubject::Any
    };
    let mut spec = trigger::spec(TriggerEventKind::AbilityActivated, subject);
    spec.activation_kind_filter = TriggerActivationKindFilter::Keyword(mask);
    (mask != 0).then_some(spec)
}

/// The keywords of one description, or of one of several.
fn keyword_mask(filter: &ir::ObjectFilter) -> Option<u8> {
    use ir::ObjectFilter as F;
    let single = |filter: &F| {
        let F::OnStack(ir::StackTrait::Keyword(keyword)) = filter else {
            return None;
        };
        [
            (ir::AbilityKeyword::Boast, activation_keyword::BOAST),
            (ir::AbilityKeyword::Ninjutsu, activation_keyword::NINJUTSU),
            (ir::AbilityKeyword::Outlast, activation_keyword::OUTLAST),
            (ir::AbilityKeyword::Embalm, activation_keyword::EMBALM),
            (
                ir::AbilityKeyword::Eternalize,
                activation_keyword::ETERNALIZE,
            ),
        ]
        .into_iter()
        .find_map(|(named, bit)| (named == *keyword).then_some(bit))
    };
    if let F::AnyOf(parts) = filter {
        parts
            .iter()
            .try_fold(0, |mask, part| Some(mask | single(part)?))
    } else {
        single(filter)
    }
}

/// "Whenever you activate an ability, if it isn't a mana ability": whether
/// an ability is a mana ability does not change after the activation, so the
/// observer can exclude it, and the "if" holds at both checks (rule 603.4).
pub(super) fn excluding_mana(
    event: &ir::EventSpec,
    condition: Option<&ir::Condition>,
) -> Option<ir::EventSpec> {
    use ir::ObjectFilter as F;
    let ir::EventSpec::Activated { players, abilities } = event else {
        return None;
    };
    let (condition, inverted) = super::flow::polarity(condition?);
    let ir::Condition::ObjectMatches {
        object: ir::ObjectRef::EventSubject | ir::ObjectRef::EventStackObject,
        filter,
    } = condition
    else {
        return None;
    };
    let mana = |filter: &F| matches!(filter, F::OnStack(ir::StackTrait::Mana));
    let excludes = if let F::Not(inner) = filter {
        !inverted && mana(inner)
    } else {
        let other = filter;
        inverted && mana(other)
    };
    if !excludes {
        return None;
    }
    let nonmana = F::Not(Box::new(F::OnStack(ir::StackTrait::Mana)));
    Some(ir::EventSpec::Activated {
        players: players.clone(),
        abilities: if matches!(abilities, F::Any) {
            nonmana
        } else {
            F::AllOf(vec![abilities.clone(), nonmana])
        },
    })
}

/// "An ability of a card in your graveyard". The player who activates
/// the ability and the player whose zone it is are independent tests.
fn graveyard_ability(filter: &ir::ObjectFilter) -> Option<TriggerActivationKindFilter> {
    use ir::ObjectFilter as F;
    let mut source = false;
    let mut kind = TriggerActivationKindFilter::Any;
    for part in conjuncts(filter) {
        if let F::AbilityOf(subject) = part
            && !source
            && matches!(
                subject.as_ref(),
                F::InZone(ir::ZoneScope::Players {
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    zone: ir::EventZone::Graveyard,
                })
            )
        {
            source = true;
        } else if kind == TriggerActivationKindFilter::Any
            && matches!(part, F::Not(inner) if matches!(inner.as_ref(), F::OnStack(ir::StackTrait::Mana)))
        {
            kind = TriggerActivationKindFilter::NonMana;
        } else if kind == TriggerActivationKindFilter::Any
            && matches!(part, F::OnStack(ir::StackTrait::Mana))
        {
            kind = TriggerActivationKindFilter::Mana;
        } else {
            return None;
        }
    }
    source.then_some(kind)
}

/// "An ability of a creature", which can exclude mana abilities. Rule 109.2:
/// the description names permanents, so an ability of a card in another zone
/// does not count.
fn permanent_ability(
    filter: &ir::ObjectFilter,
) -> Option<(
    TriggerActivationKindFilter,
    Option<crate::TargetSpecPredicate>,
)> {
    use ir::ObjectFilter as F;
    let mut kind = TriggerActivationKindFilter::Any;
    let mut source = None;
    // Only a permanent's loyalty ability is activated (rule 606.3), so its
    // description needs no zone.
    let loyalty = conjuncts(filter)
        .iter()
        .any(|part| matches!(part, F::OnStack(ir::StackTrait::Loyalty)));
    for part in conjuncts(filter) {
        if let F::AbilityOf(subject) = part
            && source.is_none()
        {
            source = Some(permanents(subject, loyalty)?);
        } else if matches!(kind, TriggerActivationKindFilter::Any)
            && matches!(part, F::Not(inner) if matches!(inner.as_ref(), F::OnStack(ir::StackTrait::Mana)))
        {
            kind = TriggerActivationKindFilter::NonMana;
        } else if matches!(part, F::OnStack(ir::StackTrait::Loyalty))
            && matches!(
                kind,
                TriggerActivationKindFilter::Any | TriggerActivationKindFilter::NonMana
            )
        {
            // A loyalty ability is no mana ability (rule 605.1a).
            kind = TriggerActivationKindFilter::Loyalty;
        } else {
            return None;
        }
    }
    Some((kind, source?))
}

pub(super) fn conjuncts(filter: &ir::ObjectFilter) -> &[ir::ObjectFilter] {
    if let ir::ObjectFilter::AllOf(parts) = filter {
        parts
    } else {
        std::slice::from_ref(filter)
    }
}

/// The permanents that a description names: every permanent, those of some
/// card types, or those of one subtype.
#[expect(
    clippy::option_option,
    reason = "a filter that is not one of these differs from every permanent"
)]
fn permanents(
    subject: &ir::ObjectFilter,
    implied: bool,
) -> Option<Option<crate::TargetSpecPredicate>> {
    use ir::ObjectFilter as F;
    let mut on_battlefield = false;
    let mut types = None;
    let mut subtype = None;
    let mut walker = false;
    for part in conjuncts(subject) {
        if matches!(
            part,
            F::InZone(ir::ZoneScope::Shared(ir::EventZone::Battlefield))
        ) && !on_battlefield
        {
            on_battlefield = true;
        } else if let F::CardType(kind) = part
            && types.is_none()
        {
            types = Some(vec![super::vocabulary::permanent_type(kind)?]);
        } else if let F::AnyOf(kinds) = part
            && types.is_none()
        {
            types = Some(
                kinds
                    .iter()
                    .map(|kind| {
                        if let F::CardType(kind) = kind {
                            super::vocabulary::permanent_type(kind)
                        } else {
                            None
                        }
                    })
                    .gather::<Option<Vec<_>>>()?,
            );
        } else if let F::Subtype(kind) = part
            && subtype.is_none()
        {
            subtype = Some(super::vocabulary::permanent_subtype_name(kind)?);
            walker = super::vocabulary::planeswalker_subtype_name(kind).is_some();
        } else {
            return None;
        }
    }
    if !on_battlefield && !implied {
        return None;
    }
    let predicate = match (types, subtype) {
        (None, None) => None,
        (Some(types), None) => Some(crate::TargetSpecPredicate::PermanentTypes(types)),
        (None, Some(name)) => Some(crate::TargetSpecPredicate::PermanentSubtype(name.into())),
        // "A Sarkhan planeswalker": an object has the subtype only with its
        // card type (rule 205.3d), so the subtype states both.
        (Some(types), Some(name)) => {
            let implied = vizier_content_magic::noncreature_subtype_card_type(name)
                .or_else(|| walker.then_some(crate::PermanentType::Planeswalker))?;
            if types != [implied] {
                return None;
            }
            Some(crate::TargetSpecPredicate::PermanentSubtype(name.into()))
        }
    };
    Some(predicate)
}

/// What an activation observer does not read of the activated ability.
pub(super) fn activation_gap(filter: &ir::ObjectFilter) -> &'static str {
    use ir::ObjectFilter as F;
    let parts = if let F::AllOf(parts) = filter {
        parts.as_slice()
    } else {
        std::slice::from_ref(filter)
    };
    if parts.iter().any(|part| matches!(part, F::AbilityOf(..))) {
        // Other source predicates cannot be dropped from the subscription.
        "test of the source of an observed activation"
    } else if parts
        .iter()
        .any(|part| matches!(part, F::OnStack(ir::StackTrait::Keyword(..))))
    {
        "keyword of an observed activated ability"
    } else {
        "test of an observed activated ability"
    }
}

/// "An ability of enchanted creature" or "of equipped planeswalker": an
/// ability of the permanent that the source is attached to, with the kinds
/// that the observer reads. `None` is another description.
///
/// Work: one visit of each word, with one level of nesting for the words that
/// an intervening "if" adds.
fn attached_ability(
    lowering: &Lowering,
    filter: &ir::ObjectFilter,
) -> Option<(
    TriggerActivationKindFilter,
    crate::TriggerActivationCostFilter,
)> {
    use ir::ObjectFilter as F;
    lowering.host_type()?;
    let mut attached = false;
    let mut tap = false;
    let mut nonmana = false;
    let mut loyalty = false;
    for part in conjuncts(filter).iter().flat_map(conjuncts) {
        if matches!(part, F::OnStack(ir::StackTrait::TapSymbolInCost)) && !tap {
            tap = true;
        } else if matches!(part, F::Not(inner)
            if matches!(inner.as_ref(), F::OnStack(ir::StackTrait::Mana)))
        {
            nonmana = true;
        } else if matches!(part, F::OnStack(ir::StackTrait::Loyalty)) && !loyalty {
            loyalty = true;
        } else if matches!(part, F::AbilityOf(inner) if trigger::is_attached_host(inner))
            && !attached
        {
            attached = true;
        } else {
            return None;
        }
    }
    // A loyalty ability is no mana ability (rule 605.1a).
    let kind = if loyalty {
        TriggerActivationKindFilter::Loyalty
    } else if nonmana {
        TriggerActivationKindFilter::NonMana
    } else {
        TriggerActivationKindFilter::Any
    };
    let cost = if tap {
        crate::TriggerActivationCostFilter::TapsSource
    } else {
        crate::TriggerActivationCostFilter::Any
    };
    attached.then_some((kind, cost))
}

/// Rule 106.12. The observed activation must be a mana ability that
/// actually taps its own source. Keep the host relation on the trigger.
pub(super) fn mana_tap(subject: TriggerSubject, filter: crate::TargetSpecPredicate) -> NodeTrigger {
    let mut spec = trigger::spec(TriggerEventKind::AbilityActivated, subject);
    spec.activation_kind_filter = TriggerActivationKindFilter::Mana;
    spec.activation_cost_filter = crate::TriggerActivationCostFilter::TapsSource;
    spec.object_filter = Some(filter);
    NodeTrigger::single(spec, true)
}

pub(super) fn land_tap(lowering: &mut Lowering, filter: &ir::ObjectFilter) -> Lowered<NodeTrigger> {
    if lowering.battlefield_only() {
        // A land may have further qualifications. Read them on the
        // activated permanent, with the watcher as the predicate's source.
        if conjuncts(filter).iter().any(|part| {
            matches!(
                part,
                ir::ObjectFilter::CardType(oracle_ir_grammar::model::mtg_types::CardType::Land)
            )
        }) {
            let predicate = tapped_land_filter(lowering, filter)?;
            let mut observer = mana_tap(TriggerSubject::Any, predicate);
            observer.spec.from_zone = Some(crate::AbilityZone::Battlefield);
            return Ok(observer);
        }
        if let ir::ObjectFilter::Subtype(kind) = filter
            && let Some(name) = super::vocabulary::land_subtype_name(kind)
        {
            return Ok(mana_tap(
                TriggerSubject::Any,
                crate::TargetSpecPredicate::PermanentSubtype(name.into()),
            ));
        }
        if trigger::is_attached_host(filter)
            && lowering.host_type() == Some(crate::PermanentType::Land)
        {
            return Ok(mana_tap(
                TriggerSubject::AttachedObject,
                crate::TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Land]),
            ));
        }
    }
    Err(lowering.refuse(
        "ObjectFilter",
        filter,
        NodeCapability::Engine("mana tap observer that tests its land with a predicate"),
    ))
}

/// The source can leave while paying for the activation. Use only tests
/// available both on the battlefield and on its retained characteristics.
fn tapped_land_filter(
    lowering: &mut Lowering,
    objects: &ir::ObjectFilter,
) -> Lowered<crate::TargetSpecPredicate> {
    use super::{bindings::Scope, filter, targets};

    if matches!(objects, ir::ObjectFilter::CardType(_)) {
        return Ok(crate::TargetSpecPredicate::PermanentTypes(vec![
            crate::PermanentType::Land,
        ]));
    }
    let description = filter::lower_reading(
        lowering,
        &mut Scope::default(),
        filter::Reads {
            source: true,
            names: true,
            ..filter::Reads::default()
        },
        objects,
    )?;
    let refuse = |lowering: &mut Lowering| {
        lowering.refuse(
            "ObjectFilter",
            objects,
            NodeCapability::Engine("unavailable input in a mana activation observation"),
        )
    };
    let Some(predicate) = description.predicate.as_ref() else {
        return Err(refuse(lowering));
    };
    if description.zone.is_some()
        || !description.inputs.iter().all(|input| {
            matches!(
                input,
                filter::Input::Source | filter::Input::Controller | filter::Input::Subtype(_)
            )
        })
    {
        return Err(refuse(lowering));
    }
    if !trigger::last_known(predicate) {
        return Err(lowering.refuse(
            "ObjectFilter",
            objects,
            NodeCapability::Engine(trigger::retention_gap(predicate)),
        ));
    }
    predicate.visit(&mut |node| {
        if matches!(node, vizier_rules::ObjectPredicate::SharesWithExiled { .. }) {
            lowering.exile.read_comparison();
        }
    });
    targets::matching(
        vizier_content_magic::TargetObjectDomain::Permanent,
        description,
    )
    .map(|(_, predicate)| predicate)
    .ok_or_else(|| refuse(lowering))
}

/// A tap and an activation without the tap symbol form one subscription.
/// Both halves must name exactly the same permanents (603.2c).
pub(super) fn tap_or_activation(
    lowering: &Lowering,
    events: &[ir::EventSpec],
) -> Option<NodeTrigger> {
    use ir::{EventSpec, ObjectFilter as F};
    let [first, second] = events else {
        return None;
    };
    let (tap, activation) = if matches!(first, EventSpec::Activated { .. }) {
        (second, first)
    } else {
        (first, second)
    };
    let EventSpec::Object {
        event: ir::ObjectEvent::BecomesTapped,
        objects,
    } = tap
    else {
        return None;
    };
    let EventSpec::Activated {
        players,
        abilities: F::AllOf(parts),
    } = activation
    else {
        return None;
    };
    let ([F::AbilityOf(subject), F::Not(excluded)] | [F::Not(excluded), F::AbilityOf(subject)]) =
        parts.as_slice()
    else {
        return None;
    };
    if !matches!(
        excluded.as_ref(),
        F::OnStack(ir::StackTrait::TapSymbolInCost)
    ) {
        return None;
    }
    // The player restriction on the activation must coincide with
    // the controller restriction on the tapped permanent.
    let (objects, controller_scope) = if matches!(
        players,
        ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
    ) && let F::AllOf(filters) = objects
    {
        let ([
            object,
            F::ControlledBy(ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)),
        ]
        | [
            F::ControlledBy(ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)),
            object,
        ]) = filters.as_slice()
        else {
            return None;
        };
        (object, TriggerControllerScope::OpponentOfSourceController)
    } else if matches!(players, ir::PlayerSet::All) {
        (objects, TriggerControllerScope::Any)
    } else {
        return None;
    };
    let (kind, role) = if trigger::is_attached_host(objects)
        && trigger::is_attached_host(subject)
        && lowering.host_type() == Some(crate::PermanentType::Artifact)
    {
        (
            crate::PermanentType::Artifact,
            TriggerSubject::AttachedObject,
        )
    } else if let (F::CardType(left), F::CardType(right)) = (objects, subject.as_ref()) {
        let kind = super::vocabulary::permanent_type(left)?;
        if super::vocabulary::permanent_type(right)? != kind {
            return None;
        }
        (kind, TriggerSubject::Any)
    } else {
        return None;
    };
    let mut spec = trigger::spec(TriggerEventKind::PermanentTapped, role);
    spec.controller_scope = controller_scope;
    spec.additional_events
        .push(TriggerEventKind::AbilityActivated);
    spec.activation_cost_filter = crate::TriggerActivationCostFilter::DoesNotTapSource;
    spec.object_filter = Some(crate::TargetSpecPredicate::PermanentTypes(vec![kind]));
    Some(NodeTrigger::single(spec, true))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn printed(text: &str) -> crate::CompiledCard {
        let source = super::super::tests::probe_source("Artifact", text);
        let rules = crate::default_ruleset().unwrap();
        let (path, result) = crate::OracleGrammarCompiler::shared()
            .unwrap()
            .compile_with_path(&source, &rules);
        assert_eq!(path, super::super::CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card.clone()], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        card
    }

    #[test]
    fn land_tap_binds_the_activated_permanent_by_role() {
        let card = printed("Whenever a land is tapped for mana, return it to its owner's hand.");
        let ability = &card.abilities[0];
        let trigger = ability.spec.trigger.as_ref().unwrap();
        assert_eq!(trigger.event, TriggerEventKind::AbilityActivated);
        assert_eq!(trigger.from_zone, Some(crate::AbilityZone::Battlefield));
        assert_eq!(
            trigger.activation_kind_filter,
            TriggerActivationKindFilter::Mana
        );
        assert_eq!(
            trigger.activation_cost_filter,
            crate::TriggerActivationCostFilter::TapsSource
        );
        assert_eq!(
            ability.trigger_captures,
            Some(vec![crate::TriggerCapture::ActivatedObject])
        );
        assert!(ability.spec.targets.is_empty());
        assert!(
            vizier_content_magic::event_parameter(
                &ability.program,
                vizier_content_magic::EventRole::Object
            )
            .is_some()
        );
    }

    #[test]
    fn same_type_mana_filters_on_the_observers_exile_record() {
        use vizier_rules::{ObjectPredicate, ObjectQuality, SharedQuality, ValueType};
        let card = printed(
            "When this artifact enters, you may exile target land you control.\n\
             Whenever a land with the same name as the exiled card is tapped for mana, its controller adds one mana of any type that land produced.",
        );
        assert!(card.abilities[0].trigger_optional);
        let ability = &card.abilities[1];
        let trigger = ability.spec.trigger.as_ref().unwrap();
        let Some(crate::TargetSpecPredicate::ObjectMatching {
            domain: vizier_content_magic::TargetObjectDomain::Permanent,
            predicate: ObjectPredicate::All(parts),
            inputs,
        }) = &trigger.object_filter
        else {
            panic!("expected the conjunction on the activated permanent");
        };
        assert_eq!(inputs, &[crate::TargetSpecPredicateInput::Source]);
        assert!(
            parts
                .iter()
                .any(|part| matches!(part, ObjectPredicate::CardTypes(_)))
        );
        assert!(parts.contains(&ObjectPredicate::SharesWithExiled {
            quality: SharedQuality::Of(ObjectQuality::Name),
            input: 0,
        }));
        assert!(
            ability
                .program
                .parameters
                .iter()
                .map(|p| p.value_type)
                .eq([ValueType::Player, ValueType::Int])
        );
        assert_eq!(trigger.controller_scope, TriggerControllerScope::Any);
    }

    #[test]
    fn a_record_comparison_requires_a_single_exile_writer() {
        let mut links = super::super::linked_exile::Face::default();
        links.read_comparison();
        assert!(links.bind(&mut [], None).is_err());
        links.record_move(true, false);
        assert!(links.bind(&mut [], None).is_ok());
        links.record_move(true, false);
        assert!(links.bind(&mut [], None).is_err());
    }

    #[test]
    fn attached_activation_keeps_cost_kind_and_subject_filters() {
        let value = serde_json::json!({"Activated":{
            "players":{"kind":"All"},
            "abilities":{"kind":"AllOf","args":[
                {"kind":"OnStack","args":"TapSymbolInCost"},
                {"kind":"Not","args":{"kind":"OnStack","args":"Mana"}},
                {"kind":"AbilityOf","args":{"kind":"SameObject","args":{
                    "kind":"AttachedTo","args":{"kind":"Source"}}}}
            ]}
        }});
        let parse = |value| serde_json::from_value::<ir::EventSpec>(value).unwrap();
        let mut lowering = Lowering::default();
        lowering.host = Some(super::super::context::Host::Typed(
            crate::PermanentType::Creature,
        ));
        let lowered = lower(&mut lowering, &parse(value.clone())).unwrap();
        assert_eq!(lowered.spec.subject, TriggerSubject::AttachedObject);
        assert_eq!(lowered.spec.controller_scope, TriggerControllerScope::Any);
        assert_eq!(
            lowered.spec.activation_cost_filter,
            crate::TriggerActivationCostFilter::TapsSource
        );
        assert_eq!(
            lowered.spec.activation_kind_filter,
            TriggerActivationKindFilter::NonMana
        );
        let without = |index| {
            let mut missing = value.clone();
            missing["Activated"]["abilities"]["args"]
                .as_array_mut()
                .unwrap()
                .remove(index);
            parse(missing)
        };
        let any_cost = lower(&mut lowering, &without(0)).unwrap().spec;
        assert_eq!(any_cost.subject, TriggerSubject::AttachedObject);
        assert_eq!(
            (
                any_cost.activation_cost_filter,
                any_cost.activation_kind_filter
            ),
            (
                crate::TriggerActivationCostFilter::Any,
                TriggerActivationKindFilter::NonMana
            )
        );
        let any_kind = lower(&mut lowering, &without(1)).unwrap().spec;
        assert_eq!(any_kind.subject, TriggerSubject::AttachedObject);
        assert_eq!(
            (
                any_kind.activation_cost_filter,
                any_kind.activation_kind_filter
            ),
            (
                crate::TriggerActivationCostFilter::TapsSource,
                TriggerActivationKindFilter::Any
            )
        );
        assert!(lower(&mut lowering, &without(2)).is_err());
        let mut wrong = value.clone();
        wrong["Activated"]["abilities"]["args"][2]["args"]["args"]["args"] =
            serde_json::json!({"kind":"EventSubject"});
        assert!(lower(&mut lowering, &parse(wrong)).is_err());
        lowering.host = None;
        assert!(lower(&mut lowering, &parse(value)).is_err());
    }

    fn event(players: ir::PlayerSet, abilities: ir::ObjectFilter) -> ir::EventSpec {
        ir::EventSpec::Activated { players, abilities }
    }

    #[test]
    fn activation_origin_preserves_zone_owner_actor_and_mana_kind() {
        use ir::{EventZone, ObjectFilter as F, PlayerRef, PlayerSet, ZoneScope};
        let you = PlayerSet::One(PlayerRef::AbilityController);
        let in_zone =
            |zone, players| F::AbilityOf(Box::new(F::InZone(ZoneScope::Players { zone, players })));
        let own = in_zone(EventZone::Graveyard, you.clone());
        let mana = F::OnStack(ir::StackTrait::Mana);
        let nonmana = F::Not(Box::new(mana.clone()));
        for (actor, scope) in [
            (you.clone(), TriggerControllerScope::SourceController),
            (PlayerSet::All, TriggerControllerScope::Any),
            (
                PlayerSet::OpponentsOf(PlayerRef::AbilityController),
                TriggerControllerScope::OpponentOfSourceController,
            ),
        ] {
            for (filter, kind) in [
                (own.clone(), TriggerActivationKindFilter::Any),
                (
                    F::AllOf(vec![mana.clone(), own.clone()]),
                    TriggerActivationKindFilter::Mana,
                ),
                (
                    F::AllOf(vec![own.clone(), nonmana.clone()]),
                    TriggerActivationKindFilter::NonMana,
                ),
            ] {
                let lowered = lower(&mut Lowering::default(), &event(actor.clone(), filter))
                    .unwrap()
                    .spec;
                assert_eq!(lowered.controller_scope, scope);
                assert_eq!(lowered.activation_kind_filter, kind);
                assert_eq!(lowered.from_zone, Some(crate::AbilityZone::Graveyard));
                assert_eq!(
                    lowered.observation_condition,
                    Some(crate::TriggerObservationCondition::FromSourceControllersZone)
                );
            }
        }
        for filter in [
            in_zone(EventZone::Hand, you.clone()),
            in_zone(EventZone::Graveyard, PlayerSet::All),
            F::AllOf(vec![own.clone(), own.clone()]),
            F::AllOf(vec![own.clone(), nonmana, mana]),
            F::AllOf(vec![own, F::OnStack(ir::StackTrait::Loyalty)]),
        ] {
            assert!(lower(&mut Lowering::default(), &event(you.clone(), filter)).is_err());
        }
    }

    #[test]
    fn activated_subscription_names_its_player_and_mana_filter() {
        for (players, scope) in [
            (ir::PlayerSet::All, TriggerControllerScope::Any),
            (
                ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                TriggerControllerScope::SourceController,
            ),
            (
                ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController),
                TriggerControllerScope::OpponentOfSourceController,
            ),
        ] {
            let filter =
                ir::ObjectFilter::Not(Box::new(ir::ObjectFilter::OnStack(ir::StackTrait::Mana)));
            let lowered = lower(&mut Lowering::default(), &event(players, filter)).unwrap();
            assert_eq!(lowered.spec.controller_scope, scope);
            assert_eq!(
                lowered.spec.activation_kind_filter,
                TriggerActivationKindFilter::NonMana
            );
            assert_eq!(lowered.spec.subject, TriggerSubject::Any);
        }
        let loyalty = ir::ObjectFilter::OnStack(ir::StackTrait::Loyalty);
        let lowered = lower(
            &mut Lowering::default(),
            &event(ir::PlayerSet::All, loyalty.clone()),
        )
        .unwrap();
        assert_eq!(
            lowered.spec.activation_kind_filter,
            TriggerActivationKindFilter::Loyalty
        );
        assert_eq!(lowered.spec.controller_scope, TriggerControllerScope::Any);
        for refusal in [
            // No filter states "an ability that isn't a loyalty ability".
            event(ir::PlayerSet::All, ir::ObjectFilter::Not(Box::new(loyalty))),
            event(ir::PlayerSet::All, ir::ObjectFilter::Any),
            event(
                ir::PlayerSet::OthersThan(ir::PlayerRef::AbilityController),
                ir::ObjectFilter::Any,
            ),
        ] {
            assert!(lower(&mut Lowering::default(), &refusal).is_err());
        }
        let mut hand = Lowering::default();
        let _ = hand.zones.replace(vec![crate::AbilityZone::Hand]);
        assert!(lower(&mut hand, &event(ir::PlayerSet::All, ir::ObjectFilter::Any)).is_err());
        // A card in a graveyard observes only the kinds that an activation
        // states by itself.
        let exhaust =
            ir::ObjectFilter::OnStack(ir::StackTrait::Keyword(ir::AbilityKeyword::Exhaust));
        for (abilities, observed) in [(exhaust, true), (ir::ObjectFilter::Any, false)] {
            let mut graveyard = Lowering::default();
            let _ = graveyard.zones.replace(vec![crate::AbilityZone::Graveyard]);
            let you = ir::PlayerSet::One(ir::PlayerRef::AbilityController);
            let lowered = lower(&mut graveyard, &event(you, abilities));
            assert_eq!(lowered.is_ok(), observed);
        }
        let nonmana =
            || ir::ObjectFilter::Not(Box::new(ir::ObjectFilter::OnStack(ir::StackTrait::Mana)));
        let alternatives = ir::EventSpec::AnyOf(vec![
            event(ir::PlayerSet::All, nonmana()),
            event(ir::PlayerSet::All, nonmana()),
        ]);
        assert!(trigger::lower_event(&mut Lowering::default(), &alternatives).is_err());
    }

    #[test]
    fn attached_activation_filter_preserves_all_conjuncts() {
        let value = serde_json::json!({"Activated":{"players":{"kind":"All"},"abilities":{"kind":"AllOf","args":[
            {"kind":"OnStack","args":"TapSymbolInCost"},
            {"kind":"Not","args":{"kind":"OnStack","args":"Mana"}},
            {"kind":"AbilityOf","args":{"kind":"SameObject","args":{"kind":"AttachedTo","args":{"kind":"Source"}}}}
        ]}}});
        let node: ir::EventSpec = serde_json::from_value(value.clone()).unwrap();
        let mut lowering = Lowering::default();
        lowering.host = Some(super::super::context::Host::Typed(
            crate::PermanentType::Creature,
        ));
        let result = lower(&mut lowering, &node).unwrap();
        assert_eq!(result.spec.subject, TriggerSubject::AttachedObject);
        assert_eq!(
            result.spec.activation_cost_filter,
            crate::TriggerActivationCostFilter::TapsSource
        );
        assert_eq!(
            result.spec.activation_kind_filter,
            TriggerActivationKindFilter::NonMana
        );
        let mut loyalty = value.clone();
        loyalty["Activated"]["abilities"]["args"][0]["args"] = "Loyalty".into();
        let node: ir::EventSpec = serde_json::from_value(loyalty).unwrap();
        let result = lower(&mut lowering, &node).unwrap();
        assert_eq!(result.spec.subject, TriggerSubject::AttachedObject);
        assert_eq!(
            result.spec.activation_kind_filter,
            TriggerActivationKindFilter::Loyalty
        );
        let mut wrong = value;
        wrong["Activated"]["abilities"]["args"][0]["args"] = "Spell".into();
        let node: ir::EventSpec = serde_json::from_value(wrong).unwrap();
        assert!(lower(&mut lowering, &node).is_err());
    }

    #[test]
    fn nonmana_observer_binds_the_activating_player() {
        let audits = super::super::tests::audit(
            "Creature",
            "Whenever a player activates an ability that isn't a mana ability, this creature deals 1 damage to that player.",
        );
        assert!(
            audits.iter().all(super::super::AbilityAudit::admitted),
            "{audits:?}"
        );
        let controller = super::super::tests::audit(
            "Enchantment",
            "Whenever a player activates an ability that isn't a mana ability, you gain 1 life.",
        );
        assert!(
            controller.iter().all(super::super::AbilityAudit::admitted),
            "{controller:?}"
        );
        let opponent = super::super::tests::audit(
            "Enchantment",
            "Whenever an opponent activates an ability that isn't a mana ability, you gain 1 life.",
        );
        assert!(
            opponent.iter().all(super::super::AbilityAudit::admitted),
            "{opponent:?}"
        );
    }

    #[test]
    fn an_opponent_who_activates_is_the_event_player() {
        let audits = super::super::tests::audit(
            "Creature",
            "Whenever an opponent activates an ability that isn't a mana ability, this creature deals 1 damage to that player.",
        );
        assert!(
            audits.iter().all(super::super::AbilityAudit::admitted),
            "{audits:?}"
        );
    }
}
