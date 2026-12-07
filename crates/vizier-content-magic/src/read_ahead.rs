//! Read ahead's bounded chapter choice shares the ordinary stored-integer
//! procedure, but has a distinct typed slot from ordinary chosen numbers,
//! riot and tribute. The Saga rule consumes only this declaration.
use crate::{StaticProgramError, StoredIntegerChoice};
use vizier_rules::Program;

pub const CHAPTER_SLOT: u16 = u16::MAX - 2;

#[must_use]
pub const fn choice(final_chapter: u32) -> Option<StoredIntegerChoice> {
    if final_chapter == 0 || final_chapter > 32 {
        return None;
    }
    Some(StoredIntegerChoice {
        slot: CHAPTER_SLOT,
        minimum: 1,
        maximum: final_chapter as i64,
        optional: false,
    })
}

/// Decode only the reserved chapter choice, refusing malformed bounds.
///
/// # Errors
/// Returns an error for a malformed stored-integer program or chapter range.
pub fn decode(program: &Program) -> Result<Option<StoredIntegerChoice>, StaticProgramError> {
    let Some(declaration) = crate::decode_entry_stored_integer(program)? else {
        return Ok(None);
    };
    if declaration.slot != CHAPTER_SLOT {
        return Ok(None);
    }
    let final_chapter = u32::try_from(declaration.maximum).map_err(|_| StaticProgramError)?;
    if choice(final_chapter) != Some(declaration) {
        return Err(StaticProgramError);
    }
    Ok(Some(declaration))
}

#[cfg(test)]
#[path = "read_ahead_tests.rs"]
pub(crate) mod tests;
