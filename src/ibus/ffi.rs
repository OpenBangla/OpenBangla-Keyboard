/*
 *  OpenBangla Keyboard
 *  Copyright (C) 2015-2020 Muhammad Mominul Huque <mominul2082@gmail.com>
 *
 *  This program is free software: you can redistribute it and/or modify
 *  it under the terms of the GNU General Public License as published by
 *  the Free Software Foundation, either version 3 of the License, or
 *  (at your option) any later version.
 *
 *  This program is distributed in the hope that it will be useful,
 *  but WITHOUT ANY WARRANTY; without even the implied warranty of
 *  MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 *  GNU General Public License for more details.
 *
 *  You should have received a copy of the GNU General Public License
 *  along with this program.  If not, see <http://www.gnu.org/licenses/>.
 */

// This is the only module in the crate that touches native iBus/GLib pointers.
// The public entry point in `ibus::mod` is safe; these declarations and callback
// trampolines are the complete unsafe boundary.

use std::{
    ffi::CString,
    os::raw::{c_char, c_int, c_uint, c_ulong, c_void},
    panic::{catch_unwind, AssertUnwindSafe},
    ptr::null_mut,
};

use riti::config::Config;

use super::{keycode::RELEASE_MASK, IbusError};
use crate::{
    engine::Engine,
    paths::Paths,
    settings::{ConfigError, Settings},
};

const FALSE: c_int = 0;
const TRUE: c_int = 1;
const ORIENTATION_HORIZONTAL: c_int = 0;
const ORIENTATION_VERTICAL: c_int = 1;
const LOOKUP_PAGE_SIZE: c_uint = 10;
const G_PRIORITY_DEFAULT_IDLE: c_int = 200;
const G_SIGNAL_MATCH_FUNC_DATA: c_int = (1 << 3) | (1 << 4);

#[repr(C)]
struct IBusBus {
    _private: [u8; 0],
}
#[repr(C)]
struct IBusFactory {
    _private: [u8; 0],
}
#[repr(C)]
struct IBusEngine {
    _private: [u8; 0],
}
#[repr(C)]
struct IBusLookupTable {
    _private: [u8; 0],
}
#[repr(C)]
struct IBusText {
    _private: [u8; 0],
}
#[repr(C)]
struct IBusComponent {
    _private: [u8; 0],
}
#[repr(C)]
struct IBusEngineDesc {
    _private: [u8; 0],
}

type GDBusConnection = c_void;
type GCancellable = c_void;
type GAsyncReadyCallback = Option<unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void)>;
type GCallback = *const c_void;
type GDestroyNotify = Option<unsafe extern "C" fn(*mut c_void)>;

#[link(name = "ibus-1.0")]
extern "C" {
    fn ibus_init();
    fn ibus_main();
    fn ibus_quit();

    fn ibus_bus_new() -> *mut IBusBus;
    fn ibus_bus_get_connection(bus: *mut IBusBus) -> *mut GDBusConnection;
    fn ibus_bus_request_name(bus: *mut IBusBus, name: *const c_char, flags: c_uint) -> c_uint;
    fn ibus_bus_register_component(bus: *mut IBusBus, component: *mut IBusComponent) -> c_int;
    fn ibus_bus_set_global_engine_async(
        bus: *mut IBusBus,
        global_engine: *const c_char,
        timeout_msec: c_int,
        cancellable: *mut GCancellable,
        callback: GAsyncReadyCallback,
        user_data: *mut c_void,
    );

    fn ibus_factory_new(connection: *mut GDBusConnection) -> *mut IBusFactory;

    fn ibus_engine_new(
        engine_name: *const c_char,
        object_path: *const c_char,
        connection: *mut GDBusConnection,
    ) -> *mut IBusEngine;
    fn ibus_engine_commit_text(engine: *mut IBusEngine, text: *mut IBusText);
    fn ibus_engine_update_preedit_text(
        engine: *mut IBusEngine,
        text: *mut IBusText,
        cursor_pos: c_uint,
        visible: c_int,
    );
    fn ibus_engine_update_auxiliary_text(
        engine: *mut IBusEngine,
        text: *mut IBusText,
        visible: c_int,
    );
    fn ibus_engine_update_lookup_table_fast(
        engine: *mut IBusEngine,
        table: *mut IBusLookupTable,
        visible: c_int,
    );
    fn ibus_engine_hide_preedit_text(engine: *mut IBusEngine);
    fn ibus_engine_hide_auxiliary_text(engine: *mut IBusEngine);
    fn ibus_engine_hide_lookup_table(engine: *mut IBusEngine);

    fn ibus_lookup_table_new(
        page_size: c_uint,
        cursor_pos: c_uint,
        cursor_visible: c_int,
        round: c_int,
    ) -> *mut IBusLookupTable;
    fn ibus_lookup_table_clear(table: *mut IBusLookupTable);
    fn ibus_lookup_table_append_candidate(table: *mut IBusLookupTable, text: *mut IBusText);
    fn ibus_lookup_table_set_cursor_pos(table: *mut IBusLookupTable, cursor_pos: c_uint);
    fn ibus_lookup_table_get_cursor_pos(table: *mut IBusLookupTable) -> c_uint;
    fn ibus_lookup_table_get_page_size(table: *mut IBusLookupTable) -> c_uint;
    fn ibus_lookup_table_get_number_of_candidates(table: *mut IBusLookupTable) -> c_uint;
    fn ibus_lookup_table_set_orientation(table: *mut IBusLookupTable, orientation: c_int);

    fn ibus_text_new_from_string(text: *const c_char) -> *mut IBusText;
    fn ibus_text_get_length(text: *mut IBusText) -> c_uint;

    fn ibus_component_new(
        name: *const c_char,
        description: *const c_char,
        version: *const c_char,
        license: *const c_char,
        author: *const c_char,
        homepage: *const c_char,
        command_line: *const c_char,
        textdomain: *const c_char,
    ) -> *mut IBusComponent;
    fn ibus_component_add_engine(component: *mut IBusComponent, engine: *mut IBusEngineDesc);
    fn ibus_engine_desc_new(
        name: *const c_char,
        longname: *const c_char,
        description: *const c_char,
        language: *const c_char,
        license: *const c_char,
        author: *const c_char,
        icon: *const c_char,
        layout: *const c_char,
    ) -> *mut IBusEngineDesc;
}

#[link(name = "gobject-2.0")]
extern "C" {
    fn g_signal_connect_data(
        instance: *mut c_void,
        detailed_signal: *const c_char,
        c_handler: GCallback,
        data: *mut c_void,
        destroy_data: GDestroyNotify,
        connect_flags: c_int,
    ) -> c_ulong;
    fn g_object_ref_sink(object: *mut c_void) -> *mut c_void;
    fn g_object_unref(object: *mut c_void);
    fn g_signal_handlers_disconnect_matched(
        instance: *mut c_void,
        mask: c_int,
        signal_id: c_uint,
        detail: c_uint,
        closure: *mut c_void,
        function: *const c_void,
        data: *mut c_void,
    ) -> c_uint;
}

#[link(name = "glib-2.0")]
extern "C" {
    fn g_idle_add(priority: c_int, function: *const c_void, data: *mut c_void) -> c_uint;
    fn g_source_remove(source_id: c_uint) -> c_int;
}

/// Translate a click index from the table emitted by the fast iBus update to
/// an index in the original, complete suggestion list.
fn original_candidate_index(
    click_index: usize,
    cursor_pos: usize,
    page_size: usize,
    candidate_count: usize,
) -> Option<usize> {
    if page_size == 0 || candidate_count == 0 || cursor_pos >= candidate_count {
        return None;
    }

    // ibus_engine_update_lookup_table_fast sends the complete table when it
    // has fewer than four pages. In that case click indices are already
    // absolute indices into the original suggestion list.
    if candidate_count < page_size.saturating_mul(4) {
        return if click_index < candidate_count {
            Some(click_index)
        } else {
            None
        };
    }

    // The fast path sends the previous, current, and next pages. When the
    // cursor is beyond the first page, the previous page is included, so the
    // rebased table starts one page before the cursor's current page.
    let current_page_begin = (cursor_pos / page_size).checked_mul(page_size)?;
    let table_begin = if cursor_pos >= page_size {
        current_page_begin.checked_sub(page_size)?
    } else {
        current_page_begin
    };
    let original = table_begin.checked_add(click_index)?;
    if original < candidate_count {
        Some(original)
    } else {
        None
    }
}

// Boxes keep callback user_data addresses stable when the vector grows.
#[allow(clippy::vec_box)]
struct SessionStore<T> {
    sessions: Vec<Box<T>>,
}

impl<T> SessionStore<T> {
    fn new() -> Self {
        Self {
            sessions: Vec::new(),
        }
    }

    fn insert(&mut self, mut session: Box<T>) -> *mut T {
        let ptr = &mut *session as *mut T;
        self.sessions.push(session);
        ptr
    }

    fn remove(&mut self, ptr: *const T) -> Option<Box<T>> {
        let index = self
            .sessions
            .iter()
            .position(|session| std::ptr::eq(&**session, ptr))?;
        Some(self.sessions.remove(index))
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.sessions.len()
    }

    fn clear(&mut self) {
        self.sessions.clear();
    }
}

struct Runtime {
    config: Config,
    settings: Settings,
    bus: *mut IBusBus,
    factory: *mut IBusFactory,
    sessions: SessionStore<EngineSession>,
    next_id: c_uint,
}

struct EngineSession {
    engine: Engine,
    settings: Settings,
    ibus_engine: *mut IBusEngine,
    table: *mut IBusLookupTable,
    runtime: *mut Runtime,
    destroyed: bool,
    destroy_source: c_uint,
    // iBus duplicates the path, but retaining it also covers implementations
    // which retain the pointer for the lifetime of the engine object.
    _object_path: CString,
}

impl EngineSession {
    fn new(
        config: Config,
        settings: Settings,
        ibus_engine: *mut IBusEngine,
        table: *mut IBusLookupTable,
        object_path: CString,
        runtime: *mut Runtime,
    ) -> Self {
        let mut engine = Engine::new(config);
        engine.set_candidate_horizontal(settings.candidate_win_horizontal);
        engine.set_enter_closes_preview(settings.enter_key_closes_prev_win);
        Self {
            engine,
            settings,
            ibus_engine,
            table,
            runtime,
            destroyed: false,
            destroy_source: 0,
            _object_path: object_path,
        }
    }

    fn apply_settings(&mut self, settings: Settings) -> Result<(), ConfigError> {
        let config = settings.to_riti_config()?;
        self.engine.update_config(config);
        self.engine
            .set_candidate_horizontal(settings.candidate_win_horizontal);
        self.engine
            .set_enter_closes_preview(settings.enter_key_closes_prev_win);
        self.settings = settings;
        self.update_orientation();
        Ok(())
    }

    fn refresh_settings(&mut self) {
        if self.destroyed {
            return;
        }
        let settings = Settings::load();
        if let Err(error) = self.apply_settings(settings) {
            eprintln!("ibus-openbangla: could not refresh settings: {error}");
        }
    }

    fn update_orientation(&self) {
        if self.destroyed || self.table.is_null() {
            return;
        }
        let orientation = if self.settings.candidate_win_horizontal {
            ORIENTATION_HORIZONTAL
        } else {
            ORIENTATION_VERTICAL
        };
        unsafe {
            ibus_lookup_table_set_orientation(self.table, orientation);
        }
    }

    fn hide_candidate_ui(&self) {
        if self.destroyed {
            return;
        }
        unsafe {
            if !self.table.is_null() {
                ibus_lookup_table_clear(self.table);
            }
            if !self.ibus_engine.is_null() {
                ibus_engine_hide_auxiliary_text(self.ibus_engine);
                ibus_engine_hide_lookup_table(self.ibus_engine);
            }
        }
    }

    fn reset_ui(&self) {
        if self.destroyed {
            return;
        }
        self.hide_candidate_ui();
        if !self.ibus_engine.is_null() {
            unsafe {
                ibus_engine_hide_preedit_text(self.ibus_engine);
            }
        }
    }

    fn update_preedit(&self, value: &str) {
        if self.destroyed || self.ibus_engine.is_null() {
            return;
        }
        let value = match CString::new(value) {
            Ok(value) => value,
            Err(_) => return,
        };
        unsafe {
            let text = ibus_text_new_from_string(value.as_ptr());
            if text.is_null() {
                return;
            }
            let length = ibus_text_get_length(text);
            ibus_engine_update_preedit_text(self.ibus_engine, text, length, TRUE);
        }
    }

    fn update_lookup_table(&self, suggestions: &[String], auxiliary: &str, selected: usize) {
        if self.destroyed || self.ibus_engine.is_null() || self.table.is_null() {
            return;
        }
        let auxiliary = match CString::new(auxiliary) {
            Ok(value) => value,
            Err(_) => return,
        };
        unsafe {
            ibus_lookup_table_clear(self.table);
            let auxiliary_text = ibus_text_new_from_string(auxiliary.as_ptr());
            if !auxiliary_text.is_null() {
                ibus_engine_update_auxiliary_text(self.ibus_engine, auxiliary_text, TRUE);
            }

            for suggestion in suggestions {
                let suggestion = match CString::new(suggestion.as_str()) {
                    Ok(value) => value,
                    Err(_) => continue,
                };
                let text = ibus_text_new_from_string(suggestion.as_ptr());
                if !text.is_null() {
                    ibus_lookup_table_append_candidate(self.table, text);
                }
            }
            ibus_lookup_table_set_cursor_pos(self.table, selected as c_uint);
            ibus_engine_update_lookup_table_fast(self.ibus_engine, self.table, TRUE);
        }
    }

    fn update_ui(&mut self) {
        if self.destroyed {
            return;
        }
        let suggestions = self.engine.suggestions();
        let auxiliary = self.engine.auxiliary_text();
        let preedit = self.engine.preedit();
        let selected = self.engine.selected_index();

        match (auxiliary, preedit) {
            (Some(auxiliary), Some(preedit)) => {
                self.update_lookup_table(&suggestions, &auxiliary, selected);
                self.update_preedit(&preedit);
            }
            (None, Some(preedit)) => {
                self.hide_candidate_ui();
                self.update_preedit(&preedit);
            }
            _ => self.reset_ui(),
        }
    }

    fn commit_text(&self, value: &str) {
        if self.destroyed {
            return;
        }
        if !self.ibus_engine.is_null() {
            if let Ok(value) = CString::new(value) {
                unsafe {
                    let text = ibus_text_new_from_string(value.as_ptr());
                    if !text.is_null() {
                        ibus_engine_commit_text(self.ibus_engine, text);
                    }
                }
            }
        }
        self.reset_ui();
    }

    fn handle_key(&mut self, keyval: c_uint, state: c_uint) -> c_int {
        if self.destroyed {
            return FALSE;
        }
        let is_release = state & RELEASE_MASK != 0;
        if !is_release && !self.engine.ongoing_input_session() {
            self.refresh_settings();
        }
        let action = self.engine.handle_key(keyval, state);
        if is_release {
            return FALSE;
        }

        if let Some(commit) = action.commit {
            self.commit_text(&commit);
        } else {
            self.update_ui();
        }
        if action.handled {
            TRUE
        } else {
            FALSE
        }
    }

    fn focus_out(&mut self) {
        if self.destroyed {
            return;
        }
        if self.engine.ongoing_input_session() {
            self.engine.reset();
            self.reset_ui();
        }
    }

    fn candidate_clicked(&mut self, index: c_uint) {
        if self.destroyed || self.table.is_null() {
            return;
        }
        let (cursor_pos, page_size, candidate_count) = unsafe {
            (
                ibus_lookup_table_get_cursor_pos(self.table) as usize,
                ibus_lookup_table_get_page_size(self.table) as usize,
                ibus_lookup_table_get_number_of_candidates(self.table) as usize,
            )
        };
        let original = match original_candidate_index(
            index as usize,
            cursor_pos,
            page_size,
            candidate_count,
        ) {
            Some(original) => original,
            None => return,
        };
        if let Some(commit) = self.engine.commit_candidate(original) {
            self.commit_text(&commit);
        }
    }
}

impl Drop for EngineSession {
    fn drop(&mut self) {
        if self.destroy_source != 0 {
            unsafe {
                g_source_remove(self.destroy_source);
            }
            self.destroy_source = 0;
        }
        if !self.ibus_engine.is_null() {
            disconnect_session_callbacks(
                self.ibus_engine,
                self as *mut EngineSession as *mut c_void,
            );
        }
        unsafe {
            if !self.table.is_null() {
                g_object_unref(self.table as *mut c_void);
                self.table = null_mut();
            }
            if !self.ibus_engine.is_null() {
                g_object_unref(self.ibus_engine as *mut c_void);
                self.ibus_engine = null_mut();
            }
        }
    }
}

struct ComponentGuard(*mut IBusComponent);

impl Drop for ComponentGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                g_object_unref(self.0 as *mut c_void);
            }
            self.0 = null_mut();
        }
    }
}

fn ffi_error(message: &str) -> IbusError {
    IbusError::Ffi(message.to_owned())
}

fn guard_bool<F>(callback: F) -> c_int
where
    F: FnOnce() -> c_int,
{
    match catch_unwind(AssertUnwindSafe(callback)) {
        Ok(result) => result,
        Err(_) => {
            eprintln!("ibus-openbangla: an iBus callback panicked");
            FALSE
        }
    }
}

fn guard_void<F>(callback: F)
where
    F: FnOnce(),
{
    if catch_unwind(AssertUnwindSafe(callback)).is_err() {
        eprintln!("ibus-openbangla: an iBus callback panicked");
    }
}

unsafe fn session_from_ptr<'a>(ptr: *mut c_void) -> Option<&'a mut EngineSession> {
    if ptr.is_null() {
        None
    } else {
        Some(unsafe { &mut *(ptr as *mut EngineSession) })
    }
}

unsafe fn runtime_from_ptr<'a>(ptr: *mut c_void) -> Option<&'a mut Runtime> {
    if ptr.is_null() {
        None
    } else {
        Some(unsafe { &mut *(ptr as *mut Runtime) })
    }
}

fn connect_signal(
    instance: *mut c_void,
    signal: &[u8],
    callback: *const c_void,
    data: *mut c_void,
) {
    debug_assert_eq!(signal.last(), Some(&0));
    unsafe {
        g_signal_connect_data(
            instance,
            signal.as_ptr() as *const c_char,
            callback,
            data,
            None,
            0,
        );
    }
}

fn disconnect_signal(instance: *mut c_void, callback: *const c_void, data: *mut c_void) {
    unsafe {
        g_signal_handlers_disconnect_matched(
            instance,
            G_SIGNAL_MATCH_FUNC_DATA,
            0,
            0,
            null_mut(),
            callback,
            data,
        );
    }
}

fn disconnect_session_callbacks(engine: *mut IBusEngine, data: *mut c_void) {
    let callbacks = [
        process_key_event_cb as *const c_void,
        enable_cb as *const c_void,
        disable_cb as *const c_void,
        focus_out_cb as *const c_void,
        candidate_clicked_cb as *const c_void,
        engine_destroy_cb as *const c_void,
    ];
    for callback in callbacks {
        disconnect_signal(engine as *mut c_void, callback, data);
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        let runtime_data = self as *mut Runtime as *mut c_void;
        if !self.factory.is_null() {
            disconnect_signal(
                self.factory as *mut c_void,
                create_engine_cb as *const c_void,
                runtime_data,
            );
        }
        if !self.bus.is_null() {
            disconnect_signal(
                self.bus as *mut c_void,
                disconnected_cb as *const c_void,
                null_mut(),
            );
        }

        // Each session disconnects its own callbacks before releasing its
        // native references. The factory and bus are released afterwards so
        // no callback can refer to this Runtime during teardown.
        self.sessions.clear();
        unsafe {
            if !self.factory.is_null() {
                g_object_unref(self.factory as *mut c_void);
                self.factory = null_mut();
            }
            if !self.bus.is_null() {
                g_object_unref(self.bus as *mut c_void);
                self.bus = null_mut();
            }
        }
    }
}

unsafe extern "C" fn process_key_event_cb(
    _engine: *mut IBusEngine,
    keyval: c_uint,
    _keycode: c_uint,
    state: c_uint,
    user_data: *mut c_void,
) -> c_int {
    guard_bool(|| {
        let session = unsafe { session_from_ptr(user_data) };
        match session {
            Some(session) => session.handle_key(keyval, state),
            None => FALSE,
        }
    })
}

unsafe extern "C" fn enable_cb(_engine: *mut IBusEngine, user_data: *mut c_void) {
    guard_void(|| {
        if let Some(session) = unsafe { session_from_ptr(user_data) } {
            session.refresh_settings();
        }
    });
}

unsafe extern "C" fn disable_cb(_engine: *mut IBusEngine, _user_data: *mut c_void) {
    // The legacy engine only logs disable notifications.
}

unsafe extern "C" fn focus_out_cb(_engine: *mut IBusEngine, user_data: *mut c_void) {
    guard_void(|| {
        if let Some(session) = unsafe { session_from_ptr(user_data) } {
            session.focus_out();
        }
    });
}

unsafe extern "C" fn candidate_clicked_cb(
    _engine: *mut IBusEngine,
    index: c_uint,
    _button: c_uint,
    _state: c_uint,
    user_data: *mut c_void,
) {
    guard_void(|| {
        if let Some(session) = unsafe { session_from_ptr(user_data) } {
            session.candidate_clicked(index);
        }
    });
}

unsafe extern "C" fn engine_destroy_cb(_engine: *mut IBusEngine, user_data: *mut c_void) {
    guard_void(|| {
        let session = match unsafe { session_from_ptr(user_data) } {
            Some(session) => session,
            None => return,
        };
        if session.destroyed {
            return;
        }
        session.destroyed = true;

        // Do not free the Rust session inside the destroy emission. A key or
        // UI callback may still be on the stack; the idle callback runs after
        // that stack has unwound and removes the session instead.
        let source = unsafe {
            g_idle_add(
                G_PRIORITY_DEFAULT_IDLE,
                session_destroy_idle_cb as *const c_void,
                user_data,
            )
        };
        if source == 0 {
            eprintln!("ibus-openbangla: could not schedule engine session cleanup");
        } else {
            session.destroy_source = source;
        }
    });
}

unsafe extern "C" fn session_destroy_idle_cb(user_data: *mut c_void) -> c_int {
    guard_bool(|| {
        let runtime_ptr = match unsafe { session_from_ptr(user_data) } {
            Some(session) if session.destroyed => {
                session.destroy_source = 0;
                session.runtime
            }
            _ => return FALSE,
        };
        let runtime = match unsafe { runtime_from_ptr(runtime_ptr as *mut c_void) } {
            Some(runtime) => runtime,
            None => return FALSE,
        };
        drop(runtime.sessions.remove(user_data as *mut EngineSession));
        FALSE
    })
}

unsafe extern "C" fn create_engine_cb(
    _factory: *mut IBusFactory,
    engine_name: *const c_char,
    user_data: *mut c_void,
) -> *mut IBusEngine {
    match catch_unwind(AssertUnwindSafe(|| {
        if engine_name.is_null() {
            return null_mut();
        }
        let runtime = unsafe { runtime_from_ptr(user_data) };
        let runtime = match runtime {
            Some(runtime) => runtime,
            None => return null_mut(),
        };
        let connection = unsafe { ibus_bus_get_connection(runtime.bus) };
        if connection.is_null() {
            return null_mut();
        }

        runtime.next_id = runtime.next_id.wrapping_add(1);
        let object_path =
            match CString::new(format!("/org/freedesktop/IBus/Engine/{}", runtime.next_id)) {
                Ok(path) => path,
                Err(_) => return null_mut(),
            };
        let ibus_engine = unsafe { ibus_engine_new(engine_name, object_path.as_ptr(), connection) };
        if ibus_engine.is_null() {
            return null_mut();
        }
        // Sink the new engine for the Rust session. The factory adds its own
        // reference when it accepts the returned object, so either owner can
        // release first without invalidating the other.
        let ibus_engine =
            unsafe { g_object_ref_sink(ibus_engine as *mut c_void) as *mut IBusEngine };
        if ibus_engine.is_null() {
            return null_mut();
        }
        let table = unsafe { ibus_lookup_table_new(LOOKUP_PAGE_SIZE, 0, TRUE, TRUE) };
        if table.is_null() {
            unsafe {
                g_object_unref(ibus_engine as *mut c_void);
            }
            return null_mut();
        }
        if unsafe { g_object_ref_sink(table as *mut c_void) }.is_null() {
            unsafe {
                g_object_unref(table as *mut c_void);
                g_object_unref(ibus_engine as *mut c_void);
            }
            return null_mut();
        }

        let runtime_ptr = runtime as *mut Runtime;
        let session = Box::new(EngineSession::new(
            runtime.config.clone(),
            runtime.settings.clone(),
            ibus_engine,
            table,
            object_path,
            runtime_ptr,
        ));
        session.update_orientation();
        let session_ptr = runtime.sessions.insert(session);
        let session_data = session_ptr as *mut c_void;

        connect_signal(
            ibus_engine as *mut c_void,
            b"process-key-event\0",
            process_key_event_cb as *const c_void,
            session_data,
        );
        connect_signal(
            ibus_engine as *mut c_void,
            b"enable\0",
            enable_cb as *const c_void,
            session_data,
        );
        connect_signal(
            ibus_engine as *mut c_void,
            b"disable\0",
            disable_cb as *const c_void,
            session_data,
        );
        connect_signal(
            ibus_engine as *mut c_void,
            b"focus-out\0",
            focus_out_cb as *const c_void,
            session_data,
        );
        connect_signal(
            ibus_engine as *mut c_void,
            b"candidate-clicked\0",
            candidate_clicked_cb as *const c_void,
            session_data,
        );
        connect_signal(
            ibus_engine as *mut c_void,
            b"destroy\0",
            engine_destroy_cb as *const c_void,
            session_data,
        );
        ibus_engine
    })) {
        Ok(engine) => engine,
        Err(_) => {
            eprintln!("ibus-openbangla: could not create an iBus engine");
            null_mut()
        }
    }
}

unsafe extern "C" fn disconnected_cb(_bus: *mut IBusBus, _user_data: *mut c_void) {
    unsafe {
        ibus_quit();
    }
}

fn register_component(bus: *mut IBusBus, keepalive: &mut Vec<CString>) -> Result<(), IbusError> {
    let data_dir = Paths::system_data_dir().to_string_lossy().into_owned();
    let strings = vec![
        CString::new("org.freedesktop.IBus.OpenBangla").unwrap(),
        CString::new("OpenBangla Keyboard").unwrap(),
        CString::new(env!("CARGO_PKG_VERSION")).unwrap(),
        CString::new("GPL 3").unwrap(),
        CString::new("See AboutBox").unwrap(),
        CString::new("http://openbangla.github.io/").unwrap(),
        CString::new(format!("{data_dir}/ibus-openbangla --ibus")).unwrap(),
        CString::new("openbangla-keyboard").unwrap(),
    ];
    let component = unsafe {
        ibus_component_new(
            strings[0].as_ptr(),
            strings[1].as_ptr(),
            strings[2].as_ptr(),
            strings[3].as_ptr(),
            strings[4].as_ptr(),
            strings[5].as_ptr(),
            strings[6].as_ptr(),
            strings[7].as_ptr(),
        )
    };
    if component.is_null() {
        return Err(ffi_error("could not create the iBus component"));
    }
    let component = unsafe { g_object_ref_sink(component as *mut c_void) as *mut IBusComponent };
    if component.is_null() {
        return Err(ffi_error("could not sink the iBus component"));
    }
    let _component = ComponentGuard(component);

    let engine_strings = vec![
        CString::new("OpenBangla").unwrap(),
        CString::new("OpenBangla Keyboard").unwrap(),
        CString::new("OpenBangla Keyboard IME for iBus").unwrap(),
        CString::new("bn").unwrap(),
        CString::new("GPL 3").unwrap(),
        CString::new("See About Dialog").unwrap(),
        CString::new(format!("{data_dir}/icons/OpenBangla-Keyboard.png")).unwrap(),
        CString::new("default").unwrap(),
    ];
    let description = unsafe {
        ibus_engine_desc_new(
            engine_strings[0].as_ptr(),
            engine_strings[1].as_ptr(),
            engine_strings[2].as_ptr(),
            engine_strings[3].as_ptr(),
            engine_strings[4].as_ptr(),
            engine_strings[5].as_ptr(),
            engine_strings[6].as_ptr(),
            engine_strings[7].as_ptr(),
        )
    };
    if description.is_null() {
        return Err(ffi_error("could not create the iBus engine description"));
    }
    unsafe {
        ibus_component_add_engine(component, description);
    }

    // Keep every string alive until the main loop has returned. This is
    // stronger than the C API's duplication guarantee and mirrors the legacy
    // process-lifetime allocations.
    keepalive.extend(strings);
    keepalive.extend(engine_strings);

    if unsafe { ibus_bus_register_component(bus, component) } == FALSE {
        return Err(ffi_error("could not register the iBus component"));
    }
    let engine_name = CString::new("OpenBangla").unwrap();
    unsafe {
        ibus_bus_set_global_engine_async(
            bus,
            engine_name.as_ptr(),
            -1,
            null_mut(),
            None,
            null_mut(),
        );
    }
    keepalive.push(engine_name);
    Ok(())
}

/// Start the safe iBus runtime. All native calls and callback pointer access
/// are contained in this module.
pub(crate) fn run(config: Config, settings: Settings, ibus_mode: bool) -> Result<(), IbusError> {
    unsafe {
        ibus_init();
    }

    let bus = unsafe { ibus_bus_new() };
    if bus.is_null() {
        return Err(ffi_error("could not connect to the iBus bus"));
    }
    // These strings are used by component registration and the asynchronous
    // global-engine request. Declare them before Runtime so Runtime is dropped
    // first during both normal shutdown and startup errors.
    let mut keepalive = Vec::new();
    let mut runtime = Box::new(Runtime {
        config,
        settings,
        bus,
        factory: null_mut(),
        sessions: SessionStore::new(),
        next_id: 0,
    });
    let connection = unsafe { ibus_bus_get_connection(runtime.bus) };
    if connection.is_null() {
        return Err(ffi_error("the iBus bus has no D-Bus connection"));
    }
    let factory = unsafe { ibus_factory_new(connection) };
    if factory.is_null() {
        return Err(ffi_error("could not create the iBus factory"));
    }
    let factory = unsafe { g_object_ref_sink(factory as *mut c_void) as *mut IBusFactory };
    if factory.is_null() {
        return Err(ffi_error("could not sink the iBus factory"));
    }
    runtime.factory = factory;
    let runtime_ptr = &mut *runtime as *mut Runtime;
    connect_signal(
        bus as *mut c_void,
        b"disconnected\0",
        disconnected_cb as *const c_void,
        null_mut(),
    );
    connect_signal(
        factory as *mut c_void,
        b"create-engine\0",
        create_engine_cb as *const c_void,
        runtime_ptr as *mut c_void,
    );

    if ibus_mode {
        let name = CString::new("org.freedesktop.IBus.OpenBangla").unwrap();
        if unsafe { ibus_bus_request_name(bus, name.as_ptr(), 0) } == 0 {
            return Err(ffi_error("could not request the OpenBangla iBus name"));
        }
        keepalive.push(name);
    } else {
        register_component(bus, &mut keepalive)?;
    }

    unsafe {
        ibus_main();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{original_candidate_index, SessionStore};
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };

    #[test]
    fn page_two_rebased_click_selects_the_original_candidate() {
        let candidates: Vec<String> = (0..40).map(|index| format!("candidate-{index}")).collect();
        let original = original_candidate_index(10, 20, 10, candidates.len()).unwrap();

        assert_eq!(candidates[original], "candidate-20");
        assert_ne!(candidates[original], "candidate-10");
    }

    #[test]
    fn unpaged_tables_and_invalid_clicks_are_handled() {
        assert_eq!(original_candidate_index(15, 15, 10, 20), Some(15));
        assert_eq!(original_candidate_index(20, 15, 10, 20), None);
        assert_eq!(original_candidate_index(30, 20, 10, 40), None);
        assert_eq!(original_candidate_index(0, 0, 0, 40), None);
    }

    #[test]
    fn session_store_removes_and_drops_only_the_requested_session() {
        struct Tracked(Arc<AtomicUsize>);

        impl Drop for Tracked {
            fn drop(&mut self) {
                self.0.fetch_add(1, Ordering::SeqCst);
            }
        }

        let drops = Arc::new(AtomicUsize::new(0));
        let mut store = SessionStore::new();
        let first = store.insert(Box::new(Tracked(drops.clone())));
        for _ in 0..8 {
            store.insert(Box::new(Tracked(drops.clone())));
        }
        assert_eq!(store.len(), 9);

        let removed = store.remove(first).expect("first session should exist");
        assert_eq!(store.len(), 8);
        drop(removed);
        assert_eq!(drops.load(Ordering::SeqCst), 1);
        assert!(store.remove(first).is_none());

        store.clear();
        assert_eq!(store.len(), 0);
        assert_eq!(drops.load(Ordering::SeqCst), 9);
    }
}
