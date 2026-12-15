//! Capture redirects process-wide C stdio; keep this test in its own binary.
use ba_commands::handlers::render_console::{run_captured, strict};
use serde_json::json;
use tear_pbt::prelude::*;

#[tear_pbt::test(profile = "pr")]
#[allow(clippy::result_large_err)] // run_captured returns the production CommandError.
fn shadow_policy() {
    property(r#gen::i32_range(1..=250), |_, frame| {
        for severe in [false, true] {
            let report = run_captured(|| {
                let line = if severe {
                    c"Error: Shadow buffer full (8100 pages requested, 4096 available)"
                } else {
                    c"Warning: ordinary diagnostic"
                };
                // SAFETY: puts reads the static, NUL-terminated string.
                unsafe {
                    libc::puts(line.as_ptr());
                }
                Ok(json!({"frame":frame,"path":"published.png"}))
            })
            .unwrap();
            let result = strict(report.clone(), &json!({"strict_warnings":true}));
            if severe {
                prop_assert_eq!(report["degraded_warnings"][0]["frame"], frame);
                let error = result.unwrap_err();
                prop_assert!(error.fix_hint.unwrap().contains("Shadow Pool"));
                prop_assert_eq!(error.details.unwrap()["result"], report);
            } else {
                prop_assert_eq!(result.unwrap(), report);
            }
        }
    })
    .runs(5)
    .property_id("P-VIEW-5")
    .seed(0x0510_0229)
    .check();
}
