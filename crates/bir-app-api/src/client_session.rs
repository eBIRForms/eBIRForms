//! The frame's sign-in kind as the host knows it: only whether a taxpayer
//! client signed in. The screen owns authentication; it tells the host here
//! so write routes can enforce what hidden controls only suggest.

use gpui_shell::{HostArguments, HostError, HostResult, HostValue};
use std::cell::Cell;

/// The one sentence every create route answers in a client session.
pub const ADD_PROFILE_REFUSED: &str =
    "A client cannot add a tax profile. Sign in as the owner or the help desk admin.";

thread_local! {
    static CLIENT_SESSION: Cell<bool> = const { Cell::new(false) };
}

/// Mark or clear a taxpayer client session. The frame calls this on every
/// sign-in and sign-out; tests call it directly.
pub fn set_client_session(active: bool) {
    CLIENT_SESSION.with(|session| session.set(active));
}

/// True while a taxpayer client is signed in on this engine.
pub fn client_session_active() -> bool {
    CLIENT_SESSION.with(Cell::get)
}

/// Refuse a write that would add a tax profile in a client session.
pub fn ensure_profile_creation_allowed() -> Result<(), HostError> {
    if client_session_active() {
        Err(HostError::new(ADD_PROFILE_REFUSED))
    } else {
        Ok(())
    }
}

/// Host verb the frame calls as its session changes: true for a taxpayer
/// client, false for the owner, the help desk admin, nobody, and first run.
fn set_client_session_verb(arguments: &HostArguments) -> HostResult {
    let active = arguments.boolean(0)?;
    set_client_session(active);
    if !active {
        // Signing out (or starting an owner/help-desk session) is the explicit session boundary. Without
        // this, a client-scope owner proof could never be asked for after the client left.
        crate::account_gate::clear_client_scope();
    }
    Ok(HostValue::Null)
}

pub(crate) fn register(module: gpui_shell::HostModule) -> gpui_shell::HostModule {
    module.function("set_client_session", set_client_session_verb)
}

pub(crate) const DECLARATIONS: &str = r#"
/** Tell the host whether the signed-in person is a taxpayer client. Internal frame state; screens never call it. */
export function set_client_session(active: boolean): null;
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_shell::HostValue;

    /// The verb as the engine reaches it: through the registered module, a
    /// true writes the bit and a false clears it. The verb stays synchronous:
    /// the bit is thread-local state of the engine thread, and an async
    /// function's future is driven on another thread.
    #[test]
    fn the_module_verb_writes_the_bit() {
        let module = crate::module();
        let arguments = |active: bool| HostArguments::new(vec![HostValue::Bool(active)]);
        module.call("set_client_session", &arguments(true)).unwrap();
        assert!(client_session_active());
        module
            .call("set_client_session", &arguments(false))
            .unwrap();
        assert!(!client_session_active());
        assert!(
            module
                .call("set_client_session", &HostArguments::new(vec![]))
                .is_err(),
            "a call without the boolean is the host's own error"
        );
    }
}
