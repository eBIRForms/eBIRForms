//! Batch oracle/native PDF pixel comparison for the fidelity gate.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use bir_pdf_compare::{CompareOptions, CompareReport, compare_pdf_files};
use serde::Serialize;

#[derive(Serialize)]
struct SampleResult {
    kind: String,
    stem: String,
    slug: String,
    expected_pages: Option<usize>,
    reference_pdf: String,
    native_pdf: String,
    report: Option<CompareReport>,
    error: Option<String>,
    pass: bool,
}

#[derive(Serialize)]
struct ControlResult {
    kind: String,
    control: String,
    reference_stem: String,
    native_stem: String,
    expected_pass: bool,
    comparison_pass: bool,
    rejected: bool,
    report: Option<CompareReport>,
    error: Option<String>,
}

struct ControlJob {
    kind: &'static str,
    oracle_dir: PathBuf,
    native_dir: PathBuf,
    reference_artifact: serde_json::Value,
    native_artifact: serde_json::Value,
}

struct Job {
    order: usize,
    kind: &'static str,
    oracle_dir: PathBuf,
    native_dir: PathBuf,
    artifact: serde_json::Value,
}

fn artifacts(manifest_path: &Path) -> Vec<serde_json::Value> {
    let manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(manifest_path).expect("read oracle manifest"))
            .expect("parse oracle manifest");
    manifest["artifacts"]
        .as_array()
        .expect("oracle artifacts")
        .clone()
}

fn compare_one(job: &Job, options: CompareOptions) -> SampleResult {
    let artifact = &job.artifact;
    let stem = artifact["stem"].as_str().expect("artifact stem").to_owned();
    let slug = artifact["slug"].as_str().expect("artifact slug").to_owned();
    let pdf_file = artifact["pdf_file"]
        .as_str()
        .expect("artifact pdf_file")
        .to_owned();
    let expected_pages = artifact["pages"].as_u64().map(|pages| pages as usize);
    let reference = job.oracle_dir.join(&pdf_file);
    let native = job.native_dir.join(format!("{stem}.pdf"));
    let mut result = SampleResult {
        kind: job.kind.to_owned(),
        stem,
        slug,
        expected_pages,
        reference_pdf: reference.display().to_string(),
        native_pdf: native.display().to_string(),
        report: None,
        error: None,
        pass: false,
    };
    if !native.exists() {
        result.error = Some("native PDF is missing".to_owned());
        return result;
    }
    match compare_pdf_files(
        &reference.to_string_lossy(),
        &native.to_string_lossy(),
        options,
    ) {
        Ok(report) => {
            result.pass = report.pass;
            result.report = Some(report);
        }
        Err(error) => {
            result.error = Some(error.to_string());
        }
    }
    result
}

fn wrong_form_pair(
    artifacts: &[serde_json::Value],
) -> Option<(serde_json::Value, serde_json::Value)> {
    let mut selected: Vec<serde_json::Value> = Vec::new();
    for artifact in artifacts {
        if artifact["pages"].as_u64() != Some(1) {
            continue;
        }
        let slug = artifact["slug"].as_str().expect("artifact slug");
        if selected
            .iter()
            .any(|existing| existing["slug"].as_str() == Some(slug))
        {
            continue;
        }
        selected.push(artifact.clone());
        if selected.len() == 2 {
            break;
        }
    }
    if selected.len() == 2 {
        Some((selected[0].clone(), selected[1].clone()))
    } else {
        None
    }
}

fn compare_wrong_form_control(job: &ControlJob, options: CompareOptions) -> ControlResult {
    let reference_stem = job.reference_artifact["stem"]
        .as_str()
        .expect("control reference stem")
        .to_owned();
    let native_stem = job.native_artifact["stem"]
        .as_str()
        .expect("control native stem")
        .to_owned();
    let reference_pdf = job.oracle_dir.join(
        job.reference_artifact["pdf_file"]
            .as_str()
            .expect("control reference pdf_file"),
    );
    let native_pdf = job.native_dir.join(format!("{native_stem}.pdf"));
    let mut result = ControlResult {
        kind: job.kind.to_owned(),
        control: "wrong-form".to_owned(),
        reference_stem,
        native_stem,
        expected_pass: false,
        comparison_pass: false,
        rejected: false,
        report: None,
        error: None,
    };
    match compare_pdf_files(
        &reference_pdf.to_string_lossy(),
        &native_pdf.to_string_lossy(),
        options,
    ) {
        Ok(report) => {
            result.comparison_pass = report.pass;
            result.rejected = !report.pass;
            result.report = Some(report);
        }
        Err(error) => {
            result.error = Some(error.to_string());
        }
    }
    eprintln!(
        "{} wrong-form control {} vs {}: rejected={} error={:?}",
        result.kind, result.reference_stem, result.native_stem, result.rejected, result.error
    );
    result
}

fn compare_controls(jobs: &[ControlJob], options: CompareOptions) -> Vec<ControlResult> {
    std::thread::scope(|scope| {
        let handles: Vec<_> = jobs
            .iter()
            .map(|job| scope.spawn(move || compare_wrong_form_control(job, options)))
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().expect("control worker panicked"))
            .collect()
    })
}

fn compare_all(jobs: &[Job], options: CompareOptions) -> Vec<SampleResult> {
    if jobs.is_empty() {
        return Vec::new();
    }
    let available = std::thread::available_parallelism()
        .map(|count| count.get())
        .unwrap_or(1);
    let configured = std::env::var("FIDELITY_SAMPLE_WORKERS")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|count| *count > 0)
        .unwrap_or_else(|| available.min(16));
    let workers = configured.min(jobs.len());
    let next = AtomicUsize::new(0);
    let mut indexed = Vec::new();
    std::thread::scope(|scope| {
        let mut handles = Vec::new();
        for _ in 0..workers {
            handles.push(scope.spawn(|| {
                let mut local = Vec::new();
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    if index >= jobs.len() {
                        break;
                    }
                    let result = compare_one(&jobs[index], options);
                    let pages = result
                        .report
                        .as_ref()
                        .map(|report| report.pages.len())
                        .unwrap_or(0);
                    eprintln!(
                        "{} {}: pages={pages} pass={} error={:?}",
                        result.kind, result.stem, result.pass, result.error
                    );
                    local.push((jobs[index].order, result));
                }
                local
            }));
        }
        for handle in handles {
            indexed.extend(handle.join().expect("sample worker panicked"));
        }
    });
    indexed.sort_by_key(|(index, _)| *index);
    indexed
        .into_iter()
        .map(|(_, result)| result)
        .collect::<Vec<_>>()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !(3..=5).contains(&args.len()) {
        eprintln!(
            "usage: fidelity_pixel_batch ORACLE_MEDIA_DIR NATIVE_DIR REPORT_JSON [BLANK_DIR] [FILLED_DIR]\n\
             ORACLE_MEDIA_DIR contains the oracle directories; NATIVE_DIR contains blank/ and filled/\n\
             FIDELITY_SAMPLE_WORKERS overrides the default sample parallelism of min(cpu, 16)"
        );
        std::process::exit(2);
    }
    let oracle_media = PathBuf::from(&args[0]);
    let native_root = PathBuf::from(&args[1]);
    let report_path = PathBuf::from(&args[2]);
    let options = CompareOptions {
        subpixel_steps: 8,
        metrics_workers: 1,
        ..CompareOptions::default()
    };

    let mut jobs = Vec::new();
    let mut control_jobs = Vec::new();
    let blank_oracle_name = args.get(3).map_or("blank-oracle", String::as_str);
    let filled_oracle_name = args.get(4).map_or("filled-v2", String::as_str);
    let kinds = [
        ("blank", blank_oracle_name, "blank"),
        ("filled", filled_oracle_name, "filled"),
    ];
    let mut control_counts =
        std::collections::BTreeMap::from([("blank", 0usize), ("filled", 0usize)]);
    for (kind, oracle_name, native_name) in kinds {
        let oracle_dir = oracle_media.join(oracle_name);
        let native_dir = native_root.join(native_name);
        let kind_artifacts = artifacts(&oracle_dir.join("manifest.json"));
        if let Some((reference_artifact, native_artifact)) = wrong_form_pair(&kind_artifacts) {
            control_counts.insert(kind, control_counts[kind] + 1);
            control_jobs.push(ControlJob {
                kind,
                oracle_dir: oracle_dir.clone(),
                native_dir: native_dir.clone(),
                reference_artifact,
                native_artifact,
            });
        }
        for artifact in kind_artifacts {
            jobs.push(Job {
                order: jobs.len(),
                kind,
                oracle_dir: oracle_dir.clone(),
                native_dir: native_dir.clone(),
                artifact,
            });
        }
    }

    jobs.sort_by_key(|job| std::cmp::Reverse(job.artifact["pages"].as_u64().unwrap_or(0)));
    let samples = compare_all(&jobs, options);
    let controls = compare_controls(&control_jobs, options);
    let controls_rejected = controls.iter().filter(|control| control.rejected).count();
    let sample_count = samples.len();
    let passing_samples = samples.iter().filter(|sample| sample.pass).count();
    let page_count: usize = samples
        .iter()
        .filter_map(|sample| sample.report.as_ref())
        .map(|report| report.pages.len())
        .sum();
    let passing_pages: usize = samples
        .iter()
        .filter_map(|sample| sample.report.as_ref())
        .flat_map(|report| report.pages.iter())
        .filter(|page| page.pass)
        .count();
    let missing_control_kinds: Vec<_> = control_counts
        .iter()
        .filter_map(|(kind, count)| (*count == 0).then_some(*kind))
        .collect();
    let output = serde_json::json!({
        "options": options,
        "samples_total": sample_count,
        "samples_pass": passing_samples,
        "pages_total": page_count,
        "pages_pass": passing_pages,
        "controls_total": controls.len(),
        "controls_rejected": controls_rejected,
        "missing_control_kinds": missing_control_kinds,
        "controls": controls,
        "samples": samples,
    });
    std::fs::write(&report_path, serde_json::to_vec_pretty(&output).unwrap())
        .expect("write pixel report");
    println!(
        "pixel samples {passing_samples}/{sample_count} pass; pages {passing_pages}/{page_count} pass; wrong-form controls rejected {controls_rejected}/{}",
        controls.len()
    );
    if passing_samples != sample_count
        || controls_rejected != controls.len()
        || !missing_control_kinds.is_empty()
    {
        std::process::exit(1);
    }
}
