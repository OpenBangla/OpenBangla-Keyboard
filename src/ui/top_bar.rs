// GTK top bar and application state.
//
// OpenBangla Keyboard
// Copyright (C) 2016-2026 Muhammad Mominul Huque and contributors
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.

use std::{
    cell::RefCell,
    env,
    path::{Path, PathBuf},
    rc::Rc,
};

use gtk::prelude::*;
use gtk::{Box, Button, ComboBoxText, Label, Orientation, Window, WindowType};

use crate::{
    layout::{discover_layouts, LayoutDesc},
    migration::{migrate_legacy, MigrationError, MigrationReport},
    paths::Paths,
    settings::Settings,
};

use super::{
    about_dialog, autocorrect_dialog, layout_import, layout_viewer, settings_dialog, updater,
    UiError,
};

struct AppState {
    settings: Settings,
    layouts: Vec<LayoutDesc>,
    startup_error: Option<String>,
}

/// Dependency-injected form of the startup guard, used by the caller-guard
/// regression test. The migration function is not invoked when the flag is
/// false, even if the supplied closure would have side effects.
#[doc(hidden)]
pub fn migrate_legacy_at_startup_with<F>(
    settings: &mut Settings,
    home: &Path,
    user: &Path,
    migrate: F,
) -> Result<bool, UiError>
where
    F: FnOnce(&Path, &Path, &mut Settings) -> Result<MigrationReport, MigrationError>,
{
    if !settings.previous_user_data_remains {
        return Ok(false);
    }
    migrate(home, user, settings)
        .map_err(|error| UiError::Message(format!("legacy migration failed: {error}")))?;
    Ok(true)
}

/// Run the Task 2 migration only when the legacy completion flag says that
/// previous user data may remain. The caller persists any flag change.
pub fn migrate_legacy_at_startup(
    settings: &mut Settings,
    home: &Path,
    user: &Path,
) -> Result<bool, UiError> {
    migrate_legacy_at_startup_with(settings, home, user, migrate_legacy)
}

fn home_directory() -> Option<PathBuf> {
    env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|home| home.is_absolute())
}

/// Reconcile a saved layout with the layouts visible to the frontend.
///
/// Discovery gives a user layout precedence over a system layout with the same
/// name. Updating the saved path here keeps the GUI selection and the path used
/// by `Settings::to_riti_config` in agreement.
#[doc(hidden)]
pub fn reconcile_selected_layout(settings: &mut Settings, layouts: &[LayoutDesc]) -> bool {
    let selected = layouts
        .iter()
        .find(|layout| layout.name == settings.layout_name && layout.path == settings.layout_path)
        .or_else(|| {
            layouts
                .iter()
                .find(|layout| layout.name == settings.layout_name)
        });
    let Some(layout) = selected else {
        return false;
    };
    if layout.path == settings.layout_path {
        return false;
    }
    settings.layout_path = layout.path.clone();
    true
}

impl AppState {
    fn load() -> Result<Self, UiError> {
        let mut settings = Settings::load();
        let user = Paths::user_data_dir()?;
        let mut startup_error = None;
        if let Some(home) = home_directory() {
            match migrate_legacy_at_startup(&mut settings, &home, &user) {
                Ok(true) => {
                    if let Err(error) = settings.save() {
                        startup_error = Some(format!("could not save migrated settings: {error}"));
                    }
                }
                Ok(false) => {}
                Err(error) => startup_error = Some(error.to_string()),
            }
        }
        let layouts = discover_layouts(&Paths::system_data_dir(), &user)?;
        if reconcile_selected_layout(&mut settings, &layouts) {
            if let Err(error) = settings.save() {
                startup_error = Some(format!("could not save selected layout: {error}"));
            }
        }
        Ok(Self {
            settings,
            layouts,
            startup_error,
        })
    }

    fn selected_layout(&self) -> Option<LayoutDesc> {
        self.layouts
            .iter()
            .find(|layout| {
                layout.name == self.settings.layout_name && layout.path == self.settings.layout_path
            })
            .or_else(|| {
                self.layouts
                    .iter()
                    .find(|layout| layout.name == self.settings.layout_name)
            })
            .cloned()
    }
}

fn show_error(parent: &Window, message: &str) {
    let dialog = gtk::MessageDialog::new(
        Some(parent),
        gtk::DialogFlags::MODAL,
        gtk::MessageType::Error,
        gtk::ButtonsType::Close,
        message,
    );
    dialog.run();
    dialog.hide();
}

fn save_settings(state: &Rc<RefCell<AppState>>, parent: &Window) {
    if let Err(error) = state.borrow().settings.save() {
        show_error(parent, &error.to_string());
    }
}

fn selected_index(state: &AppState) -> Option<u32> {
    state
        .layouts
        .iter()
        .position(|layout| {
            layout.name == state.settings.layout_name && layout.path == state.settings.layout_path
        })
        .or_else(|| {
            state
                .layouts
                .iter()
                .position(|layout| layout.name == state.settings.layout_name)
        })
        .map(|index| index as u32)
}

fn choose_layout(combo: &ComboBoxText, state: &Rc<RefCell<AppState>>, parent: &Window) {
    let Some(index) = combo.active().map(|index| index as usize) else {
        return;
    };
    let layout = state.borrow().layouts.get(index).cloned();
    let Some(layout) = layout else {
        return;
    };
    {
        let mut state = state.borrow_mut();
        state.settings.layout_name = layout.name.clone();
        state.settings.layout_path = layout.path.clone();
    }
    save_settings(state, parent);
}

fn show_layout(parent: &Window, state: &Rc<RefCell<AppState>>) {
    let layout = state.borrow().selected_layout();
    let Some(layout) = layout else {
        show_error(
            parent,
            "The selected keyboard layout could not be found. Choose another layout.",
        );
        return;
    };
    let mut settings = state.borrow().settings.clone();
    match layout_viewer::show(parent, &layout, &mut settings) {
        Ok(()) => state.borrow_mut().settings = settings,
        Err(error) => show_error(parent, &error.to_string()),
    }
}

fn show_settings(parent: &Window, state: &Rc<RefCell<AppState>>) {
    let mut settings = state.borrow().settings.clone();
    match settings_dialog::show(parent, &mut settings) {
        Ok(()) => state.borrow_mut().settings = settings,
        Err(error) => show_error(parent, &error.to_string()),
    }
}

fn reload_layouts(
    state: &Rc<RefCell<AppState>>,
    combo: &ComboBoxText,
    changed_handler: &gtk::glib::SignalHandlerId,
) -> Result<(), UiError> {
    let user = Paths::user_data_dir()?;
    let layouts = discover_layouts(&Paths::system_data_dir(), &user)?;
    let reconciled = {
        let mut state = state.borrow_mut();
        let reconciled = reconcile_selected_layout(&mut state.settings, &layouts);
        state.layouts = layouts;
        reconciled
    };
    if reconciled {
        state.borrow().settings.save()?;
    }
    combo.block_signal(changed_handler);
    combo.remove_all();
    let active = {
        let state = state.borrow();
        for layout in &state.layouts {
            combo.append_text(&layout.name);
        }
        selected_index(&state)
    };
    combo.set_active(active);
    combo.unblock_signal(changed_handler);
    Ok(())
}

fn import_layout(
    parent: &Window,
    state: &Rc<RefCell<AppState>>,
    combo: &ComboBoxText,
    changed_handler: &gtk::glib::SignalHandlerId,
) {
    match layout_import::show(parent) {
        Ok(Some(_)) => {
            if let Err(error) = reload_layouts(state, combo, changed_handler) {
                show_error(parent, &error.to_string());
            }
        }
        Ok(None) => {}
        Err(error) => show_error(parent, &error.to_string()),
    }
}

fn show_autocorrect(parent: &Window) {
    if let Err(error) = autocorrect_dialog::show(parent) {
        show_error(parent, &error.to_string());
    }
}

fn show_about(parent: &Window) {
    if let Err(error) = about_dialog::show(parent) {
        show_error(parent, &error.to_string());
    }
}

fn save_top_bar_position(window: &Window, state: &Rc<RefCell<AppState>>) {
    state.borrow_mut().settings.top_bar_window_position = window.position();
    save_settings(state, window);
}

/// Initialize GTK and run the top bar until the user quits.
pub fn run() -> Result<(), UiError> {
    gtk::init()?;
    let state = Rc::new(RefCell::new(AppState::load()?));
    let window = Window::new(WindowType::Toplevel);
    window.set_title("OpenBangla Keyboard");
    window.set_default_size(940, 48);
    window.set_resizable(false);
    window.set_keep_above(true);

    let (x, y) = state.borrow().settings.top_bar_window_position;
    if (x, y) == (0, 0) {
        window.set_position(gtk::WindowPosition::Center);
    }

    let controls = Box::new(Orientation::Horizontal, 6);
    controls.set_border_width(6);
    window.add(&controls);

    let layout_label = Label::new(Some("Keyboard layout:"));
    controls.pack_start(&layout_label, false, false, 0);
    let layout_combo = ComboBoxText::new();
    {
        let state = state.borrow();
        for layout in &state.layouts {
            layout_combo.append_text(&layout.name);
        }
        layout_combo.set_active(selected_index(&state));
    }
    controls.pack_start(&layout_combo, true, true, 0);

    let view_button = Button::with_label("View layout");
    controls.pack_start(&view_button, false, false, 0);
    let import_button = Button::with_label("Import layout");
    controls.pack_start(&import_button, false, false, 0);
    let settings_button = Button::with_label("Settings");
    controls.pack_start(&settings_button, false, false, 0);
    let autocorrect_button = Button::with_label("Autocorrect");
    controls.pack_start(&autocorrect_button, false, false, 0);
    let about_button = Button::with_label("About");
    controls.pack_start(&about_button, false, false, 0);
    let update_button = Button::with_label("Check for updates");
    controls.pack_start(&update_button, false, false, 0);
    let quit_button = Button::with_label("Quit");
    controls.pack_start(&quit_button, false, false, 0);

    let layout_changed_handler = Rc::new({
        let state = Rc::clone(&state);
        let window = window.clone();
        layout_combo.connect_changed(move |combo| {
            choose_layout(combo, &state, &window);
        })
    });
    {
        let state = Rc::clone(&state);
        let window = window.clone();
        view_button.connect_clicked(move |_| show_layout(&window, &state));
    }
    {
        let state = Rc::clone(&state);
        let window = window.clone();
        settings_button.connect_clicked(move |_| show_settings(&window, &state));
    }
    {
        let state = Rc::clone(&state);
        let window = window.clone();
        let combo = layout_combo.clone();
        let changed_handler = Rc::clone(&layout_changed_handler);
        import_button.connect_clicked(move |_| {
            import_layout(&window, &state, &combo, changed_handler.as_ref())
        });
    }
    {
        let window = window.clone();
        autocorrect_button.connect_clicked(move |_| show_autocorrect(&window));
    }
    {
        let window = window.clone();
        about_button.connect_clicked(move |_| show_about(&window));
    }
    {
        let window = window.clone();
        update_button.connect_clicked(move |_| {
            updater::check_for_updates(&window, env!("CARGO_PKG_VERSION"), true);
        });
    }
    {
        let state = Rc::clone(&state);
        let window = window.clone();
        quit_button.connect_clicked(move |_| {
            save_top_bar_position(&window, &state);
            gtk::main_quit();
        });
    }
    {
        let state = Rc::clone(&state);
        let window = window.clone();
        window.connect_delete_event(move |window, _| {
            save_top_bar_position(window, &state);
            gtk::main_quit();
            gtk::glib::Propagation::Proceed
        });
    }

    window.show_all();
    let startup_error = state.borrow().startup_error.clone();
    if let Some(error) = startup_error {
        show_error(&window, &error);
    }
    let update_check = state.borrow().settings.update_check;
    if update_check {
        updater::check_for_updates_automatic(&window, env!("CARGO_PKG_VERSION"));
    }
    if (x, y) != (0, 0) {
        window.move_(x, y);
    }
    gtk::main();
    Ok(())
}
