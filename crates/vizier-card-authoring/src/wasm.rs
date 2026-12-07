//! Prototype authoring ABI 1. Run in a disposable worker; termination cancels work.
//! Pointers refer only to owned buffers and expire on the next mutating call.
use crate::session::AuthoringSession;
use std::cell::RefCell;

thread_local! { static SESSION: RefCell<AuthoringSession> = RefCell::default(); }

#[unsafe(no_mangle)]
pub extern "C" fn vizier_authoring_abi_version() -> u32 {
    crate::AUTHORING_ABI_VERSION
}

#[unsafe(no_mangle)]
pub extern "C" fn vizier_authoring_allocate(length: u32) -> u32 {
    SESSION.with_borrow_mut(|session| u32::from(session.allocate(length as usize)))
}
#[unsafe(no_mangle)]
pub extern "C" fn vizier_authoring_input_ptr() -> *mut u8 {
    SESSION.with_borrow_mut(|session| session.input.as_mut_ptr())
}
#[unsafe(no_mangle)]
pub extern "C" fn vizier_authoring_prepare(artifact_length: u32) -> u32 {
    SESSION.with_borrow_mut(|session| u32::from(session.prepare(artifact_length as usize)))
}
#[unsafe(no_mangle)]
pub extern "C" fn vizier_authoring_compile() -> u32 {
    SESSION.with_borrow_mut(|session| u32::from(session.compile()))
}
#[unsafe(no_mangle)]
pub extern "C" fn vizier_authoring_compile_oracle() -> u32 {
    SESSION.with_borrow_mut(|session| u32::from(session.compile_oracle()))
}
#[unsafe(no_mangle)]
pub extern "C" fn vizier_authoring_parse_cost() -> u32 {
    SESSION.with_borrow_mut(|session| u32::from(session.parse_cost()))
}
#[unsafe(no_mangle)]
pub extern "C" fn vizier_authoring_output_ptr() -> *const u8 {
    SESSION.with_borrow(|session| session.output.as_ptr())
}
#[unsafe(no_mangle)]
pub extern "C" fn vizier_authoring_output_len() -> u32 {
    SESSION.with_borrow(|session| u32::try_from(session.output.len()).expect("bounded output"))
}
#[unsafe(no_mangle)]
pub extern "C" fn vizier_authoring_artifact_ptr() -> *const u8 {
    SESSION.with_borrow(|session| session.artifact.as_ptr())
}
#[unsafe(no_mangle)]
pub extern "C" fn vizier_authoring_artifact_len() -> u32 {
    SESSION.with_borrow(|session| u32::try_from(session.artifact.len()).expect("bounded artifact"))
}

#[unsafe(no_mangle)]
pub extern "C" fn vizier_authoring_extend_oracle(parent_length: u32) -> u32 {
    SESSION.with_borrow_mut(|session| u32::from(session.extend_oracle(parent_length as usize)))
}
