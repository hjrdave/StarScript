//! The Landmass Wizard re-rolls its preview each time a setting or the seed changes, so one
//! generation on a default-size Map should take well under a frame or two. Criterion posts
//! the trend for the smallest and largest feature scales, which trace the most and the fewest
//! coasts.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use std::hint::black_box;

use criterion::Criterion;
use starscript_core::Rect;
use starscript_core::land::{LandForm, LandmassWizard};

fn main() {
    let mut criterion = Criterion::default().configure_from_args();
    for (name, scale) in [("small_features", 0.0), ("large_features", 1.0)] {
        let mut seed = 0;
        criterion.bench_function(&format!("landmass_wizard_{name}"), |b| {
            b.iter(|| {
                seed += 1;
                let wizard = LandmassWizard {
                    form: LandForm::Continent,
                    land: 0.4,
                    scale,
                    seed,
                    area: Rect {
                        min: [0.0, 0.0],
                        max: [1920.0, 1080.0],
                    },
                };
                black_box(wizard.generate())
            });
        });
    }
    criterion.final_summary();
}
