//! The timing protocol of the guide: a warmup, alternating runs, medians.

use std::time::Duration;

/// The measured runs of each size.
pub const RUNS: usize = 5;

/// The median time of each size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Medians {
    /// At the smaller size.
    pub small: Duration,
    /// At the larger size.
    pub large: Duration,
}

impl Medians {
    /// The larger size's time as a multiple of the smaller's.
    pub fn ratio(&self) -> f64 {
        self.large.as_secs_f64() / self.small.as_secs_f64()
    }
}

/// Times `run` at the smaller (`false`) and the larger (`true`) size.
///
/// One warmup run of each size is discarded, then `RUNS` runs of each alternate small, large,
/// small, large; the result is each size's median. A run that fails ends the measure.
pub fn medians(mut run: impl FnMut(bool) -> Result<Duration, String>) -> Result<Medians, String> {
    run(false)?;
    run(true)?;
    let mut small = Vec::with_capacity(RUNS);
    let mut large = Vec::with_capacity(RUNS);
    for _ in 0..RUNS {
        small.push(run(false)?);
        large.push(run(true)?);
    }
    Ok(Medians {
        small: median(small),
        large: median(large),
    })
}

/// The median of `times`, the upper middle one of an even count; never empty.
fn median(mut times: Vec<Duration>) -> Duration {
    times.sort_unstable();
    times[times.len() / 2]
}

/// Fails when `medians` grow by more than `max_ratio`, naming `at` and the measured ratio.
pub fn within(medians: &Medians, max_ratio: f64, at: &str) -> Result<(), String> {
    if medians.small.is_zero() {
        return Err(format!(
            "{at}: the smaller size ran in no measurable time, so no ratio exists"
        ));
    }
    let ratio = medians.ratio();
    if ratio > max_ratio {
        return Err(format!(
            "{at}: the larger size took {ratio:.2} times as long ({:?} against {:?}), at most \
             {max_ratio} allowed",
            medians.large, medians.small
        ));
    }
    Ok(())
}

#[cfg(test)]
#[path = "measure_tests.rs"]
mod tests;
