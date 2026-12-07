//! State-dependent inputs to the single entry counter collector.
use vizier_content_magic::entry_counter_quantity::EntryCounterQuery;

#[derive(Default)]
pub(crate) struct EntryCounterContext<'query> {
    pub graveyard_card_types:
        std::collections::BTreeMap<vizier_content_magic::PermanentType, crate::state::GameInt>,
    pub chosen_x: Option<crate::state::GameInt>,
    pub creature_died: bool,
    pub revolt: bool,
    pub mana: crate::game::mana_spent::CastingMana,
    pub kicked: bool,
    pub sunburst_counter: Option<vizier_content_magic::CounterKind>,
    pub opponents_damage: i64,
    pub prospective_count:
        Option<&'query dyn Fn(EntryCounterQuery) -> Result<i64, crate::CardPackError>>,
}
