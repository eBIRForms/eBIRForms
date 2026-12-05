//! The export against a fake registrar and a dbusmenu client on a PRIVATE
//! session bus: one `dbus-daemon --session` for the test process, pointed
//! at with `DBUS_SESSION_BUS_ADDRESS` before glib first connects, so the
//! user's bus is never touched. Headless: nothing opens a display.
//!
//! The tests share the one bus and run serialized (the registrar's name
//! is one per bus).

use std::{
    io::Read,
    process::{Child, Command, Stdio},
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

use gtk4::{gio, glib, prelude::*};
use nsh_core::desktop::{MenuAction, MenuItem};

use crate::entries::{self, MENU_INTERFACE};
use crate::export::{self, MENU_PATH, REGISTRAR};

/// One test at a time (the bus and the registrar's name are one).
static SERIAL: Mutex<()> = Mutex::new(());

/// The private daemon, kept alive for the test process.
static DAEMON: OnceLock<(Child, String)> = OnceLock::new();

/// The private session bus: spawned once, and the environment pointed at
/// it before anything glib. Returns the bus address.
fn private_bus() -> &'static str {
    let (_, address) = DAEMON.get_or_init(|| {
        let mut child = Command::new("dbus-daemon")
            .args(["--session", "--print-address=1", "--nofork"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("dbus-daemon runs");
        let mut line = String::new();
        let mut byte = [0u8; 1];
        let stdout = child.stdout.as_mut().expect("the address pipe");
        while !line.ends_with('\n') {
            assert_eq!(
                stdout.read(&mut byte).expect("the address reads"),
                1,
                "dbus-daemon printed its address"
            );
            line.push(byte[0] as char);
        }
        let address = line.trim().to_owned();
        // SAFETY: set before glib first connects to any bus, and before
        // any other thread of this test process reads the variable: the
        // tests hold SERIAL from their first line, and this OnceLock runs
        // inside it.
        unsafe { std::env::set_var("DBUS_SESSION_BUS_ADDRESS", &address) };
        (child, address)
    });
    address
}

/// The shared connection to the private bus (gio's session connection,
/// which the export uses too).
fn bus() -> gio::DBusConnection {
    gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).expect("the private bus")
}

/// Pumps the glib main context until `f` or the timeout, and fails the
/// test when the time ran out.
fn until(what: &str, mut f: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(5);
    while Instant::now() < end {
        while glib::MainContext::default().iteration(false) {}
        if f() {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("timed out waiting for {what}");
}

/// Polls `f` without pumping the main context: in the two-thread test
/// the main thread owns the context, the driving thread only waits.
fn wait_for(what: &str, mut f: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(5);
    while Instant::now() < end {
        if f() {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("timed out waiting for {what}");
}

/// Pumps the main context for a moment: glib's match rules reach the
/// daemon asynchronously, so a signal emitted right after subscribing
/// can otherwise pass us by.
fn settle() {
    let end = Instant::now() + Duration::from_millis(150);
    while Instant::now() < end {
        while glib::MainContext::default().iteration(false) {}
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// An action item with the plain defaults.
fn action(id: u32, label: &str) -> MenuAction {
    MenuAction {
        id,
        label: label.into(),
        shortcut: None,
        enabled: true,
        checked: None,
        role: None,
        when: nsh_core::keymap::When::Auto,
        icon: None,
        symbol: None,
        destructive: false,
    }
}

/// A submenu with the plain defaults.
fn submenu(label: &str, items: Vec<MenuItem>) -> MenuItem {
    MenuItem::Submenu {
        label: label.into(),
        enabled: true,
        items,
        icon: None,
        symbol: None,
        inline: false,
    }
}

/// A menu as an app declares it.
fn menu() -> Vec<MenuItem> {
    vec![
        submenu(
            "File",
            vec![
                MenuItem::Action(action(7, "_Open")),
                MenuItem::Separator,
                submenu("Recent", vec![MenuItem::Action(action(9, "One"))]),
            ],
        ),
        MenuItem::Action(MenuAction {
            role: Some(nsh_core::desktop::MenuRole::About),
            ..action(11, "About")
        }),
    ]
}

/// Exports `menu` on the test's bus the way `replace` does (no registrar
/// rule: the test decides).
fn export_menu(items: Vec<MenuItem>) {
    export::set_menu_for_test(items);
    export::replace_for_test();
}

/// Calls the exported menu object's method, as the panel would — from
/// another connection, asynchronously: a synchronous call would block the
/// one main context the export's answer is dispatched on.
fn call_menu(
    bus: &gio::DBusConnection,
    client: &gio::DBusConnection,
    method: &str,
    params: &glib::Variant,
) -> Result<glib::Variant, glib::Error> {
    // Synchronous: the calling (driving) thread blocks while the main
    // thread answers through its own iteration — the exact crossing the
    // export's thread discipline has to survive.
    let name = bus.unique_name().expect("a unique name").to_string();
    client.call_sync(
        Some(&name),
        MENU_PATH,
        MENU_INTERFACE,
        method,
        Some(params),
        None,
        gio::DBusCallFlags::NONE,
        2000,
        gio::Cancellable::NONE,
    )
}

/// The dbusmenu tree of the export, read by the panel's own connection.
fn get_layout(bus: &gio::DBusConnection, client: &gio::DBusConnection) -> (u32, glib::Variant) {
    let reply = call_menu(
        bus,
        &client,
        "GetLayout",
        &(0i32, -1i32, Vec::<String>::new()).to_variant(),
    )
    .expect("GetLayout answers");
    (reply.child_value(0).get().unwrap(), reply.child_value(1))
}

/// The labels of a layout node, depth first (id 0 first).
fn labels(node: &glib::Variant) -> Vec<String> {
    let mut out = Vec::new();
    let props = node.child_value(1);
    if let Some(label) = glib::VariantDict::new(Some(&props)).lookup_value("label", None) {
        out.push(label.get::<String>().unwrap());
    }
    for child in node.child_value(2).iter() {
        out.extend(labels(&child.child_value(0)));
    }
    out
}

/// Connects to the private bus as another client (the fake registrar).
fn other_connection() -> gio::DBusConnection {
    gio::DBusConnection::for_address_sync(
        private_bus(),
        gio::DBusConnectionFlags::AUTHENTICATION_CLIENT
            | gio::DBusConnectionFlags::MESSAGE_BUS_CONNECTION,
        None::<&gio::DBusAuthObserver>,
        gio::Cancellable::NONE,
    )
    .expect("the fake registrar connects")
}

/// Takes `name` on `connection`; the connection keeps it while it lives.
fn own_name(connection: &gio::DBusConnection, name: &str) {
    let reply = connection
        .call_sync(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            "RequestName",
            Some(&(name, 0u32).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            2000,
            gio::Cancellable::NONE,
        )
        .expect("the name is requested");
    assert_eq!(
        reply.child_value(0).get::<u32>(),
        Some(1),
        "the name is owned"
    );
}

/// The whole bus-facing life of the export, on two real threads: the
/// export's gio objects, watch, registrations and callbacks live on the
/// standing-in main thread `main`, which alone iterates the default
/// context; the test body is the driving engine thread — it posts the
/// menu over, reads the shared answers, and makes the panel's client
/// calls itself. Scenarios run in order rather than as separate tests
/// because glib's objects are affine to the thread that made them.
#[test]
fn the_export_on_a_private_bus() {
    let _ser = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    private_bus();
    export::set_test_rule(true);
    export::set_test_opt_in(true);

    use std::sync::mpsc;
    let (to_main, on_main) = mpsc::channel::<Box<dyn FnOnce() + Send>>();
    let main = std::thread::spawn(move || {
        export::set_test_rule(true);
        export::set_test_opt_in(true);
        loop {
            while glib::MainContext::default().iteration(false) {}
            match on_main.recv_timeout(Duration::from_millis(15)) {
                Ok(work) => work(),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
    });
    macro_rules! post {
        ($work:expr) => {
            to_main
                .send(Box::new($work))
                .expect("the main thread lives")
        };
    }

    // 1. The engine posts its menu; no registrar yet: inactive — and the
    // app's own menu therefore shows (that half is the app's
    // `if (!(await GlobalMenu.active()))`).
    post!(|| export_menu(menu()));
    wait_for("the posted export to land", || !export::active());
    assert!(!export::active(), "no registrar means inactive");
    assert!(!export::available(), "no registrar means unavailable");

    // 2. A fake registrar takes the name from this (the engine) thread:
    // the watch fires on the main thread and availability flips on here.
    let registrar = other_connection();
    own_name(&registrar, REGISTRAR);
    wait_for("the watch to see the registrar", export::available);

    // 3. The exported tree is the menu given, read with this thread's own
    // client connection: the synchronous call blocks the engine thread
    // while the main thread answers it — the crossing the first version
    // got wrong. Depth-first, underscores escaped, About left out.
    post!(export::replace_for_test);
    let client = other_connection();
    let mut layout = None;
    wait_for("the export to be served", || {
        if let Ok(reply) = call_menu(
            &bus(),
            &client,
            "GetLayout",
            &(0i32, -1i32, Vec::<String>::new()).to_variant(),
        ) {
            layout = Some(reply.child_value(1));
            return true;
        }
        false
    });
    let layout = layout.expect("the layout");
    assert_eq!(labels(&layout), vec!["File", "__Open", "Recent", "One"]);
    let file_children: Vec<i32> = layout
        .child_value(2)
        .iter()
        .map(|c| c.child_value(0).child_value(0).get::<i32>().unwrap())
        .collect();
    assert_eq!(file_children, vec![1], "the root's child is File, entry 1");

    // 4. A click from this thread reaches the callback on the main
    // thread: entry 2 is "Open", action 7.
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<u32>::new()));
    let seen_into = seen.clone();
    call_menu(
        &bus(),
        &client,
        "Event",
        &(2i32, "clicked".to_owned(), "".to_variant(), 0u32).to_variant(),
    )
    .expect("the Event call");
    wait_for("the activation to cross back", || {
        let into = seen_into.clone();
        post!(move || {
            export::ACTIVATIONS.with(|a| *into.lock().unwrap() = a.borrow().clone());
        });
        std::thread::sleep(Duration::from_millis(30));
        !seen_into.lock().unwrap().is_empty()
    });
    assert_eq!(seen.lock().unwrap().as_slice(), &[7u32]);

    // 5. The registrar goes: availability flips off again.
    drop(registrar);
    wait_for("the watch to see it go", || !export::available());

    drop(to_main);
    if let Err(panic) = main.join() {
        std::panic::resume_unwind(panic);
    }
}

#[test]
fn numbering_matches_the_fork_shape() {
    let _ser = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let entries = entries::number(&menu());
    // File(1) Open(2) Sep(3) Recent(4) One(5); About is left out.
    assert_eq!(entries.len(), 5);
    assert_eq!(entries[0].parent(), 0);
    assert_eq!(entries[1].parent(), 1);
    assert_eq!(entries[2].parent(), 1);
    assert_eq!(entries[3].parent(), 1);
    assert_eq!(entries[4].parent(), 4);
}

/// A module function an app calls at evaluation time runs where no
/// reactive runtime is entered: following must be wanted, not installed,
/// and nothing may panic (the first read of `active()` inside a
/// component does the install; the shell's layout reads it there).
/// Regression test: at the first Linux run of the app the follower's
/// `effect` panicked at module evaluation ("no reactive runtime") and
/// the window died before sign-in.
/// The 0.8 default: with no opt-in nothing of the export runs — no bus
/// connection, no watch, no placement — even on KDE with a live bus and
/// a menu given, and the reads answer false. The window keeps its own
/// menu row on KDE as on main. Regression coverage of the 0.8 ruling:
/// the export is opt-in while the follow-up issue's four faults stand.
#[test]
fn a_default_start_makes_no_bus_call() {
    let _ser = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    private_bus();
    export::set_test_rule(true); // KDE — the one desktop the export is for
    // No opt-in anywhere: the production default.
    export::follow();
    assert!(!export::available());
    assert!(!export::active());
    export::set_menu_for_test(menu());
    export::replace_for_test();
    assert!(!export::active());
    assert_eq!(export::bus_calls_for_test(), 0, "not even one bus reach");
}

#[test]
fn module_functions_without_a_reactive_runtime_do_not_panic() {
    let _ser = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    // No engine, no graph entered: exactly the module-evaluation context.
    // `on_change` is covered through `follow`, the only reactive part of it.
    export::follow();
    let _ = export::active();
    let _ = export::available();
}
