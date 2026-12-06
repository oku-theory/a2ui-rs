//! Runs every case of `conformance/core/*.yaml` as one test.

use std::sync::Arc;

use a2ui_conformance::{
    Case, Manifest, Skips, Status, VersionError, handlers, load_suite, upstream_root,
};
use libtest_mimic::{Arguments, Failed, Trial};

fn main() {
    let args = Arguments::from_args();
    let trials = match trials() {
        Ok(trials) => trials,
        Err(message) => vec![Trial::test("harness_setup", move || {
            Err(Failed::from(message.clone()))
        })],
    };
    libtest_mimic::run(&args, trials).exit();
}

fn trials() -> Result<Vec<Trial>, String> {
    let root = upstream_root()?;
    let crate_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let skips = Skips::parse(
        &std::fs::read_to_string(crate_dir.join("skips.toml")).map_err(|err| err.to_string())?,
    )?;
    let manifest = Manifest::from_env()?.map(Arc::new);
    let cases = all_cases(&root)?;
    let versions: Vec<Result<Option<String>, VersionError>> = cases
        .iter()
        .map(|case| case.effective_version(&root))
        .collect();
    let classified: Vec<(&Case, Option<&str>)> = cases
        .iter()
        .zip(&versions)
        .map(|(case, version)| (case, version.as_ref().ok().and_then(|v| v.as_deref())))
        .collect();
    let unused = skips.unused(&classified);
    let mut trials = vec![Trial::test(
        "skips_toml_entries_all_match_a_case",
        move || {
            if unused.is_empty() {
                Ok(())
            } else {
                Err(format!("unused skip entries: {unused:?}").into())
            }
        },
    )];
    let timed: Vec<Case> = cases
        .iter()
        .filter(|case| case.action == "measure_growth")
        .cloned()
        .collect();
    trials.push(Trial::test(
        "measure_growth_cases_are_skipped_unless_timing_is_on",
        move || {
            if timed.len() != 3 {
                return Err(
                    format!("expected 3 measure_growth cases, found {}", timed.len()).into(),
                );
            }
            for case in &timed {
                let skipped = timing_skip(case, false);
                if !skipped.is_some_and(|reason| reason.contains("just perf")) {
                    return Err(format!("{} runs without timing", case.at()).into());
                }
                if let Some(reason) = timing_skip(case, true) {
                    return Err(format!("{} is skipped with timing: {reason}", case.at()).into());
                }
            }
            Ok(())
        },
    ));
    for (case, version) in cases.into_iter().zip(versions) {
        trials.push(trial(case, version, &skips, manifest.clone())?);
    }
    Ok(trials)
}

fn all_cases(root: &std::path::Path) -> Result<Vec<Case>, String> {
    let dir = root.join("conformance/core");
    let mut paths: Vec<_> = std::fs::read_dir(&dir)
        .map_err(|err| format!("{}: {err}", dir.display()))?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "yaml"))
        .collect();
    paths.sort();
    let mut cases = Vec::new();
    for path in paths {
        let file = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| format!("non-UTF-8 file name {}", path.display()))?;
        cases.extend(load_suite(&path, &format!("core/{file}"))?);
    }
    Ok(cases)
}

/// Why a normal run skips the timing case `case`; `timing` is whether `just perf` asks for it.
fn timing_skip(case: &Case, timing: bool) -> Option<String> {
    handlers::growth::skip_reason(case, timing).map(str::to_owned)
}

fn trial(
    case: Case,
    version: Result<Option<String>, VersionError>,
    skips: &Skips,
    manifest: Option<Arc<Manifest>>,
) -> Result<Trial, String> {
    let name = format!("{}::{}", case.suite.trim_end_matches(".yaml"), case.name);
    let reason = match skips.reason_for(&case, &version) {
        Ok(reason) => reason,
        Err(message) => {
            return Ok(Trial::test(name, move || {
                if let Some(manifest) = &manifest {
                    manifest.record(&case.suite, &case.name, Status::Failed, None)?;
                }
                Err(Failed::from(message))
            }));
        }
    };
    let reason = reason.or_else(|| timing_skip(&case, handlers::growth::timing_enabled()));
    if let Some(reason) = reason {
        return skipped(name, &case, &reason, manifest);
    }
    Ok(Trial::test(name, move || {
        let outcome = match handlers::handler(&case.action) {
            Some(run) => run(&case),
            None => Err(format!("Unknown action '{}' in {}", case.action, case.at())),
        };
        if let Some(manifest) = &manifest {
            let status = if outcome.is_ok() {
                Status::Passed
            } else {
                Status::Failed
            };
            manifest.record(&case.suite, &case.name, status, None)?;
        }
        outcome.map_err(Failed::from)
    }))
}

/// The ignored trial of a skipped case, recorded in the manifest.
fn skipped(
    name: String,
    case: &Case,
    reason: &str,
    manifest: Option<Arc<Manifest>>,
) -> Result<Trial, String> {
    if let Some(manifest) = &manifest {
        manifest.record(&case.suite, &case.name, Status::Skipped, Some(reason))?;
    }
    let reason = reason.to_owned();
    Ok(Trial::test(name, move || {
        Err(Failed::from(format!("skipped: {reason}")))
    })
    .with_ignored_flag(true))
}
