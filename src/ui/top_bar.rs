// GTK top bar and application state.
//
// OpenBangla Keyboard
// Copyright (C) 2016-2026 Muhammad Mominul Huque and contributors
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.

use std::{cell::RefCell, rc::Rc};

use gtk::prelude::*;
use gtk::{Box, Button, ComboBoxText, Label, Orientation, Window, WindowType};

use crate::{
    layout::{discover_layouts, LayoutDesc},
    paths::Paths,
    settings::Settings,
};

use super::{layout_viewer, settings_dialog, UiError};

struct AppState {
    settings: Settings,
    layouts: Vec<LayoutDesc>,
}

impl AppState {
    fn load() -> Result<Self, UiError> {
        let settings = Settings::load();
        let layouts = discover_layouts(&Paths::system_data_dir(), &Paths::user_data_dir())?;
        Ok(Self { settings, layouts })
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
    window.set_default_size(460, 48);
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
    let settings_button = Button::with_label("Settings");
    controls.pack_start(&settings_button, false, false, 0);
    let quit_button = Button::with_label("Quit");
    controls.pack_start(&quit_button, false, false, 0);

    {
        let state = Rc::clone(&state);
        let window = window.clone();
        layout_combo.connect_changed(move |combo| {
            choose_layout(combo, &state, &window);
        });
    }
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
    if (x, y) != (0, 0) {
        window.move_(x, y);
    }
    gtk::main();
    Ok(())
}
