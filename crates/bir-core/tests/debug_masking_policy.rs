use regex::Regex;
use std::path::{Path, PathBuf};

fn rust_files(root: &Path, files: &mut Vec<PathBuf>) {
    if !root.exists() {
        return;
    }
    for entry in std::fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, files);
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
            files.push(path);
        }
    }
}

fn type_blocks(source: &str) -> Vec<(String, String, String, bool)> {
    let re = Regex::new(
        r"(?s)#\s*\[\s*derive\s*\(([^\]]*?)\)\s*\]\s*(?:#\[[^\n]+\]\s*)*(?:pub\s*(?:\([^)]*\)\s*)?)?(?:struct|enum)\s+([A-Z][A-Za-z0-9_]*)[^\{;]*\{",
    )
    .unwrap();
    let mut blocks = Vec::new();
    for captures in re.captures_iter(source) {
        let whole = captures.get(0).unwrap();
        let mut depth = 1usize;
        let mut end = whole.end();
        for (at, ch) in source
            .char_indices()
            .skip_while(|(at, _)| *at < whole.end())
        {
            if ch == '{' {
                depth += 1;
            } else if ch == '}' {
                depth -= 1;
                if depth == 0 {
                    end = at;
                    break;
                }
            }
        }
        blocks.push((
            captures[2].to_string(),
            captures[1].to_string(),
            source[whole.end()..end].to_string(),
            false,
        ));
    }

    let tuple_re = Regex::new(
        r"(?s)#\s*\[\s*derive\s*\(([^\]]*?)\)\s*\]\s*(?:#\[[^\n]+\]\s*)*(?:pub\s*(?:\([^)]*\)\s*)?)?struct\s+([A-Z][A-Za-z0-9_]*)\s*\(([^;\{]*?)\)\s*;",
    )
    .unwrap();
    for captures in tuple_re.captures_iter(source) {
        blocks.push((
            captures[2].to_string(),
            captures[1].to_string(),
            captures[3].to_string(),
            true,
        ));
    }
    blocks
}

#[test]
fn taxpayer_pii_types_never_derive_debug() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let workspace = manifest.parent().unwrap().parent().unwrap();
    let mut files = Vec::new();
    rust_files(&workspace.join("crates"), &mut files);
    rust_files(&workspace.join("nsh/src"), &mut files);
    files.sort();

    let sensitive = Regex::new(
        r"(?m)^\s*(?:pub\s+)?(?:name|address|seller|buyer|tin|tin_root|[A-Za-z_][A-Za-z0-9_]*_tin|taxpayer_name|[A-Za-z_][A-Za-z0-9_]*_name|registered_name|trade_name|first_name|last_name|full_name|registered_address|[A-Za-z_][A-Za-z0-9_]*_address|contact_number|email|[A-Za-z_][A-Za-z0-9_]*_email|line_of_business|zip_code|phone|[A-Za-z_][A-Za-z0-9_]*_phone)\s*:",
    )
    .unwrap();
    let taxpayer_name_only = [
        "TaxpayerUpdate",
        "GroupingReview",
        "NewBranch",
        "BranchUpdate",
        "BranchSettings",
    ];
    let operational_exemptions: [(&str, &str); 29] = [
        ("crates/bir-core/src/schema.rs", "FormField"),
        ("crates/bir-core/src/reference.rs", "Region"),
        ("crates/bir-core/src/reference.rs", "Province"),
        ("crates/bir-core/src/reference.rs", "City"),
        ("crates/bir-core/src/official_holidays.rs", "Holiday"),
        ("crates/bir-core/src/calendar_rules.rs", "NonWorkingDay"),
        ("crates/bir-core/src/tax_profile/setups.rs", "Setup"),
        ("crates/bir-mcp/src/tools.rs", "HostCall"),
        ("crates/bir-submit/src/ios_storage.rs", "Item"),
        ("crates/bir-core/src/transport.rs", "TransportError"),
        ("crates/bir-core/src/rooms.rs", "RoomError"),
        ("crates/bir-core/src/email_sign_in.rs", "EmailError"),
        ("crates/bir-core/src/mock_account.rs", "MockOptions"),
        (
            "crates/bir-core/src/official_import.rs",
            "OfficialImportError",
        ),
        ("crates/bir-core/src/db/mod.rs", "DbError"),
        ("crates/bir-core/src/db/mod.rs", "Job"),
        ("nsh/src/lib.rs", "HostFunction"),
        ("nsh/src/lib.rs", "DoorStatus"),
        ("nsh/src/agent.rs", "AgentStatus"),
        ("nsh/src/print.rs", "PageInfo"),
        ("crates/bir-core/src/forms/queueable.rs", "TestForm"),
        (
            "crates/bir-core/src/forms/form_2200an.rs",
            "Form2200ANOtherGood",
        ),
        ("crates/bir-submit/src/client.rs", "SubmitConfig"),
        ("crates/bir-print/src/html_output.rs", "HtmlOutputError"),
        ("crates/bir-core/src/profile.rs", "CorDocumentRef"),
        (
            "crates/bir-core/src/calendar_rules.rs",
            "ResolvedTaxDeadline",
        ),
        ("crates/bir-core/src/forms/kept_text.rs", "Draft"),
        // Blank-sheet geometry and input keys describe where a value would go;
        // they never carry the taxpayer value itself.
        ("crates/bir-sheet/src/model.rs", "CellData"),
        ("crates/bir-sheet/src/model.rs", "InputData"),
    ];

    let mut offenders = Vec::new();
    for path in files {
        let source = std::fs::read_to_string(&path).unwrap();
        let path_text = path.to_string_lossy().replace('\\', "/");
        for (name, derive, body, is_tuple) in type_blocks(&source) {
            if !derive.contains("Debug")
                || operational_exemptions
                    .iter()
                    .any(|(file, ty)| *ty == name && path_text.ends_with(file))
            {
                continue;
            }
            let tuple_sensitive = is_tuple
                && Regex::new(r"(?i)token|secret|credential|tin|name|email|address|phone")
                    .unwrap()
                    .is_match(&name);
            if sensitive.is_match(&body)
                || taxpayer_name_only.contains(&name.as_str())
                || tuple_sensitive
            {
                offenders.push(format!("{}:{name}", path.display()));
            }
        }
    }
    offenders.sort();
    offenders.dedup();
    assert!(
        offenders.is_empty(),
        "taxpayer PII types must use manual masked Debug or no Debug:\n{}",
        offenders.join("\n")
    );
}
