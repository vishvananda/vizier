//! What a created ability keeps of the instructions that made it, the two
//! events that release a source, and the near misses that stay refused.
use super::event_readers_tests::{catalogued, refused_as};
use crate::TriggerEventKind as Event;
use vizier_content_magic::{EventRole, names_role};
use vizier_rules::{ActionKind, DurationKind, Operation};

/// The roles of the values that the created ability of the card keeps.
fn kept(type_line: &str, text: &str) -> Vec<EventRole> {
    let (_, catalog) = catalogued(type_line, text);
    EventRole::KEPT
        .into_iter()
        .filter(|role| {
            catalog
                .abilities
                .iter()
                .any(|ability| names_role(&catalog, ability, *role))
        })
        .collect()
}

/// Rule 603.7c: the ability still acts on the object that its creator moved
/// or targeted, on the player that it targeted and with the number that it
/// counted.
#[test]
fn a_created_ability_keeps_the_values_that_its_body_names() {
    for (type_line, text, expected) in [
        (
            "Creature",
            "When this creature dies, exile it and choose target creature an opponent controls. \
             When that creature leaves the battlefield, return this card from exile to the \
             battlefield under its owner's control.",
            vec![EventRole::KeptObject],
        ),
        (
            "Creature",
            "When this creature dies, choose target opponent. That player puts this card from its \
             owner's graveyard onto the battlefield under their control at the beginning of the \
             next end step.",
            vec![EventRole::KeptObject, EventRole::KeptPlayer],
        ),
        (
            "Sorcery",
            "Mill four cards. Whenever a creature attacks this turn, it gets +1/+0 until end of \
             turn for each creature card put into your graveyard this way.",
            vec![EventRole::KeptNumber],
        ),
        // An attack names no object to the body of a watcher of one creature.
        (
            "Creature",
            "{2}{U}: Goad target creature. Whenever that creature attacks one of your opponents \
             this turn, it gains flying until end of turn.",
            vec![EventRole::KeptObject],
        ),
        (
            "Creature",
            "{2}{B}, {T}: Put target creature card from a graveyard onto the battlefield under \
             your control. When this creature becomes untapped or you lose control of this \
             creature, exile that creature.",
            vec![EventRole::KeptObject],
        ),
    ] {
        assert_eq!(kept(type_line, text), expected, "{text}");
    }
}

/// An ability that names nothing of its creator keeps nothing, so it is the
/// same registration as before.
#[test]
fn a_created_ability_that_names_only_its_event_keeps_nothing() {
    for text in [
        "Mill four cards. Whenever a creature attacks this turn, it gets +1/+0 until end of turn.",
        "Exile target creature. Whenever a creature attacks this turn, you gain 1 life.",
    ] {
        assert_eq!(kept("Sorcery", text), [], "{text}");
    }
}

/// Rule 603.7b: one ability waits for the first of two events of its source.
#[test]
fn an_ability_waits_for_the_release_of_its_source() {
    for (text, events) in [
        (
            "{2}{B}, {T}: Put target creature card from a graveyard onto the battlefield under \
             your control. When this creature becomes untapped or you lose control of this \
             creature, exile that creature.",
            [Event::BecomesUntapped, Event::ControllerChanged],
        ),
        (
            "{T}: Tap target creature. When this creature leaves the battlefield or becomes \
             untapped, untap that creature.",
            [Event::ZoneChange, Event::BecomesUntapped],
        ),
    ] {
        let (_, catalog) = catalogued("Creature", text);
        let observed: Vec<_> = catalog
            .abilities
            .iter()
            .filter_map(|ability| ability.trigger.as_ref())
            .map(|trigger| {
                std::iter::once(trigger.event)
                    .chain(trigger.additional_events.iter().copied())
                    .collect::<Vec<_>>()
            })
            .collect();
        assert_eq!(observed, [events.to_vec()], "{text}");
    }
}

/// Rule 611.2b: the ability lasts for as long as its source remains tapped,
/// and another ability of the same creator can keep the same permanent.
#[test]
fn two_abilities_of_one_creator_keep_the_same_permanent() {
    let (card, catalog) = catalogued(
        "Creature",
        "{T}: For as long as this creature remains tapped, target tapped creature doesn't untap \
         during its controller's untap step, and at the beginning of each of your draw steps, \
         put a -1/-1 counter on that creature. When this creature leaves the battlefield or \
         becomes untapped, remove all -1/-1 counters from the creature.",
    );
    let creator = &card.abilities[0].program;
    let captures = creator
        .operations
        .iter()
        .filter(|operation| {
            matches!(operation, Operation::Capture { capture_tag, .. }
                if *capture_tag == vizier_rules::KEPT_OBJECT_CAPTURE)
        })
        .count();
    assert_eq!(captures, 1);
    assert!(creator.operations.iter().any(|operation| matches!(
        operation,
        Operation::ConstDuration {
            value: DurationKind::WhileSourceRemainsTapped,
            ..
        }
    )));
    let keeping = catalog
        .abilities
        .iter()
        .filter(|ability| names_role(&catalog, ability, EventRole::KeptObject))
        .count();
    assert_eq!(keeping, 2);
}

/// Rule 702.26c: an instruction phases in the permanent that the creator
/// phased out.
#[test]
fn a_kept_permanent_phases_in() {
    let (_, catalog) = catalogued(
        "Legendary Artifact",
        "{1}{W}, {T}: Untap another target nonland permanent, then it phases out. It can't phase \
         in for as long as Node Probe remains tapped. When Node Probe becomes untapped or leaves \
         the battlefield, that permanent phases in. Activate only as a sorcery.",
    );
    assert!(catalog.programs.iter().any(|program| {
        program.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::PhaseInObjects,
                    ..
                }
            )
        })
    }));
}

#[test]
fn near_misses_of_kept_values_stay_refused() {
    for (type_line, text, gap) in [
        // A watcher of any death would miss one of this resolution.
        (
            "Instant",
            "Exile target creature. When a creature dies this turn, return the exiled card to the \
             battlefield under its owner's control.",
            "created trigger after a state change",
        ),
        // One ability acts on all of them, and it triggers once.
        (
            "Creature",
            "{T}: Put all creature cards from all graveyards onto the battlefield under your \
             control. When this creature leaves the battlefield or becomes untapped, exile those \
             creatures.",
            "several kept objects of a created trigger",
        ),
        (
            "Creature",
            "{T}: Tap two target creatures. When this creature leaves the battlefield or becomes \
             untapped, untap those creatures.",
            "this action on a group of targets",
        ),
        // The card is hidden from the other players.
        (
            "Creature",
            "{T}: Return target creature card from your graveyard to your hand. When this creature \
             leaves the battlefield or becomes untapped, exile that card.",
            "a target that this frame does not hold",
        ),
    ] {
        refused_as(type_line, text, gap);
    }
}
