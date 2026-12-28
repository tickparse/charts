// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Devraj Mahar (Tickparse). Additional terms apply; see NOTICE.

//! charts_wasm — browser host shell.
//!
//! Phase 0: a real chart pipeline end to end — `charts_core` scales -> candle geometry ->
//! WebGPU quads. The JS side (packages/charts, examples/web_demo) owns DOM events and calls
//! the exported gesture methods; rendering happens on demand via `render()`.

#[cfg(any(target_arch = "wasm32", test))]
mod backend_policy;
#[cfg(any(target_arch = "wasm32", test))]
mod color_policy;
// Pure JSON→Prim decoder for pane-primitive command buffers (plugin platform Phase C-a);
// compiled for the host target too so its tests run outside the browser.
#[cfg(any(target_arch = "wasm32", test))]
mod prim_decode;
// Pure custom-series item alignment (plugin platform Phase C-c); compiled for the host target
// too so its tests run outside the browser.
#[cfg(any(target_arch = "wasm32", test))]
mod custom_align;
// Pure text-run cache + placement math for the WebGPU `Prim::Text` path; compiled for the host
// target too so the LRU/placement tests run outside the browser.
#[cfg(any(target_arch = "wasm32", test))]
mod text_cache;
// Rolling last-frame telemetry behind `chart_api.frame_stats()`; compiled for the host target
// too so the record/encoding tests run outside the browser.
#[cfg(any(target_arch = "wasm32", test))]
mod telemetry;
// Pure ring-buffer layout/drain math for `series_api.set_ring_source`; compiled for the host
// target too, because wrap, overrun and cursor-overflow are the cases worth testing off-browser.
#[cfg(any(target_arch = "wasm32", test))]
mod ring_source;
// Image-run admission is pure; exercise its zero-opacity skip on the host without a GPU device.
#[cfg(test)]
#[path = "chart/image_runs.rs"]
mod image_runs;

// Pure device-pixel canvas sizing; compiled for the host target too so its rounding tests run
// outside the browser.
#[cfg(any(target_arch = "wasm32", test))]
mod device_viewport;
#[cfg(any(target_arch = "wasm32", test))]
mod license;

#[cfg(target_arch = "wasm32")]
mod canvas2d_target;
#[cfg(target_arch = "wasm32")]
mod chart;
#[cfg(target_arch = "wasm32")]
mod workspace;

#[cfg(target_arch = "wasm32")]
pub use chart::{Chart, create_chart};
#[cfg(target_arch = "wasm32")]
pub use license::license_notice;
#[cfg(target_arch = "wasm32")]
pub use workspace::ChartWorkspace;

/// Whether this module is the complete build. The package records it at initialization to report
/// the loaded build and to reject complete-only families in the standard build.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn build_includes_complete_families() -> bool {
    charts_engine::ChartEngine::build_includes_complete_families()
}

/// Native study identifiers supported by the loaded module.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn supported_studies() -> Vec<String> {
    charts_engine::IndicatorKind::BUILT_INS
        .iter()
        .map(|&kind| kind.to_owned())
        .collect()
}

/// Synthetic price transform identifiers supported by the loaded module.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn supported_transforms() -> Vec<String> {
    charts_engine::SyntheticBarOptions::KINDS
        .iter()
        .map(|&kind| kind.to_owned())
        .collect()
}

/// Every shortcut action id the engine knows, so hosts can validate options before a chart exists.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn supported_shortcuts() -> Vec<String> {
    charts_engine::ShortcutAction::ALL
        .iter()
        .map(|action| action.id().to_owned())
        .collect()
}

#[cfg(test)]
mod build_variant_tests {
    // Workspace builds may enable the engine feature directly (as Rust hosts do), so only the
    // forwarding direction is an invariant of this crate.
    #[test]
    fn complete_feature_reaches_the_engine() {
        if cfg!(feature = "complete") {
            assert!(charts_engine::ChartEngine::build_includes_complete_families());
        }
    }
}
