//! Host-minted write bindings. When a form editing session opens — a draft, a sample, an
//! amendment, an import — the host mints an opaque token capturing the room's identity and open
//! incarnation (the room id and generation, so a path reused by a later room or a database
//! swapped in place can never validate) and the client scope, all read under
//! one lock. Every write of that session presents the token; validation and the write run in
//! one critical section under the session lock — the same pattern `with_same_room_open` already
//! uses for a room's final irreversible step — so a close or replace cannot interleave, and the
//! write can never be resolved against another sign-in's room. A token dies with its room's
//! incarnation: a save after a real sign-out is dropped, and nothing rightful is in flight
//! there because the ending paths flush first.
//!
//! The claim a token makes is exactly room + incarnation + scope, and that is the whole claim by
//! design. The token is not bound to one draft: it is a capability of the sign-in, visible to the
//! screen that holds it, and every write it can authorize lands in the same room database under
//! the same scope no matter which draft the write names. A token copied from one draft's editing
//! session into another draft of the same room and scope — the only copying there is, since the
//! number is visible in the draft json that carries it — authorizes nothing the holder could not
//! already write through its own session: same principal, same room, same scope, same database.
//! The boundary the binding exists for is the one that matters: another account's room, another
//! incarnation of this room after a close or an in-place swap, and the owner/client scope flip.
//! Binding the token tighter, to one draft, would add no boundary — a screen that can read the
//! token can already write any draft of its room — while breaking the session's own continuations
//! (a sample becoming the period's return, an amendment opening from its original).

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use bir_core::db::Database;
use bir_core::rooms::RoomId;
use gpui_shell::HostError;

#[derive(Clone)]
pub(crate) struct WriteToken {
    pub room_id: Option<RoomId>,
    pub generation: u64,
    pub scope: Option<String>,
}

fn table() -> &'static Mutex<HashMap<u64, WriteToken>> {
    static TABLE: OnceLock<Mutex<HashMap<u64, WriteToken>>> = OnceLock::new();
    TABLE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn next_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::SeqCst)
}

/// Mint a binding for the room open now, or `None` when no room is open (the host then runs
/// its test-injected path and the write needs no binding). `scope` is the client sign-in scope
/// read from the room database at the moment of minting.
pub(crate) fn mint(scope: Option<String>) -> Option<u64> {
    let snap = crate::session::snapshot();
    if snap.phase_kind != crate::session::PhaseKind::Open {
        return None;
    }
    let (_, generation, room_id, _) = snap.room.clone()?;
    let id = next_id();
    table()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(
            id,
            WriteToken {
                room_id,
                generation,
                scope,
            },
        );
    Some(id)
}

/// Drop every binding at a room close: one room is open at a time, so every live binding
/// belongs to the closing room, and the editing sessions they belonged to die with its
/// incarnation.
pub(crate) fn drop_all() {
    table()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clear();
}

/// Validate a write's binding and run the write inside the same critical section: the session
/// lock proves the token's room incarnation is still the open one, the scope comparison and
/// the write run under the one room-database lock inside it, so neither a close nor a client
/// scope flip — itself a write to that same database — can interleave.
pub(crate) fn validate_and_write<R>(
    token: u64,
    write: impl FnOnce(&Database) -> Result<R, HostError>,
) -> Result<R, HostError> {
    let entry = {
        table()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(&token)
            .cloned()
    };
    let Some(entry) = entry else {
        return Err(HostError::new(
            "the write's editing session is gone: it is dropped",
        ));
    };
    crate::session::with_incarnation_open_room(
        entry.room_id.as_ref(),
        entry.generation,
        |db| {
            let scope = crate::client_session::client_scope(db).unwrap_or(None);
            if scope != entry.scope {
                return Err(HostError::new(
                    "the write belongs to another sign-in scope: it is dropped",
                ));
            }
            write(db)
        },
        || {
            HostError::new(
                "the room this write belongs to is no longer open: it is dropped",
            )
        },
    )
}
