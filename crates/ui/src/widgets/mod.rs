pub mod spatial_radar;
pub mod spectrum_visualizer;

pub use spatial_radar::{SpatialRadarResponse, SpatialRadarWidget};
pub use spectrum_visualizer::SpectrumVisualizerWidget;

/// The transport shortcuts run before widgets draw. Remember which focused
/// canvas uses arrows so one key cannot both edit audio and seek a track.
pub(crate) fn canvas_keys(response: &eframe::egui::Response) {
    use eframe::egui;
    if response.clicked() || response.drag_started() {
        response.request_focus();
    }
    if response.has_focus() && response.enabled() {
        response.ctx.memory_mut(|m| {
            m.set_focus_lock_filter(
                response.id,
                egui::EventFilter {
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    ..Default::default()
                },
            )
        });
        response
            .ctx
            .data_mut(|d| d.insert_temp(response.id.with("canvas_keys"), true));
    }
}
