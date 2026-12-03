//! Serialisation for test-time environment mutation, readers included.
//!
//! Tests run in parallel threads of one process, so a test that mutates the process
//! environment races with any other test reading the same variable. Writers use
//! [`with_vars`] (a drop-in for `temp_env::with_vars`): like `temp_env` itself they
//! take ONE process-wide re-entrant writer lock for the whole closure, so two
//! writers never overlap no matter which names they touch — the exact serialisation
//! `temp_env` gives on main. On top of that, readers go through [`crate::config::var`]
//! (or [`read_guard`]) which takes the mutex of the one name read, so a reader never
//! observes a half-mutated name — the protection `temp_env` does not give.
//! The writer thread itself skips the locks (its own reads inside the closure are
//! the mutation's subject) which keeps closures re-entrant.
//!
//! All of this exists only in test builds: with `cfg(not(any(test, feature =
//! "test-support")))` every entry point is a plain environment access.

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard};

/// Whether the locking machinery is compiled in. In a release build of the
/// crate there are no parallel tests and no writers, and readers (nsh, bir-mcp)
/// must pay nothing: every guard function short-circuits on this constant.
const LOCKING: bool = cfg!(any(test, feature = "test-support"));

/// One mutex per mutated variable NAME, for READER exclusion only: a tier-one
/// writer holds the mutexes of the names it mutates for the whole closure so a
/// cooperating reader can never see the mutated state. Writer-writer
/// serialisation is NOT here but in [`WRITER_LOCK`], exactly like `temp_env`'s
/// one process-wide re-entrant mutex.
pub struct KeyLock {
    mutex: Mutex<()>,
    /// Count of scoped (tier-two) writers currently inside their closures.
    /// Readers skip the lock while one is: a scoped closure drives shared
    /// machinery whose threads read this name, and blocking them deadlocks.
    scoped: std::sync::atomic::AtomicUsize,
}

static KEY_LOCKS: LazyLock<Mutex<HashMap<String, &'static KeyLock>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// The one process-wide writer lock: every `with_*` closure of any tier holds
/// it for the whole closure, so two writers never overlap — the serialisation
/// `temp_env` gives on main. Re-entrant per thread through [`WRITER`]: a nested
/// mutation inside a writer's own closure does not re-take it.
static WRITER_LOCK: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));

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

/// Restores the WRITER mark to what it was when the guard was taken, even on
/// unwind: a nested writer inside an outer writer's closure must hand the
/// outer's mark back, or the outer would lose its re-entrancy and deadlock
/// against WRITER_LOCK on its next nested mutation.
struct WriterReset(bool);

impl Drop for WriterReset {
    fn drop(&mut self) {
        WRITER.with(|cell| cell.set(self.0));
    }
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

/// Decrements the scoped counts of the keys on drop, even on unwind.
struct ScopedPop(Vec<String>);

impl Drop for ScopedPop {
    fn drop(&mut self) {
        for key in &self.0 {
            key_lock(key)
                .scoped
                .fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
        }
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

/// The process-wide writer lock, re-entrant for a thread already inside a
/// writer closure; None when locking is compiled out or the thread is a writer.
fn writer_guard() -> Option<MutexGuard<'static, ()>> {
    if !LOCKING || is_writer() {
        None
    } else {
        Some(
            WRITER_LOCK
                .lock()
                .unwrap_or_else(|error| error.into_inner()),
        )
    }
}

/// Locks `name` against its writers unless the current thread is the writer
/// holding it. The guard must be held for the duration of one environment read.
/// Always None when locking is compiled out: a release read is a plain env read.
pub fn read_guard(name: &str) -> Option<MutexGuard<'static, ()>> {
    if !LOCKING || is_writer() {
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
    let _writer = writer_guard();
    let mut sorted: Vec<&str> = keys.iter().map(String::as_str).collect();
    sorted.sort_unstable();
    sorted.dedup();
    let (_pop, guards) = lock_unheld(&sorted);
    let _reset = WriterReset(WRITER.with(|cell| cell.replace(true)));
    let result = f();
    drop(guards);
    result
}

/// Tier two: the mutation is real and writers are serialised process-wide
/// exactly as everywhere else, but readers are never blocked, so the closure
/// may drive shared multi-threaded machinery (the transport worker, the serve
/// start-up) without deadlocking it. Reserved for the machinery tests named in
/// scripts/tests/test_no_process_wide_state.py.
fn with_turn_only<R>(keys: &[String], f: impl FnOnce() -> R) -> R {
    // The scoped mark goes up BEFORE the mutexes are taken, so a writer
    // waiting in acquisition never wedges the machinery's reads, and nested
    // mutations of an already-held key are re-entrant rather than
    // self-deadlocking (std mutexes are not recursive).
    let mut sorted: Vec<&str> = keys.iter().map(String::as_str).collect();
    sorted.sort_unstable();
    sorted.dedup();
    if LOCKING {
        for key in &sorted {
            key_lock(key)
                .scoped
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
    }
    let _scoped_pop = ScopedPop(sorted.iter().map(|key| (*key).to_owned()).collect());
    let _writer = writer_guard();
    let (_pop, guards) = lock_unheld(&sorted);
    let _reset = WriterReset(WRITER.with(|cell| cell.replace(true)));
    let result = f();
    drop(guards);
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
            // SAFETY: writers are serialised process-wide for the whole scope.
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
            // SAFETY: writers are serialised process-wide for the whole mutation scope.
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
/// `temp_env::with_vars`: serialised against every other writer process-wide, and
/// — what `temp_env` cannot give — invisible to cooperating readers of its names.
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

/// `with_vars` for one name.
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

/// `with_vars` for an async closure: same serialisation. Because a future may
/// migrate threads mid-closure, the blocking tier is only sound on a
/// current-thread runtime; machinery-driving async tests use the scoped tier.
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
    let _writer = writer_guard();
    let mut sorted: Vec<&str> = pairs.iter().map(|(key, _)| key.as_str()).collect();
    sorted.sort_unstable();
    sorted.dedup();
    let (_pop, guards) = lock_unheld(&sorted);
    let _reset = WriterReset(WRITER.with(|cell| cell.replace(true)));
    let saved: Vec<(String, Option<std::ffi::OsString>)> = pairs
        .iter()
        .map(|(key, _)| (key.clone(), std::env::var_os(key)))
        .collect();
    for (key, value) in &pairs {
        // SAFETY: writers are serialised process-wide for the whole mutation scope.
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
    drop(guards);
    result
}

/// `std::env::var` serialised against test-time writers. A plain env read when
/// locking is compiled out (release).
pub fn var(name: &str) -> Result<String, std::env::VarError> {
    let _guard = read_guard(name);
    std::env::var(name)
}

/// `std::env::var_os` serialised against test-time writers.
pub fn var_os(name: &str) -> Option<std::ffi::OsString> {
    let _guard = read_guard(name);
    std::env::var_os(name)
}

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

/// Marks the current thread as part of the writer's mutation scope: threads a
/// test spawns inside a `with_vars` closure read the mutated environment by
/// design, so they must not block on the locks the writer holds. Call this at
/// the top of the spawned thread's body.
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
    if LOCKING {
        for key in &sorted {
            key_lock(key)
                .scoped
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
    }
    let _scoped_pop = ScopedPop(sorted.iter().map(|key| (*key).to_owned()).collect());
    let _writer = writer_guard();
    let (_pop, guards) = lock_unheld(&sorted);
    let _reset = WriterReset(WRITER.with(|cell| cell.replace(true)));
    let saved: Vec<(String, Option<std::ffi::OsString>)> = pairs
        .iter()
        .map(|(key, _)| (key.clone(), std::env::var_os(key)))
        .collect();
    for (key, value) in &pairs {
        // SAFETY: writers are serialised process-wide for the whole mutation scope.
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
    drop(guards);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;
    use std::time::Duration;

    /// (1) Writers of disjoint names still serialise process-wide, exactly as
    /// temp_env's one mutex ordered them: a second writer does not enter its
    /// closure while the first is inside its own.
    #[test]
    fn writers_of_disjoint_names_never_overlap() {
        let (entered, entered_rx) = channel();
        let (release, release_rx) = channel::<()>();
        let first = std::thread::spawn(move || {
            with_var("TEST_ENV_PROBE_A", Some("1"), || {
                entered.send(()).unwrap();
                release_rx.recv_timeout(Duration::from_secs(5)).unwrap();
            });
        });
        entered_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let (inside, inside_rx) = channel();
        let second = std::thread::spawn(move || {
            with_var("TEST_ENV_PROBE_B", Some("1"), || {
                inside.send(()).unwrap();
            });
        });
        assert!(
            inside_rx.recv_timeout(Duration::from_millis(200)).is_err(),
            "the disjoint writer entered while the first closure was still inside"
        );
        release.send(()).unwrap();
        inside_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        first.join().unwrap();
        second.join().unwrap();
    }

    /// (1/4) A tier-one writer blocks a reader of the mutated name in another
    /// thread for the whole closure — one registry shared by writers and readers.
    #[test]
    fn a_tier_one_reader_never_sees_the_mutated_name() {
        let (entered, entered_rx) = channel();
        let (release, release_rx) = channel::<()>();
        let writer = std::thread::spawn(move || {
            with_var("TEST_ENV_PROBE_C", Some("mutated"), || {
                entered.send(()).unwrap();
                release_rx.recv_timeout(Duration::from_secs(5)).unwrap();
            });
        });
        entered_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let (read, read_rx) = channel();
        let reader = std::thread::spawn(move || {
            read.send(crate::config::var("TEST_ENV_PROBE_C").ok())
                .unwrap();
        });
        assert!(
            read_rx.recv_timeout(Duration::from_millis(200)).is_err(),
            "the reader finished while the writer was still inside the closure"
        );
        release.send(()).unwrap();
        assert_eq!(read_rx.recv_timeout(Duration::from_secs(5)).unwrap(), None);
        writer.join().unwrap();
        reader.join().unwrap();
    }

    /// (2) The writer mark restores its previous value on drop: an outer
    /// writer running two nested writers in sequence must not lose its own
    /// mark — the second nested mutation would deadlock against WRITER_LOCK,
    /// which the outer still holds. Bounded by the join timeout: the broken
    /// version never finishes.
    #[test]
    fn two_sequential_nested_writers_do_not_deadlock() {
        let worker = std::thread::spawn(|| {
            with_var("TEST_ENV_PROBE_E", Some("1"), || {
                with_var("TEST_ENV_PROBE_F", Some("1"), || {});
                with_var("TEST_ENV_PROBE_G", Some("1"), || {});
            });
        });
        std::thread::sleep(Duration::from_secs(3));
        assert!(
            worker.is_finished(),
            "the second nested writer never entered: the outer writer lost its mark"
        );
        worker.join().unwrap();
    }

    /// (2) An outer writer's nested mutation followed by a read of a key the
    /// outer holds: the read must pass for the writer thread itself.
    #[test]
    fn an_outer_writer_reads_its_own_key_after_a_nested_mutation() {
        let worker = std::thread::spawn(|| {
            with_var("TEST_ENV_PROBE_H", Some("outer"), || {
                with_var("TEST_ENV_PROBE_I", Some("nested"), || {});
                assert_eq!(
                    crate::config::var("TEST_ENV_PROBE_H").unwrap(),
                    "outer",
                    "the writer reads its own mutated key inside the closure"
                );
            });
        });
        std::thread::sleep(Duration::from_secs(3));
        assert!(
            worker.is_finished(),
            "the outer writer never finished after the nested mutation"
        );
        worker.join().unwrap();
    }

    /// (5) config::var drops the overrides guard before blocking on a name's
    /// test-env mutex: a reader whose name has NO override reaches the blocking
    /// environment branch, and a queued set_many writer must not wedge it. The
    /// env writer's own closure reads config too — the circular case. Bounded:
    /// the broken ordering never finishes.
    #[test]
    fn config_reads_and_override_writes_never_deadlock() {
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let mut handles = Vec::new();
        for _ in 0..2 {
            let stop = stop.clone();
            handles.push(std::thread::spawn(move || {
                while !stop.load(std::sync::atomic::Ordering::SeqCst) {
                    // the override is written for a name the reader never reads
                    crate::config::set_many([(
                        "TEST_ENV_PROBE_J".to_owned(),
                        Some("x".to_owned()),
                    )]);
                    // PROBE_K has no override: this reaches the blocking env branch
                    let _ = crate::config::var("TEST_ENV_PROBE_K");
                }
            }));
        }
        let worker = std::thread::spawn(move || {
            with_var("TEST_ENV_PROBE_K", Some("1"), || {
                std::thread::sleep(Duration::from_millis(150));
                // the writer's closure reads config itself: the circular case
                let _ = crate::config::var("TEST_ENV_PROBE_J");
            });
        });
        std::thread::sleep(Duration::from_secs(3));
        assert!(
            worker.is_finished(),
            "writer wedged: a reader holding the overrides guard blocked on the key mutex"
        );
        stop.store(true, std::sync::atomic::Ordering::SeqCst);
        worker.join().unwrap();
        for handle in handles {
            handle.join().unwrap();
        }
        crate::config::set_many([("TEST_ENV_PROBE_J".to_owned(), None::<String>)]);
    }
}
