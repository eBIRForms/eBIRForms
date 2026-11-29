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

fn type_blocks(source: &str) -> Vec<(String, String, String)> {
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
        r"(?m)^\s*(?:pub\s+)?(?:name|address|tin|tin_root|[A-Za-z_][A-Za-z0-9_]*_tin|taxpayer_name|[A-Za-z_][A-Za-z0-9_]*_name|registered_name|trade_name|first_name|last_name|full_name|registered_address|[A-Za-z_][A-Za-z0-9_]*_address|contact_number|email|[A-Za-z_][A-Za-z0-9_]*_email|line_of_business|zip_code|phone|[A-Za-z_][A-Za-z0-9_]*_phone)\s*:",
    )
    .unwrap();
    let taxpayer_name_only = [
        "TaxpayerUpdate",
        "GroupingReview",
        "NewBranch",
        "BranchUpdate",
        "BranchSettings",
    ];
    let operational_exemptions = [
        "FormField",
        "Region",
        "Province",
        "City",
        "Holiday",
        "NonWorkingDay",
        "Setup",
        "HostCall",
        "Item",
        "TransportError",
        "RoomError",
        "EmailError",
        "MockOptions",
        "OfficialImportError",
        "DbError",
        "Job",
        "HostFunction",
        "DoorStatus",
        "AgentStatus",
        "PageInfo",
        "TestForm",
        "Form2200ANOtherGood",
        "SubmitConfig",
        "HtmlOutputError",
        "CorDocumentRef",
        "ResolvedTaxDeadline",
        "Draft",
    ];

    let mut offenders = Vec::new();
    for path in files {
        let source = std::fs::read_to_string(&path).unwrap();
        for (name, derive, body) in type_blocks(&source) {
            if !derive.contains("Debug") || operational_exemptions.contains(&name.as_str()) {
                continue;
            }
            if sensitive.is_match(&body) || taxpayer_name_only.contains(&name.as_str()) {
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
