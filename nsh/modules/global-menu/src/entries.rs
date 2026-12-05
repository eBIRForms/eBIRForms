//! The menu tree as `com.canonical.dbusmenu` numbers and answers it, ported
//! from the fork's tray (`crates/nsh-platform-linux/src/tray.rs`): depth-first
//! numbering, the layout answers, shortcuts as dbusmenu writes them. What the
//! engine carried out (`crate::chrome::choose`) is replaced here by the
//! exported item's own [`MenuAction`], kept whole so the click dispatches it
//! exactly as the window's menu bar would.

use gtk4::glib::{self, prelude::*};
use nsh_core::desktop::Key;
use nsh_core::desktop::{MenuAction, MenuItem, MenuRole};

/// The dbusmenu interface every export answers.
pub(crate) const MENU_INTERFACE: &str = "com.canonical.dbusmenu";

/// The introspection XML of the dbusmenu object (the registrar reads it).
pub(crate) const XML: &str = r#"<node>
  <interface name="com.canonical.dbusmenu">
    <property name="Version" type="u" access="read"/>
    <property name="TextDirection" type="s" access="read"/>
    <property name="Status" type="s" access="read"/>
    <property name="IconThemePath" type="as" access="read"/>
    <method name="GetLayout">
      <arg name="parentId" type="i" direction="in"/>
      <arg name="recursionDepth" type="i" direction="in"/>
      <arg name="propertyNames" type="as" direction="in"/>
      <arg name="revision" type="u" direction="out"/>
      <arg name="layout" type="(ia{sv}av)" direction="out"/>
    </method>
    <method name="GetGroupProperties">
      <arg name="ids" type="ai" direction="in"/>
      <arg name="propertyNames" type="as" direction="in"/>
      <arg name="properties" type="a(ia{sv})" direction="out"/>
    </method>
    <method name="GetProperty">
      <arg name="id" type="i" direction="in"/>
      <arg name="name" type="s" direction="in"/>
      <arg name="value" type="v" direction="out"/>
    </method>
    <method name="Event">
      <arg name="id" type="i" direction="in"/>
      <arg name="eventId" type="s" direction="in"/>
      <arg name="data" type="v" direction="in"/>
      <arg name="timestamp" type="u" direction="in"/>
    </method>
    <method name="EventGroup">
      <arg name="events" type="a(isvu)" direction="in"/>
      <arg name="idErrors" type="ai" direction="out"/>
    </method>
    <method name="AboutToShow">
      <arg name="id" type="i" direction="in"/>
      <arg name="needUpdate" type="b" direction="out"/>
    </method>
    <method name="AboutToShowGroup">
      <arg name="ids" type="ai" direction="in"/>
      <arg name="updatesNeeded" type="ai" direction="out"/>
      <arg name="idErrors" type="ai" direction="out"/>
    </method>
    <signal name="ItemsPropertiesUpdated">
      <arg name="updatedProps" type="a(ia{sv})"/>
      <arg name="removedProps" type="a(ias)"/>
    </signal>
    <signal name="LayoutUpdated">
      <arg name="revision" type="u"/>
      <arg name="parent" type="i"/>
    </signal>
  </interface>
</node>"#;

/// A menu entry as dbusmenu numbers it (the root is 0).
pub(crate) struct Entry {
    /// The parent's number.
    parent: i32,
    /// Its properties.
    props: glib::Variant,
    /// The whole action of a choosable item: its click dispatches this, as
    /// the window's menu bar does.
    pub(crate) action: Option<MenuAction>,
}

impl Entry {
    #[cfg(test)]
    pub(crate) fn parent(&self) -> i32 {
        self.parent
    }
}

/// The roles a Linux menu has no use for (the fork's `chrome::unsupported`):
/// macOS application-menu entries nothing on Linux shows.
fn unsupported(role: Option<MenuRole>) -> bool {
    matches!(
        role,
        Some(MenuRole::About | MenuRole::Hide | MenuRole::HideOthers | MenuRole::ShowAll)
    )
}

/// Numbers `items` for dbusmenu, depth first. Items carry their shortcuts,
/// and the roles Linux has no use for are left out, as in the menu bar.
pub(crate) fn number(items: &[MenuItem]) -> Vec<Entry> {
    fn walk(items: &[MenuItem], parent: i32, out: &mut Vec<Entry>) {
        for item in items {
            if let MenuItem::Action(a) = item
                && unsupported(a.role)
            {
                continue;
            }
            let dict = glib::VariantDict::new(None);
            let mut action = None;
            let mut children: Option<&[MenuItem]> = None;
            match item {
                MenuItem::Separator => dict.insert("type", "separator"),
                MenuItem::Action(a) => {
                    let label = if a.label.is_empty() {
                        a.role.map(role_label).unwrap_or_default().to_owned()
                    } else {
                        a.label.replace('_', "__")
                    };
                    dict.insert("label", label);
                    dict.insert("enabled", a.enabled);
                    if let Some(checked) = a.checked {
                        dict.insert("toggle-type", "checkmark");
                        dict.insert("toggle-state", i32::from(checked));
                    }
                    if let Some(keys) = a.shortcut.as_ref().and_then(shortcut_keys) {
                        dict.insert("shortcut", vec![keys]);
                    }
                    action = Some(a.clone());
                }
                MenuItem::Submenu {
                    label,
                    enabled,
                    items,
                    ..
                } => {
                    dict.insert("label", label.replace('_', "__"));
                    dict.insert("enabled", *enabled);
                    dict.insert("children-display", "submenu");
                    children = Some(items);
                }
            }
            out.push(Entry {
                parent,
                props: dict.end(),
                action,
            });
            let number = out.len() as i32;
            if let Some(children) = children {
                walk(children, number, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(items, 0, &mut out);
    out
}

/// A shortcut as dbusmenu writes it: the modifiers, then the key's X keysym
/// name (`["Control", "Shift", "n"]`), from its GTK accelerator.
pub(crate) fn shortcut_keys(shortcut: &nsh_core::desktop::Shortcut) -> Option<Vec<String>> {
    let accel = accelerator(shortcut)?;
    let mut keys = Vec::new();
    let mut rest = accel.as_str();
    while let Some(after) = rest.strip_prefix('<') {
        let (name, tail) = after.split_once('>')?;
        keys.push(name.to_owned());
        rest = tail;
    }
    keys.push(rest.to_owned());
    Some(keys)
}

/// The shortcut as a GTK accelerator (`<Control><Shift>n`).
fn accelerator(shortcut: &nsh_core::desktop::Shortcut) -> Option<String> {
    let mut out = String::new();
    for (on, name) in [
        (shortcut.ctrl, "<Control>"),
        (shortcut.alt, "<Alt>"),
        (shortcut.shift, "<Shift>"),
        (shortcut.meta, "<Super>"),
    ] {
        if on {
            out.push_str(name);
        }
    }
    let key = match shortcut.key {
        Key::Char(c) => keysym_name(c)?,
        Key::Enter => "Return".into(),
        Key::Escape => "Escape".into(),
        Key::Tab => "Tab".into(),
        Key::Backspace => "BackSpace".into(),
        Key::Delete => "Delete".into(),
        Key::Insert => "Insert".into(),
        Key::Space => "space".into(),
        Key::Up => "Up".into(),
        Key::Down => "Down".into(),
        Key::Left => "Left".into(),
        Key::Right => "Right".into(),
        Key::Home => "Home".into(),
        Key::End => "End".into(),
        Key::PageUp => "Page_Up".into(),
        Key::PageDown => "Page_Down".into(),
        Key::F(n) => format!("F{n}"),
    };
    out.push_str(&key);
    Some(out)
}

/// The X keysym name of a character key (`n`, `1`, `comma`), as GTK
/// accelerators write it.
fn keysym_name(c: char) -> Option<String> {
    if c.is_ascii_alphanumeric() {
        return Some(c.to_string());
    }
    Some(
        match c {
            '+' => "plus",
            '-' => "minus",
            '=' => "equal",
            ',' => "comma",
            '.' => "period",
            '/' => "slash",
            '\\' => "backslash",
            ';' => "semicolon",
            '\'' => "apostrophe",
            '`' => "grave",
            ' ' => "space",
            '[' => "bracketleft",
            ']' => "bracketright",
            _ => return None,
        }
        .to_owned(),
    )
}

/// A role's label, for an item that has none.
fn role_label(role: MenuRole) -> &'static str {
    match role {
        MenuRole::Quit => "Quit",
        MenuRole::Close => "Close",
        MenuRole::Minimize => "Minimize",
        MenuRole::Zoom => "Zoom",
        MenuRole::ToggleFullScreen => "Full Screen",
        MenuRole::Undo => "Undo",
        MenuRole::Redo => "Redo",
        MenuRole::Cut => "Cut",
        MenuRole::Copy => "Copy",
        MenuRole::Paste => "Paste",
        MenuRole::SelectAll => "Select All",
        _ => "",
    }
}

/// Entry `id`'s layout, `depth` levels of children deep (-1: all).
pub(crate) fn layout(entries: &[Entry], id: i32, depth: i32) -> glib::Variant {
    let props = match id {
        0 => {
            let dict = glib::VariantDict::new(None);
            dict.insert("children-display", "submenu");
            dict.end()
        }
        _ => entries
            .get(id as usize - 1)
            .map_or_else(|| glib::VariantDict::new(None).end(), |e| e.props.clone()),
    };
    let children: Vec<glib::Variant> = if depth == 0 {
        Vec::new()
    } else {
        entries
            .iter()
            .enumerate()
            .filter(|(_, e)| e.parent == id)
            .map(|(i, _)| layout(entries, i as i32 + 1, depth - 1).to_variant())
            .collect()
    };
    glib::Variant::tuple_from_iter([
        id.to_variant(),
        props,
        glib::Variant::array_from_iter_with_type(glib::VariantTy::VARIANT, children),
    ])
}

pub(crate) fn menu_property(name: &str) -> glib::Variant {
    match name {
        "Version" => 3u32.to_variant(),
        "TextDirection" => "ltr".to_variant(),
        "Status" => "normal".to_variant(),
        "IconThemePath" => Vec::<String>::new().to_variant(),
        _ => "".to_variant(),
    }
}

/// Answers a `com.canonical.dbusmenu` call on `entries` (at `revision`);
/// `clicked` hears each entry chosen (call it back out of the bus call).
pub(crate) fn dbusmenu_call(
    entries: &[Entry],
    revision: u32,
    method: &str,
    params: &glib::Variant,
    clicked: &mut dyn FnMut(i32),
) -> Option<glib::Variant> {
    let entry = |id: i32| entries.get(usize::try_from(id).ok()?.checked_sub(1)?);
    match method {
        "GetLayout" => {
            let (parent, depth, _) = params.get::<(i32, i32, Vec<String>)>()?;
            Some(glib::Variant::tuple_from_iter([
                revision.to_variant(),
                layout(entries, parent, depth),
            ]))
        }
        "GetGroupProperties" => {
            let (ids, _) = params.get::<(Vec<i32>, Vec<String>)>()?;
            let found = ids.into_iter().filter_map(|id| {
                let e = entry(id)?;
                Some(glib::Variant::tuple_from_iter([
                    id.to_variant(),
                    e.props.clone(),
                ]))
            });
            let ty = glib::VariantTy::new("(ia{sv})").expect("a valid type");
            Some(glib::Variant::tuple_from_iter([
                glib::Variant::array_from_iter_with_type(ty, found),
            ]))
        }
        "GetProperty" => {
            let (id, name) = params.get::<(i32, String)>()?;
            let value = entry(id)
                .and_then(|e| glib::VariantDict::new(Some(&e.props)).lookup_value(&name, None));
            Some((value.unwrap_or_else(|| "".to_variant()),).to_variant())
        }
        "Event" => {
            let (id, event, _, _) = params.get::<(i32, String, glib::Variant, u32)>()?;
            if event == "clicked" {
                clicked(id);
            }
            None
        }
        "EventGroup" => {
            let events = params.child_value(0);
            for event in events.iter() {
                if let (Some(id), Some(name)) = (
                    event.child_value(0).get::<i32>(),
                    event.child_value(1).get::<String>(),
                ) && name == "clicked"
                {
                    clicked(id);
                }
            }
            Some((Vec::<i32>::new(),).to_variant())
        }
        "AboutToShow" => Some((false,).to_variant()),
        "AboutToShowGroup" => Some((Vec::<i32>::new(), Vec::<i32>::new()).to_variant()),
        _ => None,
    }
}
