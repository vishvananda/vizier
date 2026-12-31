//! Both ways an effect introduces a permanent share the same entry declaration.
use std::borrow::Borrow;

use super::Choice;
use crate::game::{EngineFault, MagicEngine};
use crate::state::{
    CardSubstrate, ConditionalZoneMovePlan, DesignationState, ObjectReference, ObjectRole,
    ObjectState, Representation, ZoneChangeRequest, ZoneDestination, ZoneKind,
};
use vizier_core::ObjectId;

pub(in crate::game) enum Operand<Move, Created, Meld> {
    Move(Move),
    Created(Created),
    Meld(Meld),
}

pub(in crate::game) type EntryOperand<'a> =
    Operand<&'a mut ZoneChangeRequest, &'a mut ObjectState, &'a mut ConditionalZoneMovePlan>;
pub(in crate::game) type EntryOperandRef<'a> =
    Operand<&'a ZoneChangeRequest, &'a ObjectState, &'a ConditionalZoneMovePlan>;

impl<Move, Created, Meld> Operand<Move, Created, Meld>
where
    Move: Borrow<ZoneChangeRequest>,
    Created: Borrow<ObjectState>,
    Meld: Borrow<ConditionalZoneMovePlan>,
{
    pub(in crate::game) fn object(&self) -> ObjectId {
        match self {
            Self::Move(request) => request.borrow().object,
            Self::Created(object) => object.borrow().id,
            Self::Meld(plan) => match plan.borrow() {
                ConditionalZoneMovePlan::Meld { requests, .. } => requests[0].object,
                ConditionalZoneMovePlan::Single { .. }
                | ConditionalZoneMovePlan::BatchWithDraws { .. }
                | ConditionalZoneMovePlan::BatchWithControlLoss { .. }
                | ConditionalZoneMovePlan::AuraReanimation { .. }
                | ConditionalZoneMovePlan::AttachOnEntry { .. }
                | ConditionalZoneMovePlan::NoteLinkedExilePayment { .. }
                | ConditionalZoneMovePlan::ConsultLibrary { .. } => {
                    unreachable!("Meld operand requires a meld plan")
                }
            },
        }
    }

    /// Whether the planned move itself says that the entrant is face down.
    pub(in crate::game) fn enters_face_down(&self) -> bool {
        match self {
            Self::Move(request) => matches!(request.borrow().face_down, Some(Some(_))),
            Self::Created(..) | Self::Meld(..) => false,
        }
    }

    pub(in crate::game) fn entry(
        &self,
        view: &MagicEngine,
    ) -> Option<(
        vizier_core::PlayerId,
        Vec<vizier_content_magic::AbilityDefId>,
    )> {
        let (location, role, abilities) = match self {
            Self::Move(request) => {
                let request = request.borrow();
                let ZoneDestination::Move {
                    location,
                    role,
                    copy,
                    ..
                } = &request.destination
                else {
                    return None;
                };
                // A permanent that enters face down has no abilities of its
                // own (rule 708.2a).
                let abilities = copy.as_ref().map_or_else(
                    || {
                        if self.enters_face_down() {
                            return Some(Vec::new());
                        }
                        view.card_definition(request.object).map(|definition| {
                            view.pack
                                .abilities(definition)
                                .iter()
                                .map(|ability| ability.id)
                                .chain(crate::game::modal_dfc_entry::gained(
                                    view.state.objects().get(request.object),
                                ))
                                .collect()
                        })
                    },
                    |copy| Some(copy.copiable.abilities.to_vec()),
                )?;
                (*location, role.as_ref(), abilities)
            }
            Self::Meld(plan) => {
                let plan = plan.borrow();
                let ConditionalZoneMovePlan::Meld {
                    result, controller, ..
                } = plan
                else {
                    return None;
                };
                if !super::meld_operand::physical(view, plan) {
                    return None;
                }
                return Some((
                    *controller,
                    view.pack.abilities(*result).iter().map(|a| a.id).collect(),
                ));
            }
            Self::Created(object) => {
                let object = object.borrow();
                (
                    object.location,
                    &object.role,
                    created_abilities(view, object)?,
                )
            }
        };
        if location != view.location(ZoneKind::Battlefield, None) {
            return None;
        }
        let ObjectRole::Permanent(permanent) = role else {
            return None;
        };
        Some((permanent.base_controller, abilities))
    }

    /// `own` with what the battlefield gives the entrant (rule 614.12).
    pub(in crate::game) fn entering(
        &self,
        view: &MagicEngine,
        own: Vec<vizier_content_magic::AbilityDefId>,
    ) -> Result<Vec<vizier_content_magic::AbilityDefId>, EngineFault> {
        let rules = view.rules_query();
        match self {
            // The plan of this move can make the card itself, as the exile of a
            // face-down pile does. No rule can be read for it before that.
            Self::Move(request) if view.state.objects().get(request.borrow().object).is_none() => {
                Ok(own)
            }
            Self::Move(request) => rules.entering_abilities_of_move(request.borrow(), own),
            Self::Created(object) => rules.entering_abilities_of_creation(object.borrow(), own),
            Self::Meld(plan) => super::meld_operand::entering(view, plan.borrow(), own),
        }
    }

    pub(super) fn read_designations(&self) -> &[DesignationState] {
        match self {
            Self::Move(request) => &request.borrow().entering_designations,
            Self::Created(object) => &object.borrow().designations,
            Self::Meld(plan) => super::meld_operand::designations(plan.borrow()),
        }
    }

    pub(super) fn choice(&self, view: &MagicEngine) -> Result<Option<Choice>, EngineFault> {
        let Some((mut player, own)) = self.entry(view) else {
            return Ok(None);
        };
        let abilities = self.entering(view, own)?;
        let riot_instances = view.pack.riot_instances(&abilities);
        if crate::game::tribute::amount(&view.pack, &abilities).is_some() {
            let Some(opponent) = self.read_designations().iter().find_map(|d| {
                if d.kind == crate::state::CHOSEN_PLAYER_DESIGNATION
                    && d.slot == vizier_content_magic::tribute::OPPONENT_SLOT
                    && let crate::state::TypedValue::Player(player) = d.value
                {
                    return Some(player);
                }
                None
            }) else {
                return Ok(None);
            };
            player = opponent;
        }
        if let Some((slot, selector)) = view
            .pack
            .entry_life_payment_for_abilities(abilities.iter().copied())
        {
            let maximum = crate::game::entry_life_payment::limit(view, player, selector)?;
            return Ok(Some(Choice {
                object: self.object(),
                player,
                declaration: vizier_content_magic::StoredIntegerChoice {
                    slot,
                    minimum: 0,
                    maximum,
                    optional: true,
                },
                pays_life: true,
                riot_instances: 0,
                abilities,
            }));
        }
        Ok(view
            .pack
            .entry_integer_with_riot(&abilities, riot_instances)
            .map(|declaration| Choice {
                object: self.object(),
                player,
                declaration,
                pays_life: false,
                riot_instances: if crate::game::tribute::amount(&view.pack, &abilities).is_none() {
                    riot_instances
                } else {
                    0
                },
                abilities,
            }))
    }

    pub(super) fn integer(&self, slot: u16) -> Option<crate::state::GameInt> {
        self.read_designations().iter().find_map(|designation| {
            if designation.kind == crate::state::CHOSEN_INTEGER_DESIGNATION
                && designation.slot == slot
                && let crate::state::TypedValue::Integer(value) = designation.value
            {
                Some(value)
            } else {
                None
            }
        })
    }
}

impl EntryOperand<'_> {
    pub(in crate::game) fn designations(&mut self) -> &mut Vec<DesignationState> {
        match self {
            Self::Move(request) => &mut request.entering_designations,
            Self::Created(object) => object.designations.make_vec_mut(),
            Self::Meld(crate::state::ConditionalZoneMovePlan::Meld {
                entry_designations, ..
            }) => entry_designations,
            Self::Meld(
                crate::state::ConditionalZoneMovePlan::Single { .. }
                | crate::state::ConditionalZoneMovePlan::BatchWithDraws { .. }
                | crate::state::ConditionalZoneMovePlan::BatchWithControlLoss { .. }
                | crate::state::ConditionalZoneMovePlan::AuraReanimation { .. }
                | crate::state::ConditionalZoneMovePlan::AttachOnEntry { .. }
                | crate::state::ConditionalZoneMovePlan::NoteLinkedExilePayment { .. }
                | crate::state::ConditionalZoneMovePlan::ConsultLibrary { .. },
            ) => unreachable!("meld operand"),
        }
    }

    /// The entrant enters under the control of `player` (rule 614.12a). A
    /// meld result has no entry program.
    pub(in crate::game) fn give_control(
        &mut self,
        player: vizier_core::PlayerId,
    ) -> Result<(), EngineFault> {
        let role = match self {
            Self::Move(request) => {
                let ZoneDestination::Move { role, .. } = &mut request.destination else {
                    return Err(EngineFault::ZoneChange);
                };
                role.as_mut()
            }
            Self::Created(object) => &mut object.role,
            Self::Meld(_) => return Err(EngineFault::ZoneChange),
        };
        let ObjectRole::Permanent(permanent) = role else {
            return Err(EngineFault::ZoneChange);
        };
        permanent.base_controller = player;
        Ok(())
    }

    /// Put what the entry programs changed on the entrant (CR 614.1c). A
    /// meld result has no entry program.
    pub(in crate::game) fn apply_entry_changes(
        &mut self,
        engine: &MagicEngine,
        settlement: &crate::game::entry_payment::Settlement,
    ) -> Result<(), EngineFault> {
        match self {
            Self::Move(request) => {
                crate::game::entry_payment::apply_to_request(engine, settlement, request)
            }
            // A token that would go to a graveyard instead of entering is
            // made there, where it ceases to exist (rules 111.7 and 704.5d).
            Self::Created(object) if settlement.to_graveyard => {
                // The player who creates a token owns it, and it was to
                // enter under that player's control (rule 111.2).
                let ObjectRole::Permanent(permanent) = &object.role else {
                    return Err(EngineFault::CreatureOwner);
                };
                let owner = permanent.base_controller;
                object.role = ObjectRole::ZoneCard;
                object.location = engine.location(ZoneKind::Graveyard, Some(owner));
                Ok(())
            }
            Self::Created(object) => crate::game::entry_payment::apply(
                settlement,
                &mut object.role,
                &mut object.counters,
            ),
            Self::Meld(_)
                if !settlement.tapped
                    && !settlement.to_graveyard
                    && settlement.counters.is_empty() =>
            {
                Ok(())
            }
            Self::Meld(_) => Err(EngineFault::UnsupportedSpellProgram),
        }
    }

    /// Give the entrant a base power and toughness.
    pub(in crate::game) fn set_base(
        &mut self,
        view: &MagicEngine,
        power: crate::state::GameInt,
        toughness: crate::state::GameInt,
    ) -> Result<(), EngineFault> {
        match self {
            Self::Move(request) => {
                let ZoneDestination::Move { copy, .. } = &mut request.destination else {
                    return Err(EngineFault::InvalidResolutionEffect);
                };
                let held = copy.take().map(|held| *held);
                *copy = Some(Box::new(crate::game::entry_base::copy(
                    view,
                    request.object,
                    held,
                    (power, toughness),
                )?));
                Ok(())
            }
            // A token that is a copy of such a card holds what it copied.
            Self::Created(token) => {
                let copy = match &mut token.representation {
                    crate::state::Representation::CardLike(card) => card.copy.as_mut(),
                    crate::state::Representation::Ability { .. }
                    | crate::state::Representation::InherentAbility(_)
                    | crate::state::Representation::Emblem { .. } => None,
                };
                let copy = copy.ok_or(EngineFault::UnsupportedSpellProgram)?;
                copy.copiable.power = Some(power);
                copy.copiable.toughness = Some(toughness);
                Ok(())
            }
            Self::Meld(_) => Err(EngineFault::UnsupportedSpellProgram),
        }
    }

    pub(in crate::game) fn add_counters(
        self,
        count: crate::state::GameInt,
    ) -> Result<(), EngineFault> {
        let counters = match self {
            Self::Move(request) => {
                let ZoneDestination::Move { counters, .. } = &mut request.destination else {
                    return Err(EngineFault::InvalidResolutionEffect);
                };
                counters
            }
            Self::Created(object) => &mut object.counters,
            Self::Meld(_) => return Err(EngineFault::InvalidResolutionEffect),
        };
        if count != crate::state::GameInt::ZERO {
            let value = counters
                .entry(crate::game::PLUS_ONE_PLUS_ONE_COUNTER)
                .or_insert(crate::state::GameInt::ZERO);
            *value = value
                .checked_add(count)
                .map_err(|_| EngineFault::ProgramEvaluation)?;
        }
        Ok(())
    }

    /// Add what an entry program counts only with the choices of the
    /// entering object, such as each creature "of the chosen type" (rules
    /// 614.12 and 614.12a). The counters were proposed before the choice.
    pub(super) fn add_chosen_counts(&mut self, view: &MagicEngine) -> Result<(), EngineFault> {
        let Some((player, own)) = self.entry(view) else {
            return Ok(());
        };
        let abilities = self.entering(view, own)?;
        let object = self.object();
        // The count reads the chosen value from the entering object.
        let source = crate::game::entry_counters::EntryCounterSource {
            object: ObjectReference::Live(object),
            sunburst_counter: None,
        };
        let count = |query: crate::game::query::RulesQuery<'_>| {
            query.entry_counters_for_abilities(
                &abilities,
                None,
                Some(&source),
                player,
                Some(object),
            )
        };
        let plain = count(view.rules_query())?;
        let chosen = crate::game::entry_counters::with_entry_choices(
            view.rules_query(),
            object,
            self.read_designations(),
            count,
        )?;
        let counters = match self {
            Self::Move(request) => match &mut request.destination {
                ZoneDestination::Move { counters, .. } => counters,
                ZoneDestination::Retire => return Ok(()),
            },
            Self::Created(object) => &mut object.counters,
            Self::Meld(_) => return Ok(()),
        };
        for (kind, value) in chosen {
            let added = value
                .checked_sub(
                    plain
                        .get(&kind)
                        .copied()
                        .unwrap_or(crate::state::GameInt::ZERO),
                )
                .map_err(|_| EngineFault::ProgramEvaluation)?;
            if added > crate::state::GameInt::ZERO {
                let held = counters.entry(kind).or_insert(crate::state::GameInt::ZERO);
                *held = held
                    .checked_add(added)
                    .map_err(|_| EngineFault::ProgramEvaluation)?;
            }
        }
        Ok(())
    }

    /// Put the chosen profile over the copiable values that enter. A card
    /// that is no copy enters with its own values and that profile.
    pub(super) fn take_profile(
        &mut self,
        view: &MagicEngine,
        ordinal: i64,
    ) -> Result<(), EngineFault> {
        let object = self.object();
        let copy = match self {
            Self::Move(request) => {
                let ZoneDestination::Move { copy, .. } = &mut request.destination else {
                    return Err(EngineFault::InvalidInFlightChoices);
                };
                copy
            }
            Self::Created(created) => {
                let Representation::CardLike(card) = &mut created.representation else {
                    return Err(EngineFault::InvalidInFlightChoices);
                };
                &mut card.copy
            }
            Self::Meld(_) => return Err(EngineFault::UnsupportedSpellProgram),
        };
        crate::game::entry_characteristics::take_entry_profile(view, object, copy, ordinal)
            .ok_or(EngineFault::Characteristics)
    }

    pub(super) fn answer(
        mut self,
        view: &MagicEngine,
        choice: &Choice,
        mut designation: DesignationState,
    ) -> Result<(), EngineFault> {
        if self.designations().iter().any(|d| d.id == designation.id) {
            designation.id.0 = self
                .designations()
                .iter()
                .map(|d| d.id.0)
                .max()
                .unwrap_or(0)
                .checked_add(1)
                .ok_or(EngineFault::ProgramEvaluation)?;
        }
        match self {
            Self::Meld(plan) => super::meld_operand::answer(plan, designation),
            Self::Move(request) => {
                request.entering_designations.push(designation);
                if let ZoneDestination::Move { counters, .. } = &mut request.destination {
                    crate::game::entry_counter_choice::apply_for_entry(
                        &view.pack,
                        &choice.abilities,
                        choice.riot_instances,
                        &mut request.entering_designations,
                        counters,
                        false,
                    )?;
                    crate::game::tribute::apply_entry(
                        &view.pack,
                        &choice.abilities,
                        &request.entering_designations,
                        counters,
                    )?;
                    if let Some(instances) = choice.riot_instances() {
                        crate::game::riot::apply_entry(
                            instances,
                            &mut request.entering_designations,
                            counters,
                        )?;
                    }
                    crate::game::saga::read_ahead_lore(
                        &view.pack,
                        &choice.abilities,
                        &request.entering_designations,
                        counters,
                    )?;
                    crate::game::unleash::apply_entry(&request.entering_designations, counters)?;
                }
            }
            Self::Created(object) => {
                object.designations.push(designation);
                crate::game::entry_counter_choice::apply_for_entry(
                    &view.pack,
                    &choice.abilities,
                    choice.riot_instances,
                    object.designations.make_vec_mut(),
                    &mut object.counters,
                    false,
                )?;
                crate::game::tribute::apply_entry(
                    &view.pack,
                    &choice.abilities,
                    &object.designations,
                    &mut object.counters,
                )?;
                if let Some(instances) = choice.riot_instances() {
                    crate::game::riot::apply_entry(
                        instances,
                        object.designations.make_vec_mut(),
                        &mut object.counters,
                    )?;
                }
                object.designations.normalize();
                crate::game::saga::read_ahead_lore(
                    &view.pack,
                    &choice.abilities,
                    &object.designations,
                    &mut object.counters,
                )?;
                crate::game::unleash::apply_entry(&object.designations, &mut object.counters)?;
            }
        }
        Ok(())
    }
}

fn created_abilities(
    view: &MagicEngine,
    object: &ObjectState,
) -> Option<Vec<vizier_content_magic::AbilityDefId>> {
    let Representation::CardLike(card) = &object.representation else {
        return None;
    };
    if let Some(copy) = &card.copy {
        return Some(copy.copiable.abilities.to_vec());
    }
    match &card.substrate {
        CardSubstrate::Opaque { .. } => None,
        CardSubstrate::Components { definition, .. }
        | CardSubstrate::Virtual { definition, .. } => Some(
            view.pack
                .abilities(*definition)
                .iter()
                .map(|ability| ability.id)
                .collect(),
        ),
        CardSubstrate::Token { definition, .. } => {
            Some(view.pack.catalog().token(*definition)?.abilities.clone())
        }
    }
}
