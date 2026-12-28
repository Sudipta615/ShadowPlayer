//! Main playback view: now-playing hero, queue and transport layout.

use database::{FavoritesRepo, PlaylistRepo, TrackRepo};
use domain::ids::TrackId;
use domain::models::{SortField, SortOrder, Track};
use eframe::egui::{self, CornerRadius, Stroke, Vec2};
use playback::PlaybackCoordinator;

use crate::components::sidebar::NavItem;
use crate::components::songs_table::{SongsTable, SongsTableAction};
use crate::services::ArtworkService;
use crate::state::{AppState, LibraryState};
use crate::theme::Theme;

#[derive(Default, Debug, Clone)]
pub struct MainViewAction {
    pub switch_nav: Option<NavItem>,
    pub create_playlist: bool,
    pub open_eq_panel: bool,
    /// Some table action changed the visible dataset (sort/favorite/playlist);
    /// rebuild the displayed list for the current tab.
    pub needs_reload: bool,
    /// A track was removed from the library; a full reload is required.
    pub removed_track: bool,
    /// The user asked to edit the rules of a smart playlist.
    pub edit_smart_playlist: Option<domain::ids::PlaylistId>,
    /// The user asked to re-evaluate the smart playlists.
    pub refresh_smart_playlist: bool,
    /// The user asked to organize the current selection.
    pub organize_tracks: Option<Vec<Track>>,
    /// The user asked to auto-tag track(s).
    pub autotag_tracks: Option<Vec<Track>>,
    /// The user asked to fetch missing artwork for track(s).
    pub fetch_artwork_tracks: Option<Vec<Track>>,
    /// A grouped-search chip asked to run a narrower query.
    pub search_query: Option<String>,
    /// The loudness inspector was requested.
    pub open_loudness: bool,
    /// Table preferences changed and should be written to the settings store.
    pub settings_dirty: bool,
    /// The For You chip was clicked; make sure a feed is running.
    pub start_recommendations: bool,
    /// The For You empty state asked to analyze the library.
    pub start_recommendation_analysis: bool,
    /// Explicit signals from the table that should tune the feed.
    pub recommendation_feedback: Vec<crate::state::RecommendationFeedback>,
}

/// Render standard playback view: Foobar2000 Tab Strip + Songs Table
#[allow(clippy::too_many_arguments)]
pub fn render_main_playback_view(
    ui: &mut egui::Ui,
    app_state: &mut AppState,
    library_state: &mut LibraryState,
    coordinator: &mut PlaybackCoordinator,
    artwork_service: &mut ArtworkService,
    current_track: Option<&Track>,
    theme: &Theme,
    track_repo: &TrackRepo,
    playlist_repo: &PlaylistRepo,
    favorites_repo: &FavoritesRepo,
    recommendations_enabled: bool,
    recommendation_loading: bool,
    scanning: bool,
) -> MainViewAction {
    let mut view_action = MainViewAction::default();

    // Grouped search: artists, albums and playlists are first-class results
    // rather than silently discarded while only tracks reach the table.
    if !app_state.library.search_query.trim().is_empty() {
        let result = &library_state.search_result;
        if !result.artists.is_empty() || !result.albums.is_empty() || !result.playlists.is_empty() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(theme.space_sm, 0.0);
                ui.label(
                    egui::RichText::new(tr!("Matches"))
                        .font(crate::theme::font(11.0))
                        .color(theme.text_muted),
                );
                egui::ScrollArea::horizontal()
                    .id_salt("grouped_search_chips")
                    .max_height(30.0)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(theme.space_sm, 0.0);
                            let chip = |ui: &mut egui::Ui, label: String| -> bool {
                                ui.add(
                                    egui::Button::new(
                                        egui::RichText::new(label)
                                            .font(crate::theme::font(11.0))
                                            .color(theme.text_secondary),
                                    )
                                    .fill(theme.bg_pill)
                                    .stroke(Stroke::new(1.0, theme.border_subtle))
                                    .corner_radius(CornerRadius::same(theme.radius_sm)),
                                )
                                .clicked()
                            };
                            // Chips are capped per group for layout, but
                            // never silently: the overflow count is shown
                            // so a truncated group reads as truncated.
                            let chip_cap = 12;
                            for artist in result.artists.iter().take(chip_cap) {
                                if chip(ui, tr_args!("Artist: {artist}", "artist" => artist)) {
                                    view_action.search_query = Some(artist.clone());
                                }
                            }
                            if result.artists.len() > chip_cap {
                                ui.label(
                                    egui::RichText::new(tr_args!(
                                        "+{count} more artists",
                                        "count" => result.artists.len() - chip_cap
                                    ))
                                    .font(crate::theme::font(11.0))
                                    .color(theme.text_muted),
                                );
                            }
                            for album in result.albums.iter().take(chip_cap) {
                                if chip(ui, tr_args!("Album: {album}", "album" => album)) {
                                    view_action.search_query = Some(album.clone());
                                }
                            }
                            if result.albums.len() > chip_cap {
                                ui.label(
                                    egui::RichText::new(tr_args!(
                                        "+{count} more albums",
                                        "count" => result.albums.len() - chip_cap
                                    ))
                                    .font(crate::theme::font(11.0))
                                    .color(theme.text_muted),
                                );
                            }
                            for playlist in result.playlists.iter().take(chip_cap) {
                                if chip(ui, tr_args!("Playlist: {name}", "name" => &playlist.name))
                                {
                                    view_action.switch_nav = Some(NavItem::Playlist(playlist.id));
                                    view_action.search_query = Some(String::new());
                                }
                            }
                            if result.playlists.len() > chip_cap {
                                ui.label(
                                    egui::RichText::new(tr_args!(
                                        "+{count} more playlists",
                                        "count" => result.playlists.len() - chip_cap
                                    ))
                                    .font(crate::theme::font(11.0))
                                    .color(theme.text_muted),
                                );
                            }
                        });
                    });
            });
            ui.add_space(2.0);
        }
    }

    // Dynamic View Header
    match app_state.shell.active_nav {
        NavItem::Favorites => {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(tr!("Favorites"))
                        .font(crate::theme::font(16.0))
                        .strong()
                        .color(theme.accent_warm),
                );
                ui.label(
                    egui::RichText::new(tr_args!("  {count} tracks", "count" => library_state.displayed_tracks.len()))
                    .font(crate::theme::font(12.0))
                    .color(theme.text_muted),
                );
            });
            ui.add_space(4.0);
        }
        NavItem::RecentlyAdded => {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(tr!("Recently Added"))
                        .font(crate::theme::font(16.0))
                        .strong()
                        .color(theme.info),
                );
                ui.label(
                    egui::RichText::new(tr_args!(
                        "  {count} tracks, newest first",
                        "count" => library_state.displayed_tracks.len()
                    ))
                    .font(crate::theme::font(12.0))
                    .color(theme.text_muted),
                );
            });
            ui.add_space(4.0);
        }
        NavItem::RecentlyPlayed => {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(tr!("Recently Played History"))
                        .font(crate::theme::font(16.0))
                        .strong()
                        .color(theme.info),
                );
                ui.label(
                    egui::RichText::new(tr_args!("  {count} tracks", "count" => library_state.displayed_tracks.len()))
                    .font(crate::theme::font(12.0))
                    .color(theme.text_muted),
                );
            });
            ui.add_space(4.0);
        }
        NavItem::MostPlayed => {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(tr!("Most Played Tracks"))
                        .font(crate::theme::font(16.0))
                        .strong()
                        .color(theme.accent_warm),
                );
                ui.label(
                    egui::RichText::new(tr_args!("  {count} tracks", "count" => library_state.displayed_tracks.len()))
                    .font(crate::theme::font(12.0))
                    .color(theme.text_muted),
                );
            });
            ui.add_space(4.0);
        }
        NavItem::SmartPlaylist(sp_id) => {
            let sp = library_state
                .smart_playlists
                .iter()
                .find(|s| s.id == sp_id)
                .cloned();
            let name = sp
                .as_ref()
                .map(|s| s.name.clone())
                .unwrap_or_else(|| "Smart Playlist".into());
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(name)
                        .font(crate::theme::font(16.0))
                        .strong()
                        .color(theme.info),
                );
                ui.label(
                    egui::RichText::new(tr_args!("  {count} tracks", "count" => library_state.displayed_tracks.len()))
                    .font(crate::theme::font(12.0))
                    .color(theme.text_muted),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(tr!(Msg::SFA0039F354707FEA)).clicked() {
                        view_action.edit_smart_playlist = Some(sp_id);
                    }
                    if ui.button(tr!("Refresh")).clicked() {
                        view_action.refresh_smart_playlist = true;
                    }
                });
            });
            ui.add_space(4.0);
        }
        _ => {}
    }

    // Songs Table
    let cur_id = current_track.map(|t| t.id);
    let active_preset = app_state
        .library
        .active_column_preset
        .min(app_state.library.column_presets.len().saturating_sub(1));
    let preset_names: Vec<String> = app_state
        .library
        .column_presets
        .iter()
        .map(|preset| preset.name.clone())
        .collect();
    let preset = app_state
        .library
        .column_presets
        .get(active_preset)
        .cloned()
        .unwrap_or_default();
    let table_action = SongsTable {
        tracks: &library_state.displayed_tracks,
        active_track_id: cur_id,
        favorite_track_ids: &library_state.favorite_ids,
        playlists: &library_state.playlists,
        current_sort: app_state.library.current_sort,
        sort_order: app_state.library.current_sort_order,
        is_grid_view: app_state.library.is_grid_view,
        quick_filter: library_state.quick_filter,
        column_preset: &preset,
        column_preset_names: &preset_names,
        active_preset,
        preset_name_draft: &mut app_state.library.column_preset_name,
        rating_width: app_state.library.rating_width,
        density: app_state.library.row_density,
        selected_track_ids: &mut library_state.selected_track_ids,
        last_clicked_index: &mut library_state.last_clicked_index,
        artwork: artwork_service,
        theme,
        show_header: ui.available_height() > 210.0,
        search_query: &app_state.library.search_query,
        library_track_count: library_state.all_tracks.len(),
        recommendations_enabled,
        recommendation_loading,
        scanning,
        focused_row_id: &mut library_state.focused_row_id,
        cursor_anchor: &mut library_state.cursor_anchor,
        cursor_needs_scroll: &mut library_state.cursor_needs_scroll,
    }
    .show(ui);

    // The empty state's call to action.
    if table_action.open_folders {
        view_action.switch_nav = Some(NavItem::Folders);
    }
    if table_action.create_playlist {
        view_action.create_playlist = true;
    }
    if table_action.clear_search {
        view_action.search_query = Some(String::new());
    }
    if table_action.analyze_recommendations {
        view_action.start_recommendation_analysis = true;
        // Analysis improves the features, but the engine can rank on metadata
        // and play history right away. Start the feed so the empty state is
        // replaced as soon as the first batch is ready.
        view_action.start_recommendations = true;
    }

    if let Some(f) = table_action.quick_filter_changed {
        library_state.quick_filter = f;
        // The displayed list is keyed on the filter, so a refresh rebuilds it.
        view_action.needs_reload = true;
        if f == crate::components::songs_table::QuickFilter::ForYou {
            // Starting is idempotent: an existing session just re-emits its
            // pending list.
            view_action.start_recommendations = true;
        }
    }

    // Collect explicit feedback before the action is consumed. A like is the
    // *addition* of a favorite; removing one is not a dislike, so it teaches
    // nothing. Clearing a rating likewise stays neutral.
    if let Some(fav_id) = table_action.toggle_favorite {
        if !library_state.favorite_ids.contains(&fav_id) {
            view_action
                .recommendation_feedback
                .push(crate::state::RecommendationFeedback::Liked(fav_id));
        }
    }
    if let Some((track_id, rating)) = table_action.set_rating {
        if rating > 0 {
            view_action
                .recommendation_feedback
                .push(crate::state::RecommendationFeedback::Rated(
                    track_id, rating,
                ));
        }
    }
    if let Some(rating) = table_action.rate_selected {
        if rating > 0 {
            for track in library_state.selected_tracks_in_order() {
                view_action.recommendation_feedback.push(
                    crate::state::RecommendationFeedback::Rated(track.id, rating),
                );
            }
        }
    }
    if let Some((track_id, _)) = table_action.add_to_playlist {
        view_action.recommendation_feedback.push(
            crate::state::RecommendationFeedback::AddedToPlaylist(track_id),
        );
    }
    if table_action.add_selected_to_playlist.is_some() {
        for track in library_state.selected_tracks_in_order() {
            view_action.recommendation_feedback.push(
                crate::state::RecommendationFeedback::AddedToPlaylist(track.id),
            );
        }
    }
    if table_action.favorite_selected {
        for track in library_state.selected_tracks_in_order() {
            if !library_state.favorite_ids.contains(&track.id) {
                view_action
                    .recommendation_feedback
                    .push(crate::state::RecommendationFeedback::Liked(track.id));
            }
        }
    }

    // Column dragging updates the live layout immediately, but the settings
    // store is only written when the drag ends: a database write per frame
    // would be wasteful and would make the drag stutter.
    if let Some(idx) = table_action.select_column_preset {
        if idx < app_state.library.column_presets.len() {
            app_state.library.active_column_preset = idx;
            view_action.settings_dirty = true;
        }
    }
    if let Some(next) = table_action.column_preset_changed.clone() {
        if app_state.library.active_column_preset < app_state.library.column_presets.len() {
            app_state.library.column_presets[app_state.library.active_column_preset] =
                next.normalized();
        }
    }
    if let Some(mut saved) = table_action.save_column_preset.clone() {
        let name = app_state.library.column_preset_name.trim();
        saved.name = if name.is_empty() {
            "Custom".to_string()
        } else {
            name.to_string()
        };
        saved = saved.normalized();
        let existing = app_state
            .library
            .column_presets
            .iter()
            .position(|preset| preset.name.eq_ignore_ascii_case(&saved.name));
        match existing {
            Some(idx) => {
                app_state.library.column_presets[idx] = saved;
                app_state.library.active_column_preset = idx;
            }
            None => {
                app_state.library.column_presets.push(saved);
                app_state.library.active_column_preset = app_state.library.column_presets.len() - 1;
            }
        }
        app_state.library.column_preset_name.clear();
        view_action.settings_dirty = true;
    }
    if table_action.delete_column_preset && app_state.library.column_presets.len() > 1 {
        let idx = app_state
            .library
            .active_column_preset
            .min(app_state.library.column_presets.len() - 1);
        app_state.library.column_presets.remove(idx);
        app_state.library.active_column_preset =
            idx.min(app_state.library.column_presets.len() - 1);
        view_action.settings_dirty = true;
    }
    if let Some(width) = table_action.rating_width_changed {
        app_state.library.rating_width = width;
    }
    if table_action.column_drag_finished || table_action.column_preset_edited {
        view_action.settings_dirty = true;
    }
    if table_action.toggle_density {
        app_state.library.row_density = app_state.library.row_density.toggled();
        view_action.settings_dirty = true;
    }
    if table_action.reset_columns {
        let idx = app_state
            .library
            .active_column_preset
            .min(app_state.library.column_presets.len().saturating_sub(1));
        if let Some(current) = app_state.library.column_presets.get(idx) {
            let reset = crate::components::songs_table::ColumnPreset::factory(&current.name)
                .unwrap_or_else(|| crate::components::songs_table::ColumnPreset {
                    name: current.name.clone(),
                    ..crate::components::songs_table::ColumnPreset::default()
                });
            app_state.library.column_presets[idx] = reset.normalized();
        }
        app_state.library.rating_width =
            crate::components::songs_table::SongTablePrefs::default().rating_width;
        view_action.settings_dirty = true;
    }

    view_action.apply_sort(
        app_state,
        table_action.sort_field_changed,
        table_action.sort_order_changed,
    );
    if table_action.remove_track.is_some()
        || table_action.toggle_favorite.is_some()
        || table_action.set_rating.is_some()
        || table_action.rate_selected.is_some()
        || table_action.add_to_playlist.is_some()
        || table_action.add_selected_to_playlist.is_some()
        || table_action.favorite_selected
        || table_action.remove_selected
    {
        view_action.needs_reload = true;
    }
    if table_action.remove_track.is_some() || table_action.remove_selected {
        view_action.removed_track = true;
    }
    if table_action.organize_selected {
        // Hand the current selection to the app-level organizer; the modal and
        // the disk work both live there.
        view_action.organize_tracks = Some(library_state.selected_tracks_in_order());
    }
    if let Some(track_id) = table_action.autotag_track {
        if let Some(track) = library_state
            .all_tracks
            .iter()
            .find(|t| t.id == track_id)
            .cloned()
        {
            view_action.autotag_tracks = Some(vec![track]);
        }
    }
    if table_action.autotag_selected {
        view_action.autotag_tracks = Some(library_state.selected_tracks_in_order());
    }
    if table_action.fetch_artwork_selected {
        view_action.fetch_artwork_tracks = Some(library_state.selected_tracks_in_order());
    }

    handle_songs_table_action(
        table_action,
        app_state,
        library_state,
        coordinator,
        track_repo,
        playlist_repo,
        favorites_repo,
    );

    view_action
}

impl MainViewAction {
    fn apply_sort(
        &mut self,
        state: &mut AppState,
        field: Option<SortField>,
        order: Option<SortOrder>,
    ) {
        let library = &mut state.library;
        let field = field.unwrap_or(library.current_sort);
        let order = order.unwrap_or(library.current_sort_order);
        if field != library.current_sort || order != library.current_sort_order {
            library.current_sort = field;
            library.current_sort_order = order;
            self.needs_reload = true;
            self.settings_dirty = true;
        }
    }
}

fn handle_songs_table_action(
    action: SongsTableAction,
    app_state: &mut AppState,
    library_state: &mut LibraryState,
    coordinator: &mut PlaybackCoordinator,
    track_repo: &TrackRepo,
    playlist_repo: &PlaylistRepo,
    favorites_repo: &FavoritesRepo,
) {
    if let Some(play_id) = action.play_track {
        if let Some(track) = library_state
            .displayed_tracks
            .iter()
            .find(|t| t.id == play_id)
            .cloned()
        {
            coordinator.play_list_selection(
                track,
                library_state.displayed_tracks.clone(),
                library_state.displayed_playlist(),
            );
        }
    }
    if let Some(next_id) = action.queue_next_track {
        if let Some(track) = library_state
            .displayed_tracks
            .iter()
            .find(|t| t.id == next_id)
            .cloned()
        {
            coordinator.add_to_queue_next(track);
        }
    }
    if let Some(q_id) = action.add_to_queue {
        if let Some(track) = library_state
            .displayed_tracks
            .iter()
            .find(|t| t.id == q_id)
            .cloned()
        {
            coordinator.add_to_queue(track);
        }
    }
    if let Some((track_id, playlist_id)) = action.add_to_playlist {
        let _ = playlist_repo.add_track(&playlist_id, &track_id);
    }
    if action.toggle_view_mode {
        app_state.library.is_grid_view = !app_state.library.is_grid_view;
    }
    if let Some(folder) = action.open_folder {
        #[cfg(target_os = "linux")]
        let _ = std::process::Command::new("xdg-open").arg(&folder).spawn();
        #[cfg(target_os = "macos")]
        let _ = std::process::Command::new("open").arg(&folder).spawn();
        #[cfg(target_os = "windows")]
        let _ = std::process::Command::new("explorer").arg(&folder).spawn();
    }
    if let Some(prop_id) = action.show_properties {
        if let Some(track) = library_state
            .displayed_tracks
            .iter()
            .find(|t| t.id == prop_id)
            .cloned()
        {
            app_state.modals.track_properties_track = Some(track);
            app_state.modals.track_properties_open = true;
        }
    }
    if let Some(rem_id) = action.remove_track {
        // Parked for confirmation: removing library rows is instant and
        // unrecoverable, so it now takes an explicit second click.
        let title = library_state
            .displayed_tracks
            .iter()
            .find(|t| t.id == rem_id)
            .map(|t| t.title.clone())
            .unwrap_or_else(|| "This track".to_string());
        app_state.modals.pending_confirm = Some(crate::state::app_state::ConfirmRequest {
            title: "Remove from library".to_string(),
            message: format!(
                "Remove \"{title}\" from your library?\n\n\
                 This deletes its library entry, ratings, history, and playlist \
                 membership. The audio file itself is not deleted."
            ),
            confirm_label: "Remove".to_string(),
            action: crate::state::app_state::ConfirmAction::DeleteTracks(vec![rem_id]),
        });
    }
    if let Some(dsp_id) = action.open_dsp {
        // The per-track DSP editor works on any track, not just the one that
        // is playing, so the track is opened by id.
        app_state.modals.track_dsp_modal.track_id = Some(dsp_id);
        app_state.modals.track_dsp_modal.is_open = true;
    }
    if let Some(edit_id) = action.edit_track {
        let track = library_state
            .displayed_tracks
            .iter()
            .find(|t| t.id == edit_id)
            .cloned()
            .or_else(|| track_repo.get_by_id(&edit_id).ok().flatten());
        if let Some(t) = track {
            app_state.modals.edit_track.open_with(&t);
        }
    }

    // ── Bulk (multi-select) actions ────────────────────────────────────────
    if action.clear_selection {
        library_state.clear_selection();
    }
    if action.play_selected {
        let selected = library_state.selected_tracks_in_order();
        if let Some(first) = selected.first().cloned() {
            coordinator.play_list_selection(first, selected, library_state.displayed_playlist());
        }
    }
    if action.queue_next_selected {
        // Insert in reverse so the original order is preserved in the queue.
        let selected = library_state.selected_tracks_in_order();
        for track in selected.into_iter().rev() {
            coordinator.add_to_queue_next(track);
        }
    }
    if action.add_selected_to_queue {
        let selected = library_state.selected_tracks_in_order();
        for track in selected {
            coordinator.add_to_queue(track);
        }
    }
    if let Some(pl_id) = action.add_selected_to_playlist {
        let selected = library_state.selected_tracks_in_order();
        for track in selected {
            let _ = playlist_repo.add_track(&pl_id, &track.id);
        }
    }
    if let Some(fav_id) = action.toggle_favorite {
        library_state.toggle_favorite(favorites_repo, fav_id);
    }
    if action.favorite_selected {
        let selected = library_state.selected_tracks_in_order();
        for track in selected {
            library_state.add_favorite(favorites_repo, track.id);
        }
    }
    if let Some((track_id, rating)) = action.set_rating {
        match track_repo.set_rating(&track_id, rating) {
            Ok(()) => {
                coordinator.update_track_rating(track_id, rating.min(5));
                library_state.update_track_rating(track_id, rating.min(5));
            }
            Err(e) => log::warn!("Could not save the rating for {track_id}: {e}"),
        }
    }
    if let Some(rating) = action.rate_selected {
        let ids: Vec<TrackId> = library_state
            .selected_tracks_in_order()
            .into_iter()
            .map(|t| t.id)
            .collect();
        match track_repo.rate_many(&ids, rating) {
            Ok(()) => {
                for id in ids {
                    coordinator.update_track_rating(id, rating.min(5));
                    library_state.update_track_rating(id, rating.min(5));
                }
            }
            Err(e) => log::warn!("Could not save the selected ratings: {e}"),
        }
    }
    if action.remove_selected {
        let ids: Vec<TrackId> = library_state.selected_track_ids.iter().copied().collect();
        if !ids.is_empty() {
            app_state.modals.pending_confirm = Some(crate::state::app_state::ConfirmRequest {
                title: "Remove from library".to_string(),
                message: format!(
                    "Remove {} tracks from your library?\n\n\
                     This deletes their library entries, ratings, history, and \
                     playlist membership. The audio files themselves are not deleted.",
                    ids.len()
                ),
                confirm_label: "Remove".to_string(),
                action: crate::state::app_state::ConfirmAction::DeleteTracks(ids),
            });
        }
    }
}

#[cfg(test)]
mod sort_tests {
    use super::*;

    #[test]
    fn each_sort_change_schedules_a_save_and_refresh() {
        let mut state = AppState::default();
        state.library.current_sort = SortField::Artist;
        let mut field = MainViewAction::default();
        field.apply_sort(&mut state, Some(SortField::Title), None);
        assert!(field.settings_dirty && field.needs_reload);
        assert_eq!(state.library.current_sort, SortField::Title);
        assert_eq!(state.library.current_sort_order, SortOrder::Ascending);

        let mut order = MainViewAction::default();
        order.apply_sort(&mut state, None, Some(SortOrder::Descending));
        assert!(order.settings_dirty && order.needs_reload);
        assert_eq!(state.library.current_sort, SortField::Title);
        assert_eq!(state.library.current_sort_order, SortOrder::Descending);

        let mut unchanged = MainViewAction::default();
        unchanged.apply_sort(&mut state, Some(SortField::Title), None);
        assert!(!unchanged.settings_dirty && !unchanged.needs_reload);
    }
}
