//! The app's main window title for `os_login::APP_WINDOW_TITLE` (PLAN W4): nsh.json `window.title`, the value the kit
//! gives the main window, read once at build time so there is no second copy of the string. A missing or empty title
//! stops the build: an empty one would match no window and silently make Windows Hello unavailable for everyone.

use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=nsh.json");
    let manifest_dir =
        std::env::var_os("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR");
    let path = Path::new(&manifest_dir).join("nsh.json");
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|_| panic!("reading {}", path.display()));
    let config: serde_json::Value = serde_json::from_str(&text)
        .unwrap_or_else(|_| panic!("parsing {}", path.display()));
    let title = config
        .pointer("/window/title")
        .and_then(serde_json::Value::as_str)
        .filter(|title| !title.trim().is_empty() && !title.contains(['\n', '\r']))
        .unwrap_or_else(|| {
            panic!(
                "{} needs window.title: a non-empty, one-line string",
                path.display()
            )
        });
    let face_id = config
        .pointer("/ios/infoPlist/NSFaceIDUsageDescription")
        .and_then(serde_json::Value::as_str)
        .filter(|sentence| !sentence.trim().is_empty() && !sentence.contains(['\n', '\r']));
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os == "ios" && face_id.is_none() {
        panic!(
            "{} needs ios.infoPlist.NSFaceIDUsageDescription: a non-empty, one-line Face ID usage sentence",
            path.display()
        );
    }
    println!("cargo:rustc-env=APP_WINDOW_TITLE={title}");
    if target_os == "android" {
        build_android_print_adapter(Path::new(&manifest_dir));
    }
    generate_canvas_forms(Path::new(&manifest_dir));
    generate_canvas_form_tests(Path::new(&manifest_dir));
}

include!("canvas_forms_validate.rs");

/// Builds the one Java class Android printing needs: a `PrintDocumentAdapter` subclass cannot be
/// supplied from Rust alone because it is an abstract class, not an interface. NSH packages the jar
/// named by `nsh.json` after the Rust build, so writing this artifact here is what lets both
/// `nsh run --target android` and `nsh package --target android` carry it without a manual step.
fn build_android_print_adapter(manifest_dir: &Path) {
    let source = manifest_dir
        .join("android/src/com/buwiz/ebirforms/print/NativePdfPrintDocumentAdapter.java");
    println!("cargo:rerun-if-changed={}", source.display());
    let out_dir = std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR");
    let classes = Path::new(&out_dir).join("android-print-classes");
    let _ = std::fs::remove_dir_all(&classes);
    std::fs::create_dir_all(&classes).expect("creating the Android print classes folder");
    let sdk = std::env::var_os("ANDROID_HOME")
        .or_else(|| std::env::var_os("ANDROID_SDK_ROOT"))
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| Path::new(&home).join("Android/Sdk")))
        .expect("ANDROID_HOME or ANDROID_SDK_ROOT must name the Android SDK");
    let android_jar = sdk.join("platforms/android-35/android.jar");
    if !android_jar.is_file() {
        panic!(
            "{} is missing: install Android platform 35",
            android_jar.display()
        );
    }
    let javac = std::process::Command::new("javac")
        .arg("--release")
        .arg("11")
        .arg("-classpath")
        .arg(&android_jar)
        .arg("-d")
        .arg(&classes)
        .arg(&source)
        .output()
        .expect("starting javac for the Android print adapter");
    if !javac.status.success() {
        panic!(
            "javac failed for {}:\n{}",
            source.display(),
            String::from_utf8_lossy(&javac.stderr)
        );
    }
    let libs = manifest_dir.join(".nsh/android/libs");
    std::fs::create_dir_all(&libs).expect("creating nsh/.nsh/android/libs");
    let jar_path = libs.join("native-pdf-print.jar");
    let jar = std::process::Command::new("jar")
        .arg("cf")
        .arg(&jar_path)
        .arg("-C")
        .arg(&classes)
        .arg(".")
        .output()
        .expect("starting jar for the Android print adapter");
    if !jar.status.success() {
        panic!(
            "jar failed for {}:\n{}",
            jar_path.display(),
            String::from_utf8_lossy(&jar.stderr)
        );
    }
}

/// Generates `$OUT_DIR/canvas_forms.rs` from the files in `nsh/canvas-forms/` in sorted order so each
/// form branch adds only its own file instead of editing a shared line in `src/print.rs`.
/// Dot-files (such as `.DS_Store`) are skipped; the directory `rerun-if-changed` still fires on them,
/// which is harmless.
fn generate_canvas_forms(manifest_dir: &Path) {
    let dir = manifest_dir.join("canvas-forms");
    println!("cargo:rerun-if-changed=canvas_forms_validate.rs");
    println!("cargo:rerun-if-changed=canvas-forms");
    let entries = std::fs::read_dir(&dir).expect("reading nsh/canvas-forms");
    let mut raw_names = Vec::new();
    for entry in entries {
        let entry = entry.expect("reading an entry in nsh/canvas-forms");
        let file = entry
            .file_name()
            .into_string()
            .unwrap_or_else(|raw| panic!("non-UTF-8 entry in {}: {:?}", dir.display(), raw));
        if file.starts_with('.') {
            continue;
        }
        let path = entry.path();
        if !path.is_file() {
            panic!("{} must be a regular file", path.display());
        }
        println!("cargo:rerun-if-changed=canvas-forms/{file}");
        raw_names.push(file);
    }
    let forms = validate_canvas_form_names(&raw_names).expect("invalid nsh/canvas-forms");
    let out_dir = std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR");
    let out_path = Path::new(&out_dir).join("canvas_forms.rs");
    let mut body = String::from(
        "// Generated by nsh/build.rs from nsh/canvas-forms/ in sorted order.\n\
         const CANVAS_FORMS: &[&str] = &[\n",
    );
    for form in &forms {
        body.push_str(&format!("    {form:?},\n"));
    }
    body.push_str("];\n");
    std::fs::write(&out_path, body).expect("writing the generated canvas form list");
}

/// Generates `$OUT_DIR/canvas_form_tests.rs` from `nsh/canvas-form-tests/` in sorted order so each
/// form branch adds only its own `<form>.rs` test file instead of appending to `src/sheetdoc.rs`.
/// Dot-files are skipped as in `canvas-forms`; every other entry must be a regular `<form>.rs` file.
fn generate_canvas_form_tests(manifest_dir: &Path) {
    let dir = manifest_dir.join("canvas-form-tests");
    println!("cargo:rerun-if-changed=canvas-form-tests");
    let entries = std::fs::read_dir(&dir).expect("reading nsh/canvas-form-tests");
    let mut stems = Vec::new();
    for entry in entries {
        let entry = entry.expect("reading an entry in nsh/canvas-form-tests");
        let file = entry
            .file_name()
            .into_string()
            .unwrap_or_else(|raw| panic!("non-UTF-8 entry in {}: {:?}", dir.display(), raw));
        if file.starts_with('.') {
            continue;
        }
        let path = entry.path();
        if !path.is_file() {
            panic!("{} must be a regular file", path.display());
        }
        let stem = file
            .strip_suffix(".rs")
            .unwrap_or_else(|| panic!("canvas form test {file} is not <form>.rs"));
        println!("cargo:rerun-if-changed=canvas-form-tests/{file}");
        stems.push(stem.to_owned());
    }
    let forms = validate_canvas_form_names(&stems).expect("invalid nsh/canvas-form-tests");
    let out_dir = std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR");
    let out_path = Path::new(&out_dir).join("canvas_form_tests.rs");
    let mut body = String::from(
        "// Generated by nsh/build.rs from nsh/canvas-form-tests/ in sorted order.\n\
         #[test]\n\
         fn generated_canvas_form_test_list_compiles() {}\n",
    );
    for form in &forms {
        body.push_str(&format!(
            "include!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/canvas-form-tests/{form}.rs\"));\n"
        ));
    }
    std::fs::write(&out_path, body).expect("writing the generated canvas form test list");
}
