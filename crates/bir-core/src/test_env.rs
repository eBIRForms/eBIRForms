//! One named lock serialising test-time environment writers against every reader.
//!
//! Tests run in parallel threads of one process, so a test that mutates the process
//! environment with `temp_env` races with any other test reading the same variable.
//! Writers use [`with_env`], a drop-in for `bir_core::test_env::with_vars` that holds one
//! process-wide lock for the whole closure; readers go through [`crate::config::var`]
//! (or [`read_guard`]) which takes the same lock, so no reader ever observes a
//! half-mutated environment. The writer thread itself skips the lock (its own reads
//! inside the closure are the mutation's subject) which keeps the closure re-entrant.

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard};

/// One mutex per mutated variable NAME. Writers take the mutexes of every name
/// they mutate, in sorted order, for the whole closure; readers take the one
/// mutex of the name they read. Different names never block each other, so a
/// writer waiting on machinery cannot deadlock a reader of an unrelated name.
pub struct KeyLock {
    mutex: Mutex<()>,
    /// Count of scoped (tier-two) writers currently inside their closures.
    /// Readers skip the lock while one is: a scoped closure drives shared
    /// machinery whose threads read this name, and blocking them deadlocks.
    scoped: std::sync::atomic::AtomicUsize,
}

static KEY_LOCKS: LazyLock<Mutex<HashMap<String, &'static KeyLock>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn key_lock(name: &str) -> &'static KeyLock {
    let mut registry = KEY_LOCKS.lock().unwrap_or_else(|error| error.into_inner());
    registry.entry(name.to_owned()).or_insert_with(|| {
        Box::leak(Box::new(KeyLock {
            mutex: Mutex::new(()),
            scoped: std::sync::atomic::AtomicUsize::new(0),
        }))
    })
}

thread_local! {
    static WRITER: Cell<bool> = const { Cell::new(false) };
    /// Keys whose mutex this thread already holds: nested mutations of the
    /// same key must not re-lock it — std mutexes are not recursive — exactly
    /// the re-entrancy temp_env gave its callers.
    static HELD_KEYS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Drops the keys this acquisition added to HELD_KEYS even on unwind.
struct HeldKeysPop(usize);

impl Drop for HeldKeysPop {
    fn drop(&mut self) {
        HELD_KEYS.with(|held| {
            let mut held = held.borrow_mut();
            for _ in 0..self.0 {
                held.pop();
            }
        });
    }
}

/// Locks the mutexes of the sorted keys not already held by this thread;
/// returns the guards of the newly locked keys only.
fn lock_unheld(sorted: &[&str]) -> (HeldKeysPop, Vec<MutexGuard<'static, ()>>) {
    let mut guards = Vec::new();
    let mut added = 0;
    for key in sorted {
        let already = HELD_KEYS.with(|held| held.borrow().iter().any(|k| k == key));
        if already {
            continue;
        }
        guards.push(
            key_lock(key)
                .mutex
                .lock()
                .unwrap_or_else(|error| error.into_inner()),
        );
        HELD_KEYS.with(|held| held.borrow_mut().push((*key).to_owned()));
        added += 1;
    }
    (HeldKeysPop(added), guards)
}

fn is_writer() -> bool {
    WRITER.with(Cell::get)
}

/// Locks `name` against its writers unless the current thread is the writer
/// holding it. The guard must be held for the duration of one environment read.
pub fn read_guard(name: &str) -> Option<MutexGuard<'static, ()>> {
    if is_writer() {
        None
    } else {
        let lock = key_lock(name);
        if lock.scoped.load(std::sync::atomic::Ordering::SeqCst) > 0 {
            return None;
        }
        Some(lock.mutex.lock().unwrap_or_else(|error| error.into_inner()))
    }
}

fn with_lock<R>(keys: &[String], f: impl FnOnce() -> R) -> R {
    let mut sorted: Vec<&str> = keys.iter().map(String::as_str).collect();
    sorted.sort_unstable();
    sorted.dedup();
    let (_pop, guards) = lock_unheld(&sorted);
    WRITER.with(|cell| cell.set(true));
    let result = f();
    WRITER.with(|cell| cell.set(false));
    drop(guards);
    result
}

/// Tier two: the mutation is real and every writer is serialised, but readers
/// are never blocked, so the closure may drive shared multi-threaded machinery
/// (the transport worker, the serve start-up) without deadlocking it. Reserved
/// for the machinery tests named in scripts/tests/test_no_process_wide_state.py.
/// Tier two: writers of one name still serialise against each other, but only
/// the writer-writer ordering matters here: readers never block, so the closure
/// may drive shared multi-threaded machinery. The serialisation is the same
/// per-key mutexes — a writer of one name waits only for writers of the SAME
/// name, exactly the serialisation temp_env gave.
fn with_turn_only<R>(keys: &[String], f: impl FnOnce() -> R) -> R {
    // Writers of the same names serialise against each other for the whole
    // closure (the serialisation temp_env gave, without which overlapping
    // machinery closures would corrupt each other's environment), but readers
    // never wait: the scoped mark goes up BEFORE the mutexes are taken, so a
    // writer waiting in acquisition never wedges the machinery's reads, and
    // nested mutations of an already-held key are re-entrant rather than
    // self-deadlocking (std mutexes are not recursive).
    let mut sorted: Vec<&str> = keys.iter().map(String::as_str).collect();
    sorted.sort_unstable();
    sorted.dedup();
    for key in &sorted {
        key_lock(key)
            .scoped
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }
    let (_pop, guards) = lock_unheld(&sorted);
    WRITER.with(|cell| cell.set(true));
    let result = f();
    WRITER.with(|cell| cell.set(false));
    drop(guards);
    for key in &sorted {
        key_lock(key)
            .scoped
            .fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
    result
}

fn run_with_tier<R>(
    pairs: Vec<(String, Option<std::ffi::OsString>)>,
    scoped: bool,
    f: impl FnOnce() -> R,
) -> R {
    let key_names: Vec<String> = pairs.iter().map(|(key, _)| key.clone()).collect();
    let work = move || {
        let saved: Vec<(String, Option<std::ffi::OsString>)> = pairs
            .iter()
            .map(|(key, _)| (key.clone(), std::env::var_os(key)))
            .collect();
        for (key, value) in &pairs {
            // SAFETY: writers of one name are serialised on its per-key mutex for the whole scope.
            unsafe {
                match value {
                    Some(value) => std::env::set_var(key, value),
                    None => std::env::remove_var(key),
                }
            }
        }
        let _restore = RestoreOnDrop(saved);
        f()
    };
    if scoped {
        with_turn_only(&key_names, work)
    } else {
        with_lock(&key_names, work)
    }
}

struct RestoreOnDrop(Vec<(String, Option<std::ffi::OsString>)>);

impl Drop for RestoreOnDrop {
    fn drop(&mut self) {
        for (key, saved) in self.0.iter().rev() {
            // SAFETY: the writer holds the per-key mutexes for the whole mutation scope.
            unsafe {
                match saved {
                    Some(value) => std::env::set_var(key, value),
                    None => std::env::remove_var(key),
                }
            }
        }
    }
}

fn run_with<R>(pairs: Vec<(String, Option<std::ffi::OsString>)>, f: impl FnOnce() -> R) -> R {
    run_with_tier(pairs, false, f)
}

/// `with_vars` for closures that drive shared machinery: writers stay
/// serialised, readers are never blocked. Machinery tests only.
pub fn with_vars_scoped<K, V, R>(vars: impl AsRef<[(K, Option<V>)]>, f: impl FnOnce() -> R) -> R
where
    K: AsRef<std::ffi::OsStr>,
    V: AsRef<std::ffi::OsStr>,
{
    let pairs: Vec<(String, Option<std::ffi::OsString>)> = vars
        .as_ref()
        .iter()
        .map(|(key, value)| {
            (
                key.as_ref().to_string_lossy().into_owned(),
                value.as_ref().map(|v| v.as_ref().to_os_string()),
            )
        })
        .collect();
    run_with_tier(pairs, true, f)
}

/// Runs `f` with the given variables set in the process environment, exactly like
/// `bir_core::test_env::with_vars`, but behind the one lock every environment reader shares.
pub fn with_vars<K, V, R>(vars: impl AsRef<[(K, Option<V>)]>, f: impl FnOnce() -> R) -> R
where
    K: AsRef<std::ffi::OsStr>,
    V: AsRef<std::ffi::OsStr>,
{
    let pairs: Vec<(String, Option<std::ffi::OsString>)> = vars
        .as_ref()
        .iter()
        .map(|(key, value)| {
            (
                key.as_ref().to_string_lossy().into_owned(),
                value.as_ref().map(|v| v.as_ref().to_os_string()),
            )
        })
        .collect();
    run_with(pairs, f)
}

/// `bir_core::test_env::with_var` equivalent behind the shared lock.
pub fn with_var<K, V, R>(key: K, value: Option<V>, f: impl FnOnce() -> R) -> R
where
    K: AsRef<std::ffi::OsStr>,
    V: AsRef<std::ffi::OsStr>,
{
    run_with(
        vec![(
            key.as_ref().to_string_lossy().into_owned(),
            value.as_ref().map(|v| v.as_ref().to_os_string()),
        )],
        f,
    )
}

/// `bir_core::test_env::async_with_vars` equivalent behind the shared lock.
pub async fn async_with_vars<K, V, R>(
    vars: impl AsRef<[(K, Option<V>)]>,
    f: impl std::future::Future<Output = R>,
) -> R
where
    K: AsRef<std::ffi::OsStr>,
    V: AsRef<std::ffi::OsStr>,
{
    let pairs: Vec<(String, Option<std::ffi::OsString>)> = vars
        .as_ref()
        .iter()
        .map(|(key, value)| {
            (
                key.as_ref().to_string_lossy().into_owned(),
                value.as_ref().map(|v| v.as_ref().to_os_string()),
            )
        })
        .collect();
    let mut sorted: Vec<&str> = pairs.iter().map(|(key, _)| key.as_str()).collect();
    sorted.sort_unstable();
    sorted.dedup();
    let (_pop, guards) = lock_unheld(&sorted);
    WRITER.with(|cell| cell.set(true));
    let saved: Vec<(String, Option<std::ffi::OsString>)> = pairs
        .iter()
        .map(|(key, _)| (key.clone(), std::env::var_os(key)))
        .collect();
    for (key, value) in &pairs {
        // SAFETY: the writer holds the per-key mutexes for the whole mutation scope.
        unsafe {
            match value {
                Some(value) => std::env::set_var(key, value),
                None => std::env::remove_var(key),
            }
        }
    }
    let restore = RestoreOnDrop(saved);
    let result = f.await;
    drop(restore);
    WRITER.with(|cell| cell.set(false));
    drop(guards);
    result
}

/// `std::env::var` serialised against test-time writers through the shared lock.
pub fn var(name: &str) -> Result<String, std::env::VarError> {
    let _guard = read_guard(name);
    std::env::var(name)
}

/// `std::env::var_os` serialised against test-time writers through the shared lock.
pub fn var_os(name: &str) -> Option<std::ffi::OsString> {
    let _guard = read_guard(name);
    std::env::var_os(name)
}

/// Marks the current thread as part of the writer's mutation scope: threads a
/// test spawns inside a `with_vars` closure read the mutated environment by
/// design, so they must not block on the lock the writer holds. Call this at
/// the top of the spawned thread's body.

/// Removes every variable a test mutates through this module from a child
/// command's inherited environment. A child spawned while another test's
/// mutation is in flight would otherwise read that test's private state —
/// the same process-wide leak the locks keep out of threads.
pub fn strip_inherited(cmd: &mut std::process::Command) {
    let registry = KEY_LOCKS.lock().unwrap_or_else(|error| error.into_inner());
    for name in registry.keys() {
        cmd.env_remove(name);
    }
}

pub fn inherit_write_scope() {
    WRITER.with(|cell| cell.set(true));
}

/// `with_var` for closures that drive shared machinery: writers stay
/// serialised, readers are never blocked. Machinery tests only.
pub fn with_var_scoped<K, V, R>(key: K, value: Option<V>, f: impl FnOnce() -> R) -> R
where
    K: AsRef<std::ffi::OsStr>,
    V: AsRef<std::ffi::OsStr>,
{
    run_with_tier(
        vec![(
            key.as_ref().to_string_lossy().into_owned(),
            value.as_ref().map(|v| v.as_ref().to_os_string()),
        )],
        true,
        f,
    )
}

/// `async_with_vars` for closures that drive shared machinery: writers stay
/// serialised, readers are never blocked. Machinery tests only.
pub async fn async_with_vars_scoped<K, V, R>(
    vars: impl AsRef<[(K, Option<V>)]>,
    f: impl std::future::Future<Output = R>,
) -> R
where
    K: AsRef<std::ffi::OsStr>,
    V: AsRef<std::ffi::OsStr>,
{
    let pairs: Vec<(String, Option<std::ffi::OsString>)> = vars
        .as_ref()
        .iter()
        .map(|(key, value)| {
            (
                key.as_ref().to_string_lossy().into_owned(),
                value.as_ref().map(|v| v.as_ref().to_os_string()),
            )
        })
        .collect();
    let mut sorted: Vec<&str> = pairs.iter().map(|(key, _)| key.as_str()).collect();
    sorted.sort_unstable();
    sorted.dedup();
    for key in &sorted {
        key_lock(key)
            .scoped
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }
    let (_pop, guards) = lock_unheld(&sorted);
    WRITER.with(|cell| cell.set(true));
    let saved: Vec<(String, Option<std::ffi::OsString>)> = pairs
        .iter()
        .map(|(key, _)| (key.clone(), std::env::var_os(key)))
        .collect();
    for (key, value) in &pairs {
        // SAFETY: writers of one name are serialised on its per-key mutex for the whole scope.
        unsafe {
            match value {
                Some(value) => std::env::set_var(key, value),
                None => std::env::remove_var(key),
            }
        }
    }
    let restore = RestoreOnDrop(saved);
    let result = f.await;
    drop(restore);
    WRITER.with(|cell| cell.set(false));
    drop(guards);
    for key in &sorted {
        key_lock(key)
            .scoped
            .fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
    result
}
