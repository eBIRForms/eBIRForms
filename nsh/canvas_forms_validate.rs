/// Validates and sorts `nsh/canvas-forms/` filenames into deterministic form codes.
/// Dot-files (such as `.DS_Store`) are skipped. Rejects case-folded collisions (so `2551q` next to
/// `2551Q` fails on every OS) and any name outside uppercase ASCII letters and digits.
fn validate_canvas_form_names<I, S>(names: I) -> Result<Vec<String>, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut seen = std::collections::HashMap::<String, String>::new();
    let mut forms = Vec::new();
    for raw in names {
        let name = raw.as_ref();
        if name.starts_with('.') {
            continue;
        }
        let folded = name.to_ascii_uppercase();
        if let Some(prev) = seen.insert(folded, name.to_owned()) {
            return Err(format!(
                "case-folded form code collision: {prev:?} and {name:?}"
            ));
        }
        if name.is_empty()
            || !name
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        {
            return Err(format!(
                "invalid form code filename {name:?} (uppercase ASCII letters and digits only)"
            ));
        }
        forms.push(name.to_owned());
    }
    forms.sort();
    Ok(forms)
}
