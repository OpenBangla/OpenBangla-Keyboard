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
    collections::HashMap,
    ffi::{CStr, CString},
    os::raw::{c_char, c_int, c_uint, c_ulong, c_void},
    panic::{catch_unwind, AssertUnwindSafe},
    ptr::null_mut,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, Mutex, OnceLock,
    },
};

use riti::config::Config;

use super::{keycode::RELEASE_MASK, IbusError};
use crate::{
    engine::Engine,
    paths::{quote_command_argument, Paths},
    settings::Settings,
};

const FALSE: c_int = 0;
const TRUE: c_int = 1;
const ORIENTATION_HORIZONTAL: c_int = 0;
const ORIENTATION_VERTICAL: c_int = 1;
const LOOKUP_PAGE_SIZE: c_uint = 10;
const G_PRIORITY_DEFAULT_IDLE: c_int = 200;
const G_SIGNAL_MATCH_FUNC_DATA: c_int = (1 << 3) | (1 << 4);

static NEXT_RUNTIME_ID: AtomicUsize = AtomicUsize::new(1);
static NEXT_SESSION_ID: AtomicUsize = AtomicUsize::new(1);
static NEXT_CALLBACK_ID: AtomicUsize = AtomicUsize::new(1);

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
    fn ibus_object_destroy(object: *mut c_void);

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
    fn ibus_engine_update_lookup_table(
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
    fn ibus_lookup_table_get_candidate(table: *mut IBusLookupTable, index: c_uint)
        -> *mut IBusText;
    fn ibus_lookup_table_set_orientation(table: *mut IBusLookupTable, orientation: c_int);

    fn ibus_text_new_from_string(text: *const c_char) -> *mut IBusText;
    fn ibus_text_get_length(text: *mut IBusText) -> c_uint;
    fn ibus_text_get_text(text: *mut IBusText) -> *const c_char;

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
    fn g_object_ref(object: *mut c_void) -> *mut c_void;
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
    fn g_idle_add_full(
        priority: c_int,
        function: *const c_void,
        data: *mut c_void,
        notify: *const c_void,
    ) -> c_uint;
    fn g_source_remove(source_id: c_uint) -> c_int;
}

#[cfg(test)]
std::thread_local! {
    static FAIL_IDLE_ALLOCATION: std::cell::Cell<bool> =
        const { std::cell::Cell::new(false) };
    static NATIVE_REENTRANCY_HOOK: std::cell::RefCell<Option<Box<dyn FnMut()>>> =
        const { std::cell::RefCell::new(None) };
    static NATIVE_UNREF_REENTRANCY_HOOK: std::cell::RefCell<Option<Box<dyn FnMut()>>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
fn run_native_reentrancy_hook() {
    let hook = NATIVE_REENTRANCY_HOOK.with(|slot| slot.take());
    if let Some(mut hook) = hook {
        hook();
    }
}

#[cfg(test)]
fn run_native_unref_reentrancy_hook() {
    let hook = NATIVE_UNREF_REENTRANCY_HOOK.with(|slot| slot.take());
    if let Some(mut hook) = hook {
        hook();
    }
}

fn add_idle_source(function: *const c_void, data: *mut c_void, notify: *const c_void) -> c_uint {
    #[cfg(test)]
    if FAIL_IDLE_ALLOCATION.with(|flag| flag.get()) {
        return 0;
    }
    unsafe { g_idle_add_full(G_PRIORITY_DEFAULT_IDLE, function, data, notify) }
}

/// Map a GTK page-local click to the original suggestion index using the
/// current native lookup-table cursor and page size.
fn paged_candidate_index(
    click_index: usize,
    cursor_pos: usize,
    page_size: usize,
    suggestion_count: usize,
) -> Option<usize> {
    if page_size == 0 || click_index >= page_size || cursor_pos >= suggestion_count {
        return None;
    }
    let page_begin = (cursor_pos / page_size).checked_mul(page_size)?;
    let original = page_begin.checked_add(click_index)?;
    if original < suggestion_count {
        Some(original)
    } else {
        None
    }
}

// Boxes keep session addresses stable when the vector grows.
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

    fn contains(&self, ptr: *const T) -> bool {
        self.sessions
            .iter()
            .any(|session| std::ptr::eq(&**session, ptr))
    }

    #[cfg(test)]
    fn clear(&mut self) {
        self.sessions.clear();
    }

    fn take(&mut self) -> Vec<Box<T>> {
        std::mem::take(&mut self.sessions)
    }
}

struct Runtime {
    id: usize,
    config: Config,
    settings: Settings,
    alive: Arc<AtomicBool>,
    bus: *mut IBusBus,
    factory: *mut IBusFactory,
    factory_callback_id: usize,
    sessions: SessionStore<EngineSession>,
    next_id: c_uint,
}

/// The native references are owned by this shared allocation. Every
/// `NativeSession` clone keeps the objects alive until the last clone drops;
/// destroying a session only emits the native destroy signals and prevents
/// further use. This is what makes a handle safe across reentrant callbacks.
struct NativeObjects {
    ibus_engine: *mut IBusEngine,
    table: *mut IBusLookupTable,
    destroyed: AtomicBool,
    destroy_called: AtomicBool,
    // Changes made through this adapter invalidate candidate-click snapshots.
    // Native-only changes are also detected by comparing table contents.
    generation: AtomicUsize,
}

impl Drop for NativeObjects {
    fn drop(&mut self) {
        unsafe {
            if !self.table.is_null() {
                g_object_unref(self.table as *mut c_void);
            }
            if !self.ibus_engine.is_null() {
                g_object_unref(self.ibus_engine as *mut c_void);
            }
        }
    }
}

/// An owned copy of the native objects used by one session. Native calls use
/// this handle after any Rust session-state borrow has ended, so reentrant
/// callbacks cannot alias a `&mut EngineSession` across an iBus call.
#[derive(Clone)]
struct NativeSession {
    objects: Arc<NativeObjects>,
}

impl NativeSession {
    fn new(ibus_engine: *mut IBusEngine, table: *mut IBusLookupTable) -> Self {
        Self {
            objects: Arc::new(NativeObjects {
                ibus_engine,
                table,
                destroyed: AtomicBool::new(false),
                destroy_called: AtomicBool::new(false),
                generation: AtomicUsize::new(0),
            }),
        }
    }
}

impl std::ops::Deref for NativeSession {
    type Target = NativeObjects;

    fn deref(&self) -> &Self::Target {
        &self.objects
    }
}

/// A consistent copy of the native table used to validate a candidate click.
/// Candidate bytes are copied because iBus returns borrowed text objects.
#[derive(Clone, Debug, PartialEq, Eq)]
struct NativeTableState {
    generation: usize,
    count: usize,
    cursor_pos: usize,
    page_size: usize,
    candidates: Vec<Vec<u8>>,
}

impl NativeTableState {
    fn matches_suggestions(&self, suggestions: &[String]) -> bool {
        self.count == suggestions.len()
            && self.candidates.len() == suggestions.len()
            && self
                .candidates
                .iter()
                .zip(suggestions)
                .all(|(native, rust)| native.as_slice() == rust.as_bytes())
    }
}

struct EngineSession {
    id: usize,
    callback_id: usize,
    engine: Engine,
    settings: Settings,
    native: NativeSession,
    runtime: *mut Runtime,
    runtime_alive: Arc<AtomicBool>,
    destroyed: bool,
    destroy_source: c_uint,
    callback_depth: usize,
    // iBus duplicates the path, but retaining it also covers implementations
    // which retain the pointer for the lifetime of the engine object.
    _object_path: CString,
}

struct DestroyRequest {
    runtime: *mut Runtime,
    runtime_alive: Arc<AtomicBool>,
    session: *mut EngineSession,
}

// Native signal data is an opaque, monotonically increasing ID rather than a
// pointer to a session or runtime. Looking up the ID never dereferences stale
// user_data. A zero session ID denotes a runtime-only factory callback.
struct CallbackContext {
    runtime: usize,
    session: usize,
    runtime_id: usize,
    session_id: usize,
    runtime_alive: Arc<AtomicBool>,
    active: AtomicBool,
}

fn callback_registry() -> &'static Mutex<HashMap<usize, Arc<CallbackContext>>> {
    static REGISTRY: OnceLock<Mutex<HashMap<usize, Arc<CallbackContext>>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

fn callback_user_data(id: usize) -> *mut c_void {
    id as *mut c_void
}

fn register_callback(runtime: &mut Runtime, session: *mut EngineSession) -> usize {
    let id = NEXT_CALLBACK_ID.fetch_add(1, Ordering::Relaxed);
    let session_id = if session.is_null() {
        0
    } else {
        unsafe { (*session).id }
    };
    let context = Arc::new(CallbackContext {
        runtime: runtime as *mut Runtime as usize,
        session: session as usize,
        runtime_id: runtime.id,
        session_id,
        runtime_alive: runtime.alive.clone(),
        active: AtomicBool::new(true),
    });
    callback_registry()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .insert(id, context);
    if !session.is_null() {
        unsafe {
            (*session).callback_id = id;
        }
    }
    id
}

fn attach_callback(runtime: &mut Runtime, session: *mut EngineSession) -> usize {
    register_callback(runtime, session)
}

fn attach_runtime_callback(runtime: &mut Runtime) -> usize {
    let id = register_callback(runtime, null_mut());
    runtime.factory_callback_id = id;
    id
}

fn unregister_callback(id: usize) {
    if id == 0 {
        return;
    }
    let context = callback_registry()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .remove(&id);
    if let Some(context) = context {
        context.active.store(false, Ordering::SeqCst);
    }
}

fn callback_context(user_data: *mut c_void) -> Option<Arc<CallbackContext>> {
    let id = user_data as usize;
    if id == 0 {
        return None;
    }
    callback_registry()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .get(&id)
        .cloned()
}

impl EngineSession {
    fn new(
        config: Config,
        settings: Settings,
        ibus_engine: *mut IBusEngine,
        table: *mut IBusLookupTable,
        object_path: CString,
        runtime: *mut Runtime,
        runtime_alive: Arc<AtomicBool>,
    ) -> Self {
        let mut engine = Engine::new(config);
        engine.set_candidate_horizontal(settings.candidate_win_horizontal);
        engine.set_enter_closes_preview(settings.enter_key_closes_prev_win);
        let native = NativeSession::new(ibus_engine, table);
        Self {
            id: NEXT_SESSION_ID.fetch_add(1, Ordering::Relaxed),
            callback_id: 0,
            engine,
            settings,
            native,
            runtime,
            runtime_alive,
            destroyed: false,
            destroy_source: 0,
            callback_depth: 0,
            _object_path: object_path,
        }
    }
}

impl NativeSession {
    /// Run the test reentrancy hook after a native call, then refuse any
    /// subsequent native access if that call disposed this session.
    fn native_call_finished(&self) -> bool {
        #[cfg(test)]
        run_native_reentrancy_hook();
        !self.destroyed.load(Ordering::SeqCst)
    }

    fn note_table_changed(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
    }

    fn update_orientation(&self, horizontal: bool) {
        if self.destroyed.load(Ordering::SeqCst) || self.table.is_null() {
            return;
        }
        let orientation = if horizontal {
            ORIENTATION_HORIZONTAL
        } else {
            ORIENTATION_VERTICAL
        };
        unsafe {
            ibus_lookup_table_set_orientation(self.table, orientation);
        }
        if self.native_call_finished() {
            self.note_table_changed();
        }
    }

    fn hide_candidate_ui(&self) {
        if self.destroyed.load(Ordering::SeqCst) {
            return;
        }
        if !self.table.is_null() {
            unsafe {
                ibus_lookup_table_clear(self.table);
            }
            if !self.native_call_finished() {
                return;
            }
            self.note_table_changed();
        }
        if !self.ibus_engine.is_null() {
            unsafe {
                ibus_engine_hide_auxiliary_text(self.ibus_engine);
            }
            if !self.native_call_finished() {
                return;
            }
            unsafe {
                ibus_engine_hide_lookup_table(self.ibus_engine);
            }
            let _ = self.native_call_finished();
        }
    }

    fn reset_ui(&self) {
        if self.destroyed.load(Ordering::SeqCst) {
            return;
        }
        self.hide_candidate_ui();
        if self.destroyed.load(Ordering::SeqCst) || self.ibus_engine.is_null() {
            return;
        }
        unsafe {
            ibus_engine_hide_preedit_text(self.ibus_engine);
        }
        let _ = self.native_call_finished();
    }

    fn update_preedit(&self, value: &str) -> Result<(), IbusError> {
        if self.destroyed.load(Ordering::SeqCst) || self.ibus_engine.is_null() {
            return Ok(());
        }
        let value =
            CString::new(value).map_err(|_| ffi_error("preedit text contains a NUL byte"))?;
        let text = unsafe { ibus_text_new_from_string(value.as_ptr()) };
        if !self.native_call_finished() {
            return Ok(());
        }
        if text.is_null() {
            return Err(ffi_error("could not allocate iBus preedit text"));
        }
        let length = unsafe { ibus_text_get_length(text) };
        if !self.native_call_finished() {
            return Ok(());
        }
        unsafe {
            ibus_engine_update_preedit_text(self.ibus_engine, text, length, TRUE);
        }
        let _ = self.native_call_finished();
        Ok(())
    }

    fn update_lookup_table(
        &self,
        suggestions: &[String],
        auxiliary: &str,
        selected: usize,
    ) -> Result<(), IbusError> {
        if selected >= suggestions.len() {
            self.reset_ui();
            return Err(ffi_error(
                "selected candidate is outside the suggestion list",
            ));
        }
        let suggestion_strings = match suggestions
            .iter()
            .map(|suggestion| {
                CString::new(suggestion.as_str())
                    .map_err(|_| ffi_error("candidate text contains a NUL byte"))
            })
            .collect::<Result<Vec<_>, _>>()
        {
            Ok(strings) => strings,
            Err(error) => {
                self.reset_ui();
                return Err(error);
            }
        };
        let auxiliary = match CString::new(auxiliary) {
            Ok(auxiliary) => auxiliary,
            Err(_) => {
                self.reset_ui();
                return Err(ffi_error("auxiliary text contains a NUL byte"));
            }
        };
        if self.destroyed.load(Ordering::SeqCst)
            || self.ibus_engine.is_null()
            || self.table.is_null()
        {
            return Ok(());
        }

        unsafe {
            ibus_lookup_table_clear(self.table);
        }
        if !self.native_call_finished() {
            return Ok(());
        }
        self.note_table_changed();

        for suggestion in &suggestion_strings {
            let text = unsafe { ibus_text_new_from_string(suggestion.as_ptr()) };
            if !self.native_call_finished() {
                return Ok(());
            }
            if text.is_null() {
                self.reset_ui();
                return Err(ffi_error("could not allocate an iBus candidate"));
            }
            unsafe {
                ibus_lookup_table_append_candidate(self.table, text);
            }
            if !self.native_call_finished() {
                return Ok(());
            }
            self.note_table_changed();
        }

        let native_count =
            unsafe { ibus_lookup_table_get_number_of_candidates(self.table) } as usize;
        if !self.native_call_finished() {
            return Ok(());
        }
        if native_count != suggestion_strings.len() {
            self.reset_ui();
            return Err(ffi_error("native and Rust candidate counts differ"));
        }
        unsafe {
            ibus_lookup_table_set_cursor_pos(self.table, selected as c_uint);
        }
        if !self.native_call_finished() {
            return Ok(());
        }
        self.note_table_changed();

        // Create auxiliary text last. If allocation fails, reset_ui clears
        // any candidates already appended to the native table.
        let auxiliary_text = unsafe { ibus_text_new_from_string(auxiliary.as_ptr()) };
        if !self.native_call_finished() {
            return Ok(());
        }
        if auxiliary_text.is_null() {
            self.reset_ui();
            return Err(ffi_error("could not allocate iBus auxiliary text"));
        }
        unsafe {
            ibus_engine_update_auxiliary_text(self.ibus_engine, auxiliary_text, TRUE);
        }
        if !self.native_call_finished() {
            return Ok(());
        }
        unsafe {
            ibus_engine_update_lookup_table(self.ibus_engine, self.table, TRUE);
        }
        let _ = self.native_call_finished();
        Ok(())
    }

    fn commit_text(&self, value: &str) {
        if self.destroyed.load(Ordering::SeqCst) {
            return;
        }
        if !self.ibus_engine.is_null() {
            if let Ok(value) = CString::new(value) {
                let text = unsafe { ibus_text_new_from_string(value.as_ptr()) };
                if !self.native_call_finished() {
                    return;
                }
                if !text.is_null() {
                    unsafe {
                        ibus_engine_commit_text(self.ibus_engine, text);
                    }
                    let _ = self.native_call_finished();
                }
            }
        }
        self.reset_ui();
    }

    fn table_state(&self) -> Option<NativeTableState> {
        if self.destroyed.load(Ordering::SeqCst) || self.table.is_null() {
            return None;
        }
        let generation = self.generation.load(Ordering::SeqCst);
        let count = unsafe { ibus_lookup_table_get_number_of_candidates(self.table) } as usize;
        if !self.native_call_finished() {
            return None;
        }
        let cursor_pos = unsafe { ibus_lookup_table_get_cursor_pos(self.table) } as usize;
        if !self.native_call_finished() {
            return None;
        }
        let page_size = unsafe { ibus_lookup_table_get_page_size(self.table) } as usize;
        if !self.native_call_finished() {
            return None;
        }

        let mut candidates = Vec::new();
        for index in 0..count {
            if self.destroyed.load(Ordering::SeqCst) {
                return None;
            }
            let text = unsafe { ibus_lookup_table_get_candidate(self.table, index as c_uint) };
            if !self.native_call_finished() || text.is_null() {
                return None;
            }
            // Keep the borrowed candidate alive while a reentrant callback can
            // replace the table. The bytes are copied before the reference is
            // released, so no native pointer escapes this snapshot.
            let text = unsafe { g_object_ref(text as *mut c_void) as *mut IBusText };
            let bytes = (|| {
                // The unref below is reached on every return from this closure.
                if !self.native_call_finished() || text.is_null() {
                    return None;
                }
                let value = unsafe { ibus_text_get_text(text) };
                if !self.native_call_finished() || value.is_null() {
                    return None;
                }
                let bytes = unsafe { CStr::from_ptr(value) }.to_bytes().to_vec();
                if !self.native_call_finished() {
                    return None;
                }
                Some(bytes)
            })();
            if !text.is_null() {
                unsafe {
                    g_object_unref(text as *mut c_void);
                }
                #[cfg(test)]
                run_native_unref_reentrancy_hook();
                if self.destroyed.load(Ordering::SeqCst) || !self.native_call_finished() {
                    return None;
                }
            }
            candidates.push(bytes?);
        }
        if !self.native_call_finished() || generation != self.generation.load(Ordering::SeqCst) {
            return None;
        }
        Some(NativeTableState {
            generation,
            count,
            cursor_pos,
            page_size,
            candidates,
        })
    }

    fn destroy(&self) {
        self.destroyed.store(true, Ordering::SeqCst);
        if self.destroy_called.swap(true, Ordering::SeqCst) {
            return;
        }
        unsafe {
            if !self.ibus_engine.is_null() {
                ibus_object_destroy(self.ibus_engine as *mut c_void);
            }
            if !self.table.is_null() {
                ibus_object_destroy(self.table as *mut c_void);
            }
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
        let callback_data = callback_user_data(self.callback_id);
        unregister_callback(self.callback_id);
        self.callback_id = 0;
        let native = self.native.clone();
        if !native.ibus_engine.is_null() {
            disconnect_session_callbacks(native.ibus_engine, callback_data);
        }
        native.destroy();
    }
}

struct NativeObjectsGuard {
    engine: *mut IBusEngine,
    table: *mut IBusLookupTable,
}

impl NativeObjectsGuard {
    fn new(engine: *mut IBusEngine, table: *mut IBusLookupTable) -> Self {
        Self { engine, table }
    }

    fn disarm(&mut self) {
        self.engine = null_mut();
        self.table = null_mut();
    }
}

impl Drop for NativeObjectsGuard {
    fn drop(&mut self) {
        unsafe {
            if !self.engine.is_null() {
                ibus_object_destroy(self.engine as *mut c_void);
                g_object_unref(self.engine as *mut c_void);
                self.engine = null_mut();
            }
            if !self.table.is_null() {
                ibus_object_destroy(self.table as *mut c_void);
                g_object_unref(self.table as *mut c_void);
                self.table = null_mut();
            }
        }
    }
}

struct ComponentGuard(*mut IBusComponent);

impl Drop for ComponentGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                ibus_object_destroy(self.0 as *mut c_void);
            }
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

fn request_name_succeeded(reply: c_uint) -> bool {
    // ibus_bus_request_name returns a GDBusRequestNameReply, not a boolean.
    // EXISTS and IN_QUEUE do not give this process ownership of the name.
    matches!(reply, 1 | 4) // PRIMARY_OWNER | ALREADY_OWNER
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

/// Run a short, pure Rust state operation with scoped raw-pointer access.
/// The closure must not call native code: native work uses `NativeSession`
/// after this reference has ended.
unsafe fn with_session<R>(
    ptr: *mut EngineSession,
    callback: impl FnOnce(&mut EngineSession) -> R,
) -> Option<R> {
    if ptr.is_null() {
        None
    } else {
        Some(callback(unsafe { &mut *ptr }))
    }
}

/// Runtime state access has the same scoped, pure-Rust contract as sessions.
unsafe fn with_runtime<R>(
    ptr: *mut Runtime,
    callback: impl FnOnce(&mut Runtime) -> R,
) -> Option<R> {
    if ptr.is_null() {
        None
    } else {
        Some(callback(unsafe { &mut *ptr }))
    }
}

/// Destroy requests are owned by GLib. Read their fields in a short immutable
/// scope and never keep that reference alive across session destruction.
unsafe fn with_request<R>(
    ptr: *mut c_void,
    callback: impl FnOnce(&DestroyRequest) -> R,
) -> Option<R> {
    if ptr.is_null() {
        None
    } else {
        Some(callback(unsafe { &*(ptr as *const DestroyRequest) }))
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
    #[cfg(test)]
    run_native_reentrancy_hook();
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
        self.alive.store(false, Ordering::SeqCst);
        let callback_data = callback_user_data(self.factory_callback_id);
        unregister_callback(self.factory_callback_id);
        self.factory_callback_id = 0;
        if !self.factory.is_null() && !callback_data.is_null() {
            disconnect_signal(
                self.factory as *mut c_void,
                create_engine_cb as *const c_void,
                callback_data,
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
        // native references. Take the store first so session destruction does
        // not occur while the store itself is borrowed. The factory and bus
        // are released afterwards so no callback can refer to this Runtime.
        let sessions = self.sessions.take();
        drop(sessions);
        unsafe {
            if !self.factory.is_null() {
                ibus_object_destroy(self.factory as *mut c_void);
                g_object_unref(self.factory as *mut c_void);
                self.factory = null_mut();
            }
            if !self.bus.is_null() {
                ibus_object_destroy(self.bus as *mut c_void);
                g_object_unref(self.bus as *mut c_void);
                self.bus = null_mut();
            }
        }
    }
}

struct CallbackGuard {
    context: Arc<CallbackContext>,
    session: *mut EngineSession,
    runtime: *mut Runtime,
    callback_id: usize,
}

impl CallbackGuard {
    fn new(user_data: *mut c_void) -> Option<Self> {
        // The lookup uses only the opaque ID. State references are scoped to
        // the validation closure and end before any native call.
        let context = callback_context(user_data)?;
        if context.session == 0 {
            return None;
        }
        if !context.active.load(Ordering::SeqCst) || !context.runtime_alive.load(Ordering::SeqCst) {
            return None;
        }

        let runtime_ptr = context.runtime as *mut Runtime;
        let session_ptr = context.session as *mut EngineSession;
        let valid = unsafe {
            with_runtime(runtime_ptr, |runtime| {
                if !runtime.alive.load(Ordering::SeqCst) || runtime.id != context.runtime_id {
                    return false;
                }
                // contains compares addresses only; it does not dereference a
                // stale session. A missing session makes the callback a no-op.
                if !runtime.sessions.contains(session_ptr) {
                    return false;
                }
                with_session(session_ptr, |session| {
                    if session.id != context.session_id || session.callback_id != user_data as usize
                    {
                        return false;
                    }
                    session.callback_depth += 1;
                    true
                })
                .unwrap_or(false)
            })
        }
        .unwrap_or(false);
        if !valid {
            return None;
        }
        Some(Self {
            context,
            session: session_ptr,
            runtime: runtime_ptr,
            callback_id: user_data as usize,
        })
    }

    fn new_runtime(user_data: *mut c_void) -> Option<Self> {
        let context = callback_context(user_data)?;
        if context.session != 0 {
            return None;
        }
        if !context.active.load(Ordering::SeqCst) || !context.runtime_alive.load(Ordering::SeqCst) {
            return None;
        }

        let runtime_ptr = context.runtime as *mut Runtime;
        let valid = unsafe {
            with_runtime(runtime_ptr, |runtime| {
                runtime.alive.load(Ordering::SeqCst) && runtime.id == context.runtime_id
            })
        }
        .unwrap_or(false);
        if !valid {
            return None;
        }
        Some(Self {
            context,
            session: null_mut(),
            runtime: runtime_ptr,
            callback_id: user_data as usize,
        })
    }

    /// Revalidate the runtime without dereferencing its raw pointer after the
    /// shared liveness flag has been cleared. Runtime teardown clears that flag
    /// before releasing the runtime allocation.
    fn runtime_is_alive(&self) -> bool {
        if !self.context.active.load(Ordering::SeqCst)
            || !self.context.runtime_alive.load(Ordering::SeqCst)
        {
            return false;
        }
        unsafe {
            with_runtime(self.runtime, |runtime| {
                runtime.alive.load(Ordering::SeqCst) && runtime.id == self.context.runtime_id
            })
        }
        .unwrap_or(false)
    }

    /// Check both the runtime store and the session identity before a scoped
    /// session borrow. A destroyed session is no longer valid for UI commits.
    fn session_is_alive(&self) -> bool {
        if self.session.is_null() || !self.runtime_is_alive() {
            return false;
        }
        unsafe {
            with_runtime(self.runtime, |runtime| {
                if !runtime.alive.load(Ordering::SeqCst)
                    || runtime.id != self.context.runtime_id
                    || !runtime.sessions.contains(self.session)
                {
                    return false;
                }
                with_session(self.session, |session| {
                    session.id == self.context.session_id
                        && session.callback_id == self.callback_id
                        && !session.destroyed
                })
                .unwrap_or(false)
            })
        }
        .unwrap_or(false)
    }
}

impl Drop for CallbackGuard {
    fn drop(&mut self) {
        if self.session.is_null() || !self.context.runtime_alive.load(Ordering::SeqCst) {
            return;
        }
        // Remove the session only after both scoped borrows have ended. The
        // returned Box is dropped outside the runtime/session state accesses,
        // so native teardown cannot alias either one.
        let removed = unsafe {
            with_runtime(self.runtime, |runtime| {
                if !runtime.alive.load(Ordering::SeqCst)
                    || runtime.id != self.context.runtime_id
                    || !runtime.sessions.contains(self.session)
                {
                    return None;
                }
                with_session(self.session, |session| {
                    if session.id != self.context.session_id || session.callback_depth == 0 {
                        return None;
                    }
                    session.callback_depth -= 1;
                    if session.callback_depth == 0
                        && session.destroyed
                        && session.destroy_source == 0
                    {
                        runtime.sessions.remove(self.session)
                    } else {
                        None
                    }
                })
            })
        }
        .flatten();
        drop(removed);
    }
}

fn refresh_settings_at(ptr: *mut EngineSession) {
    let active = unsafe { with_session(ptr, |session| !session.destroyed) }.unwrap_or(false);
    if !active {
        return;
    }
    let settings = Settings::load();
    let horizontal = settings.candidate_win_horizontal;
    let result = unsafe {
        with_session(ptr, |session| {
            if session.destroyed {
                return None;
            }
            let config = match settings.to_riti_config() {
                Ok(config) => config,
                Err(error) => {
                    eprintln!("ibus-openbangla: could not refresh settings: {error}");
                    return None;
                }
            };
            session.engine.update_config(config);
            session
                .engine
                .set_candidate_horizontal(settings.candidate_win_horizontal);
            session
                .engine
                .set_enter_closes_preview(settings.enter_key_closes_prev_win);
            session.settings = settings;
            Some((session.native.clone(), horizontal))
        })
    };
    if let Some(Some((native, horizontal))) = result {
        native.update_orientation(horizontal);
    }
}

fn update_ui_at(ptr: *mut EngineSession) -> Result<(), IbusError> {
    let state = unsafe {
        with_session(ptr, |session| {
            if session.destroyed {
                return None;
            }
            Some((
                session.native.clone(),
                session.engine.suggestions(),
                session.engine.auxiliary_text(),
                session.engine.preedit(),
                session.engine.selected_index(),
            ))
        })
    };
    let Some(Some((native, suggestions, auxiliary, preedit, selected))) = state else {
        return Ok(());
    };

    let result = match (auxiliary, preedit) {
        (Some(auxiliary), Some(preedit)) => native
            .update_lookup_table(&suggestions, &auxiliary, selected)
            .and_then(|()| native.update_preedit(&preedit)),
        (None, Some(preedit)) => {
            native.hide_candidate_ui();
            native.update_preedit(&preedit)
        }
        _ => {
            native.reset_ui();
            Ok(())
        }
    };
    if result.is_err() {
        // A partial native update must not leave stale Rust suggestions
        // available for a later candidate click.
        unsafe {
            with_session(ptr, |session| session.engine.reset());
        }
        native.reset_ui();
    }
    result
}

fn handle_key_at(ptr: *mut EngineSession, keyval: c_uint, state: c_uint) -> c_int {
    let is_release = state & RELEASE_MASK != 0;
    if !is_release {
        let ongoing =
            unsafe { with_session(ptr, |session| session.engine.ongoing_input_session()) }
                .unwrap_or(true);
        if !ongoing {
            refresh_settings_at(ptr);
        }
    }
    let action = unsafe {
        with_session(ptr, |session| {
            if session.destroyed {
                return None;
            }
            Some((
                session.engine.handle_key(keyval, state),
                session.native.clone(),
            ))
        })
    }
    .flatten();
    let Some((action, native)) = action else {
        return FALSE;
    };
    if is_release {
        return FALSE;
    }

    let handled = action.handled;
    if let Some(commit) = action.commit {
        native.commit_text(&commit);
    } else if let Err(error) = update_ui_at(ptr) {
        eprintln!("ibus-openbangla: could not update candidate UI: {error}");
        return if handled { TRUE } else { FALSE };
    }
    if handled {
        TRUE
    } else {
        FALSE
    }
}

fn focus_out_at(ptr: *mut EngineSession) {
    let state = unsafe {
        with_session(ptr, |session| {
            if session.destroyed {
                return None;
            }
            let reset = session.engine.ongoing_input_session();
            if reset {
                session.engine.reset();
            }
            Some((session.native.clone(), reset))
        })
    };
    if let Some(Some((native, true))) = state {
        native.reset_ui();
    }
}

fn candidate_state_at(
    ptr: *mut EngineSession,
    guard: Option<&CallbackGuard>,
) -> Option<(NativeSession, Vec<String>, usize)> {
    if let Some(guard) = guard {
        if !guard.session_is_alive() {
            return None;
        }
    }
    unsafe {
        with_session(ptr, |session| {
            if session.destroyed {
                return None;
            }
            Some((
                session.native.clone(),
                session.engine.suggestions(),
                session.engine.selected_index(),
            ))
        })
    }
    .flatten()
}

#[cfg(test)]
fn candidate_clicked_at(ptr: *mut EngineSession, index: c_uint) -> Option<String> {
    candidate_clicked_at_inner(ptr, index, None)
}

fn candidate_clicked_at_guard(guard: &CallbackGuard, index: c_uint) -> Option<String> {
    candidate_clicked_at_inner(guard.session, index, Some(guard))
}

fn candidate_clicked_at_inner(
    ptr: *mut EngineSession,
    index: c_uint,
    guard: Option<&CallbackGuard>,
) -> Option<String> {
    let (native, suggestions, selected) = candidate_state_at(ptr, guard)?;
    let initial_state = native.table_state()?;
    if !initial_state.matches_suggestions(&suggestions)
        || initial_state.cursor_pos >= initial_state.count
        || initial_state.cursor_pos != selected
    {
        return None;
    }
    let original = paged_candidate_index(
        index as usize,
        initial_state.cursor_pos,
        initial_state.page_size,
        initial_state.count,
    )?;

    // A native getter can run a reentrant callback. Re-read both Rust and
    // native state, including candidate bytes, before committing. Counts,
    // cursor positions, and page sizes alone cannot detect native-only edits.
    let (current_native, current_suggestions, current_selected) = candidate_state_at(ptr, guard)?;
    if current_suggestions != suggestions
        || current_selected != selected
        || !Arc::ptr_eq(&current_native.objects, &native.objects)
    {
        return None;
    }
    let current_state = current_native.table_state()?;
    if current_state != initial_state || !current_state.matches_suggestions(&suggestions) {
        return None;
    }
    let current_original = paged_candidate_index(
        index as usize,
        current_state.cursor_pos,
        current_state.page_size,
        current_state.count,
    )?;
    if current_original != original {
        return None;
    }

    // table_state above may itself have reentered teardown. Validate once more
    // immediately before the pure-Rust commit and the owned native commit.
    if let Some(guard) = guard {
        if !guard.session_is_alive() {
            return None;
        }
    }
    let commit = unsafe {
        with_session(ptr, |session| {
            if session.destroyed
                || session.engine.suggestions() != suggestions
                || session.engine.selected_index() != selected
            {
                return None;
            }
            session
                .engine
                .commit_candidate(original)
                .map(|commit| (commit, session.native.clone()))
        })
    }
    .flatten()?;
    let (commit, native) = commit;
    native.commit_text(&commit);
    Some(commit)
}

unsafe extern "C" fn process_key_event_cb(
    _engine: *mut IBusEngine,
    keyval: c_uint,
    _keycode: c_uint,
    state: c_uint,
    user_data: *mut c_void,
) -> c_int {
    let callback_guard = match CallbackGuard::new(user_data) {
        Some(guard) => guard,
        None => return FALSE,
    };
    guard_bool(|| handle_key_at(callback_guard.session, keyval, state))
}

unsafe extern "C" fn enable_cb(_engine: *mut IBusEngine, user_data: *mut c_void) {
    let callback_guard = match CallbackGuard::new(user_data) {
        Some(guard) => guard,
        None => return,
    };
    guard_void(|| refresh_settings_at(callback_guard.session));
}

unsafe extern "C" fn disable_cb(_engine: *mut IBusEngine, _user_data: *mut c_void) {
    // The legacy engine only logs disable notifications.
}

unsafe extern "C" fn focus_out_cb(_engine: *mut IBusEngine, user_data: *mut c_void) {
    let callback_guard = match CallbackGuard::new(user_data) {
        Some(guard) => guard,
        None => return,
    };
    guard_void(|| focus_out_at(callback_guard.session));
}

unsafe extern "C" fn candidate_clicked_cb(
    _engine: *mut IBusEngine,
    index: c_uint,
    _button: c_uint,
    _state: c_uint,
    user_data: *mut c_void,
) {
    let callback_guard = match CallbackGuard::new(user_data) {
        Some(guard) => guard,
        None => return,
    };
    guard_void(|| {
        let _ = candidate_clicked_at_guard(&callback_guard, index);
    });
}

fn schedule_session_destroy_at(session_ptr: *mut EngineSession) {
    let state = unsafe {
        with_session(session_ptr, |session| {
            if session.destroyed {
                return None;
            }
            session.destroyed = true;
            session.native.destroyed.store(true, Ordering::SeqCst);
            Some((session.runtime, session.runtime_alive.clone()))
        })
    };
    let Some(Some((runtime, runtime_alive))) = state else {
        return;
    };

    // Do not free the Rust session inside the destroy emission. A key or UI
    // callback may still be on the stack; the idle callback runs after that
    // stack has unwound and removes the session instead.
    let request = Box::new(DestroyRequest {
        runtime,
        runtime_alive,
        session: session_ptr,
    });
    let request_ptr = Box::into_raw(request);
    // On success GLib owns the request until the idle source is destroyed.
    // On failure this branch retains ownership and must reclaim it.
    let source = add_idle_source(
        session_destroy_idle_cb as *const c_void,
        request_ptr as *mut c_void,
        destroy_request_notify as *const c_void,
    );
    if source == 0 {
        eprintln!("ibus-openbangla: could not schedule engine session cleanup");
        unsafe {
            destroy_request_notify(request_ptr as *mut c_void);
        }
        // CallbackGuard removes the session at the outermost callback exit.
        // Removing it here would violate the destroy deferral rule.
    } else {
        unsafe {
            with_session(session_ptr, |session| session.destroy_source = source);
        }
    }
}

unsafe extern "C" fn engine_destroy_cb(_engine: *mut IBusEngine, user_data: *mut c_void) {
    let callback_guard = match CallbackGuard::new(user_data) {
        Some(guard) => guard,
        None => return,
    };
    let session_ptr = callback_guard.session;
    guard_void(|| schedule_session_destroy_at(session_ptr));
}

unsafe extern "C" fn session_destroy_idle_cb(user_data: *mut c_void) -> c_int {
    guard_bool(|| {
        let request = unsafe {
            with_request(user_data, |request| {
                (
                    request.runtime_alive.clone(),
                    request.runtime,
                    request.session as *mut EngineSession,
                )
            })
        };
        let Some((runtime_alive, runtime_ptr, session_ptr)) = request else {
            return FALSE;
        };
        if !runtime_alive.load(Ordering::SeqCst) {
            return FALSE;
        }
        // The request is owned by GLib, but the session may already have been
        // removed during teardown. Check the store before dereferencing it.
        let removed = unsafe {
            with_runtime(runtime_ptr, |runtime| {
                if !runtime.alive.load(Ordering::SeqCst) || !runtime.sessions.contains(session_ptr)
                {
                    return None;
                }
                let remove = with_session(session_ptr, |session| {
                    if !session.destroyed {
                        return false;
                    }
                    // The idle source has run. If an outer callback is still
                    // active, its guard performs the removal at depth zero.
                    session.destroy_source = 0;
                    session.callback_depth == 0
                })
                .unwrap_or(false);
                if remove {
                    runtime.sessions.remove(session_ptr)
                } else {
                    None
                }
            })
        }
        .flatten();
        // Native session destruction happens after all scoped references end.
        drop(removed);
        FALSE
    })
}

unsafe extern "C" fn destroy_request_notify(data: *mut c_void) {
    if !data.is_null() {
        drop(unsafe { Box::from_raw(data as *mut DestroyRequest) });
    }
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
        let callback_guard = match CallbackGuard::new_runtime(user_data) {
            Some(guard) => guard,
            None => return null_mut(),
        };
        let runtime_ptr = callback_guard.runtime;
        if !callback_guard.runtime_is_alive() {
            return null_mut();
        }
        let state = unsafe {
            with_runtime(runtime_ptr, |runtime| {
                if !runtime.alive.load(Ordering::SeqCst)
                    || runtime.id != callback_guard.context.runtime_id
                {
                    return None;
                }
                runtime.next_id = runtime.next_id.wrapping_add(1);
                let object_path =
                    match CString::new(format!("/org/freedesktop/IBus/Engine/{}", runtime.next_id))
                    {
                        Ok(path) => path,
                        Err(_) => return None,
                    };
                Some((
                    runtime.bus,
                    runtime.config.clone(),
                    runtime.settings.clone(),
                    runtime.alive.clone(),
                    object_path,
                ))
            })
        };
        let Some(Some((bus, config, settings, runtime_alive, object_path))) = state else {
            return null_mut();
        };
        if !callback_guard.runtime_is_alive() {
            return null_mut();
        }
        let connection = unsafe { ibus_bus_get_connection(bus) };
        if connection.is_null() || !callback_guard.runtime_is_alive() {
            return null_mut();
        }
        let ibus_engine = unsafe { ibus_engine_new(engine_name, object_path.as_ptr(), connection) };
        if ibus_engine.is_null() {
            return null_mut();
        }
        // The guard owns the initial reference immediately, including when a
        // late runtime teardown makes this callback return early.
        let mut native = NativeObjectsGuard::new(ibus_engine, null_mut());
        if !callback_guard.runtime_is_alive() {
            return null_mut();
        }
        // Sink the new engine for the Rust session. The factory adds its own
        // reference when it accepts the returned object, so either owner can
        // release first without invalidating the other.
        let sunk_engine = unsafe { g_object_ref_sink(ibus_engine as *mut c_void) };
        if sunk_engine.is_null() {
            return null_mut();
        }
        let ibus_engine = sunk_engine as *mut IBusEngine;
        native.engine = ibus_engine;
        if !callback_guard.runtime_is_alive() {
            return null_mut();
        }
        let table = unsafe { ibus_lookup_table_new(LOOKUP_PAGE_SIZE, 0, TRUE, TRUE) };
        if table.is_null() {
            return null_mut();
        }
        native.table = table;
        if !callback_guard.runtime_is_alive() {
            return null_mut();
        }
        let sunk_table = unsafe { g_object_ref_sink(table as *mut c_void) };
        if sunk_table.is_null() {
            return null_mut();
        }
        let table = sunk_table as *mut IBusLookupTable;
        native.table = table;
        if !callback_guard.runtime_is_alive() {
            return null_mut();
        }

        let mut session = Some(Box::new(EngineSession::new(
            config,
            settings,
            ibus_engine,
            table,
            object_path,
            runtime_ptr,
            runtime_alive,
        )));
        native.disarm();
        let inserted = unsafe {
            with_runtime(runtime_ptr, |runtime| {
                if !runtime.alive.load(Ordering::SeqCst)
                    || runtime.id != callback_guard.context.runtime_id
                {
                    return None;
                }
                let session_ptr = runtime
                    .sessions
                    .insert(session.take().expect("session missing"));
                let callback_id = attach_callback(runtime, session_ptr);
                Some((session_ptr, callback_id))
            })
        };
        let Some(Some((session_ptr, callback_id))) = inserted else {
            // If teardown won the race, drop the session after the runtime
            // state scope has ended.
            drop(session);
            return null_mut();
        };
        if !callback_guard.runtime_is_alive() {
            return null_mut();
        }
        let session_data = callback_user_data(callback_id);
        let native_state = unsafe {
            with_session(session_ptr, |session| {
                if session.callback_id != callback_id || session.destroyed {
                    return None;
                }
                Some((
                    session.settings.candidate_win_horizontal,
                    session.native.clone(),
                ))
            })
        }
        .flatten();
        let Some((horizontal, native_handle)) = native_state else {
            return null_mut();
        };
        if !callback_guard.runtime_is_alive() || native_handle.destroyed.load(Ordering::SeqCst) {
            return null_mut();
        }
        native_handle.update_orientation(horizontal);
        if !callback_guard.runtime_is_alive() || native_handle.destroyed.load(Ordering::SeqCst) {
            return null_mut();
        }

        let callbacks: [(&[u8], *const c_void); 6] = [
            (
                b"process-key-event\0",
                process_key_event_cb as *const c_void,
            ),
            (b"enable\0", enable_cb as *const c_void),
            (b"disable\0", disable_cb as *const c_void),
            (b"focus-out\0", focus_out_cb as *const c_void),
            (
                b"candidate-clicked\0",
                candidate_clicked_cb as *const c_void,
            ),
            (b"destroy\0", engine_destroy_cb as *const c_void),
        ];
        for (signal, callback) in callbacks {
            if !callback_guard.runtime_is_alive() || native_handle.destroyed.load(Ordering::SeqCst)
            {
                return null_mut();
            }
            connect_signal(ibus_engine as *mut c_void, signal, callback, session_data);
            if !callback_guard.runtime_is_alive() || native_handle.destroyed.load(Ordering::SeqCst)
            {
                return null_mut();
            }
        }
        if !callback_guard.runtime_is_alive() || native_handle.destroyed.load(Ordering::SeqCst) {
            return null_mut();
        }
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
    let data_dir = Paths::system_data_dir();
    let executable = data_dir.join("ibus-openbangla");
    let executable = quote_command_argument(&executable.to_string_lossy());
    let icon = data_dir.join("icons/OpenBangla-Keyboard.png");
    let strings = vec![
        CString::new("org.freedesktop.IBus.OpenBangla").unwrap(),
        CString::new("OpenBangla Keyboard").unwrap(),
        CString::new(env!("CARGO_PKG_VERSION")).unwrap(),
        CString::new("GPL 3").unwrap(),
        CString::new("See AboutBox").unwrap(),
        CString::new("http://openbangla.github.io/").unwrap(),
        CString::new(format!("{executable} --ibus")).unwrap(),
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
        CString::new(icon.to_string_lossy().into_owned()).unwrap(),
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
        id: NEXT_RUNTIME_ID.fetch_add(1, Ordering::Relaxed),
        config,
        settings,
        alive: Arc::new(AtomicBool::new(true)),
        bus,
        factory: null_mut(),
        factory_callback_id: 0,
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
    let callback_id = attach_runtime_callback(&mut runtime);
    let callback_data = callback_user_data(callback_id);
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
        callback_data,
    );

    if ibus_mode {
        let name = CString::new("org.freedesktop.IBus.OpenBangla").unwrap();
        if !request_name_succeeded(unsafe { ibus_bus_request_name(bus, name.as_ptr(), 0) }) {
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
    use super::*;
    use riti::suggestion::{Rank, Suggestion};
    use std::{
        env,
        ffi::{CStr, OsString},
        process::Command,
        sync::{
            atomic::{AtomicBool, AtomicUsize, Ordering},
            Arc, Mutex, MutexGuard,
        },
    };

    #[link(name = "ibus-1.0")]
    extern "C" {
        fn ibus_bus_is_connected(bus: *mut IBusBus) -> c_int;
    }

    #[link(name = "gio-2.0")]
    extern "C" {
        fn g_test_dbus_new(flags: c_int) -> *mut c_void;
        fn g_test_dbus_up(dbus: *mut c_void);
        fn g_test_dbus_down(dbus: *mut c_void);
        fn g_test_dbus_get_bus_address(dbus: *mut c_void) -> *const c_char;
        fn g_dbus_connection_new_for_address_sync(
            address: *const c_char,
            flags: c_int,
            observer: *mut c_void,
            cancellable: *mut c_void,
            error: *mut *mut c_void,
        ) -> *mut c_void;
    }

    #[link(name = "glib-2.0")]
    extern "C" {
        fn g_main_context_iteration(context: *mut c_void, may_block: c_int) -> c_int;
        fn g_error_free(error: *mut c_void);
    }

    #[repr(C)]
    struct GError {
        domain: c_uint,
        code: c_int,
        message: *mut c_char,
    }

    #[link(name = "gobject-2.0")]
    extern "C" {
        fn g_object_add_weak_pointer(object: *mut c_void, weak_pointer_location: *mut *mut c_void);
        fn g_object_run_dispose(object: *mut c_void);
    }

    static BUS_LOCK: Mutex<()> = Mutex::new(());
    static IBUS_INIT: std::sync::Once = std::sync::Once::new();

    struct EnvVarGuard(&'static str, Option<OsString>);

    impl EnvVarGuard {
        fn set(name: &'static str, value: &CStr) -> Self {
            let previous = env::var_os(name);
            env::set_var(name, value.to_string_lossy().as_ref());
            Self(name, previous)
        }
    }

    impl Drop for EnvVarGuard {
        fn drop(&mut self) {
            match self.1.take() {
                Some(value) => env::set_var(self.0, value),
                None => env::remove_var(self.0),
            }
        }
    }

    struct IbusDaemonGuard(std::process::Child);

    impl Drop for IbusDaemonGuard {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    fn init_ibus_for_test() {
        IBUS_INIT.call_once(|| unsafe {
            ibus_init();
        });
    }

    fn bus_lock() -> MutexGuard<'static, ()> {
        BUS_LOCK.lock().unwrap_or_else(|error| error.into_inner())
    }

    struct PrivateBus {
        dbus: *mut c_void,
        connection: *mut c_void,
        _address_guard: EnvVarGuard,
    }

    impl PrivateBus {
        fn new() -> Option<Self> {
            match Command::new("dbus-daemon").arg("--version").output() {
                Ok(output) if output.status.success() => {}
                Ok(output) => {
                    eprintln!("dbus-daemon --version failed: {}", output.status);
                    return None;
                }
                Err(error) => {
                    eprintln!("could not start dbus-daemon: {error}");
                    return None;
                }
            }
            unsafe {
                let dbus = g_test_dbus_new(0);
                if dbus.is_null() {
                    eprintln!("could not allocate GTestDBus");
                    return None;
                }
                g_test_dbus_up(dbus);
                let address = g_test_dbus_get_bus_address(dbus);
                if address.is_null() {
                    eprintln!("GTestDBus did not provide a bus address");
                    g_test_dbus_down(dbus);
                    g_object_unref(dbus);
                    return None;
                }
                let address_guard =
                    EnvVarGuard::set("DBUS_SESSION_BUS_ADDRESS", CStr::from_ptr(address));
                init_ibus_for_test();
                let mut error = null_mut();
                let connection = g_dbus_connection_new_for_address_sync(
                    address,
                    9,
                    null_mut(),
                    null_mut(),
                    &mut error,
                );
                if connection.is_null() {
                    if !error.is_null() {
                        let message = (*(error as *mut GError)).message;
                        if !message.is_null() {
                            eprintln!(
                                "could not connect to the private D-Bus address: {}",
                                std::ffi::CStr::from_ptr(message).to_string_lossy()
                            );
                        }
                        g_error_free(error);
                    } else {
                        eprintln!("could not connect to the private D-Bus address");
                    }
                    g_test_dbus_down(dbus);
                    g_object_unref(dbus);
                    return None;
                }
                Some(Self {
                    dbus,
                    connection,
                    _address_guard: address_guard,
                })
            }
        }
    }

    impl Drop for PrivateBus {
        fn drop(&mut self) {
            unsafe {
                if !self.connection.is_null() {
                    g_object_unref(self.connection);
                }
                if !self.dbus.is_null() {
                    g_test_dbus_down(self.dbus);
                    g_object_unref(self.dbus);
                }
            }
        }
    }

    unsafe extern "C" fn count_destroy(_object: *mut c_void, data: *mut c_void) {
        if !data.is_null() {
            unsafe { &*(data as *mut AtomicUsize) }.fetch_add(1, Ordering::SeqCst);
        }
    }

    unsafe fn make_session(
        runtime: &mut Runtime,
        connection: *mut c_void,
        path: &str,
        engine_finalized: *mut *mut c_void,
        table_finalized: *mut *mut c_void,
        destroy_count: *mut AtomicUsize,
    ) -> *mut IBusEngine {
        let engine_name = CString::new("OpenBangla").unwrap();
        let object_path = CString::new(path).unwrap();
        let engine = ibus_engine_new(engine_name.as_ptr(), object_path.as_ptr(), connection);
        assert!(!engine.is_null());
        let engine = g_object_ref_sink(engine as *mut c_void) as *mut IBusEngine;
        let table = ibus_lookup_table_new(LOOKUP_PAGE_SIZE, 0, TRUE, TRUE);
        assert!(!table.is_null());
        let table = g_object_ref_sink(table as *mut c_void) as *mut IBusLookupTable;

        *engine_finalized = engine as *mut c_void;
        g_object_add_weak_pointer(engine as *mut c_void, engine_finalized);
        *table_finalized = table as *mut c_void;
        g_object_add_weak_pointer(table as *mut c_void, table_finalized);

        let session = Box::new(EngineSession::new(
            runtime.config.clone(),
            runtime.settings.clone(),
            engine,
            table,
            object_path,
            runtime as *mut Runtime,
            runtime.alive.clone(),
        ));
        let session_ptr = runtime.sessions.insert(session);
        let callback_id = attach_callback(runtime, session_ptr);
        connect_signal(
            engine as *mut c_void,
            b"destroy\0",
            engine_destroy_cb as *const c_void,
            callback_user_data(callback_id),
        );
        connect_signal(
            engine as *mut c_void,
            b"destroy\0",
            count_destroy as *const c_void,
            destroy_count as *mut c_void,
        );
        engine
    }

    fn empty_runtime() -> Box<Runtime> {
        let mut config = Config::default();
        assert!(config.set_layout_file_path("avro_phonetic"));
        assert!(config.set_user_dir("/tmp"));
        Box::new(Runtime {
            id: NEXT_RUNTIME_ID.fetch_add(1, Ordering::Relaxed),
            config,
            settings: Settings::default(),
            alive: Arc::new(AtomicBool::new(true)),
            bus: null_mut(),
            factory: null_mut(),
            factory_callback_id: 0,
            sessions: SessionStore::new(),
            next_id: 0,
        })
    }

    fn insert_test_session(runtime: &mut Runtime) -> *mut EngineSession {
        let session = Box::new(EngineSession::new(
            runtime.config.clone(),
            runtime.settings.clone(),
            null_mut(),
            null_mut(),
            CString::new("/test").unwrap(),
            runtime as *mut Runtime,
            runtime.alive.clone(),
        ));
        let session_ptr = runtime.sessions.insert(session);
        attach_callback(runtime, session_ptr);
        session_ptr
    }

    unsafe fn make_lookup_table(values: &[String], cursor: usize) -> *mut IBusLookupTable {
        let table = ibus_lookup_table_new(LOOKUP_PAGE_SIZE, 0, TRUE, TRUE);
        assert!(!table.is_null());
        let table = g_object_ref_sink(table as *mut c_void) as *mut IBusLookupTable;
        for value in values {
            let value = CString::new(value.as_str()).unwrap();
            let text = ibus_text_new_from_string(value.as_ptr());
            assert!(!text.is_null());
            ibus_lookup_table_append_candidate(table, text);
        }
        ibus_lookup_table_set_cursor_pos(table, cursor as c_uint);
        table
    }

    unsafe fn adapter_session(
        native_count: usize,
        suggestion_count: usize,
        cursor: usize,
    ) -> EngineSession {
        init_ibus_for_test();
        let values: Vec<String> = (0..native_count)
            .map(|index| format!("candidate-{index}"))
            .collect();
        let table = make_lookup_table(&values, cursor);
        let mut config = Config::default();
        assert!(config.set_layout_file_path("avro_phonetic"));
        assert!(config.set_user_dir("/tmp"));
        let mut session = EngineSession::new(
            config,
            Settings::default(),
            null_mut(),
            table,
            CString::new("/test").unwrap(),
            null_mut(),
            Arc::new(AtomicBool::new(true)),
        );
        let ranks: Vec<Rank> = (0..suggestion_count)
            .map(|index| Rank::First(format!("candidate-{index}")))
            .collect();
        let suggestion =
            Suggestion::new("aux".to_owned(), "typed".to_owned(), &ranks, cursor, false);
        session.engine.set_suggestion_for_test(suggestion);
        session
    }

    #[test]
    fn adapter_paged_clicks_use_the_native_page_base() {
        unsafe {
            let mut session = adapter_session(40, 40, 20);
            assert_eq!(
                candidate_clicked_at(&mut session as *mut EngineSession, 0).as_deref(),
                Some("candidate-20")
            );
        }
        unsafe {
            let mut session = adapter_session(40, 40, 20);
            assert_eq!(
                candidate_clicked_at(&mut session as *mut EngineSession, 9).as_deref(),
                Some("candidate-29")
            );
        }
    }

    #[test]
    fn adapter_paged_clicks_reject_invalid_indices() {
        unsafe {
            let mut session = adapter_session(40, 40, 20);
            assert_eq!(
                candidate_clicked_at(&mut session as *mut EngineSession, 10),
                None
            );
            assert_eq!(session.engine.suggestions().len(), 40);
        }
        unsafe {
            let mut session = adapter_session(40, 20, 20);
            assert_eq!(
                candidate_clicked_at(&mut session as *mut EngineSession, 9),
                None
            );
            assert_eq!(session.engine.suggestions().len(), 20);
        }
        unsafe {
            let mut session = adapter_session(40, 40, 20);
            ibus_lookup_table_set_cursor_pos(session.native.table, 21);
            assert_eq!(
                candidate_clicked_at(&mut session as *mut EngineSession, 0),
                None
            );
            assert_eq!(session.engine.suggestions().len(), 40);
        }
    }

    #[test]
    fn adapter_click_rejects_an_empty_native_table() {
        unsafe {
            let mut session = adapter_session(1, 2, 0);
            ibus_lookup_table_clear(session.native.table);
            assert_eq!(
                candidate_clicked_at(&mut session as *mut EngineSession, 0),
                None
            );
        }
    }

    #[test]
    fn candidate_click_revalidates_state_after_native_access() {
        unsafe {
            let mut session = adapter_session(1, 1, 0);
            let session_ptr = &mut session as *mut EngineSession;
            let _hook = set_native_reentrancy_hook(move || {
                let _ = with_session(session_ptr, |session| {
                    let ranks = vec![Rank::First("replacement".to_owned())];
                    let suggestion =
                        Suggestion::new("aux".to_owned(), "typed".to_owned(), &ranks, 0, false);
                    session.engine.set_suggestion_for_test(suggestion);
                });
            });

            assert_eq!(candidate_clicked_at(session_ptr, 0), None);
            assert_eq!(session.engine.suggestions(), vec!["replacement"]);
        }
    }

    #[test]
    fn candidate_click_rejects_native_only_replacement_with_same_shape() {
        unsafe {
            let mut session = adapter_session(1, 1, 0);
            let session_ptr = &mut session as *mut EngineSession;
            let table = session.native.table;
            let _hook = set_native_reentrancy_hook(move || {
                ibus_lookup_table_clear(table);
                let replacement = CString::new("replacement").unwrap();
                let text = ibus_text_new_from_string(replacement.as_ptr());
                assert!(!text.is_null());
                ibus_lookup_table_append_candidate(table, text);
                ibus_lookup_table_set_cursor_pos(table, 0);
            });

            assert_eq!(candidate_clicked_at(session_ptr, 0), None);
            assert_eq!(session.engine.suggestions(), vec!["candidate-0"]);
        }
    }

    #[test]
    fn table_state_stops_after_reentrant_destroy_during_candidate_release() {
        const CHILD_ENV: &str = "OPENBANLA_KEYBOARD_TABLE_STATE_CHILD";

        if env::var_os(CHILD_ENV).is_some() {
            unsafe {
                let session = adapter_session(2, 2, 0);
                let native = session.native.clone();
                let _hook = set_native_unref_reentrancy_hook(move || native.destroy());

                assert_eq!(session.native.table_state(), None);
                assert!(session.native.destroyed.load(Ordering::SeqCst));
            }
            return;
        }

        // A disposed iBus lookup table can crash on the next getter. Run the
        // native case in a child so that regression is visible without killing
        // the rest of the test process.
        let output = Command::new(env::current_exe().expect("test executable missing"))
            .args([
                "--exact",
                "ibus::ffi::tests::table_state_stops_after_reentrant_destroy_during_candidate_release",
                "--nocapture",
            ])
            .env(CHILD_ENV, "1")
            .output()
            .expect("could not run native table-state regression");
        assert!(
            output.status.success(),
            "native regression child failed: {}\n{}{}",
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[test]
    fn handled_key_stays_handled_and_resets_after_ui_failure() {
        unsafe {
            let mut session = adapter_session(1, 1, 0);
            session.engine.handle_key(b'h' as u32, 0);
            assert!(session.engine.ongoing_input_session());
            let ranks = vec![
                Rank::First("bad\0candidate".to_owned()),
                Rank::First("ok".to_owned()),
            ];
            let suggestion =
                Suggestion::new("aux".to_owned(), "typed".to_owned(), &ranks, 0, false);
            session.engine.set_suggestion_for_test(suggestion);

            let result = handle_key_at(
                &mut session as *mut EngineSession,
                crate::ibus::keycode::KEY_ALT_R,
                0,
            );
            assert_eq!(result, TRUE);
            assert!(session.engine.suggestions().is_empty());
            assert!(!session.engine.ongoing_input_session());
            assert_eq!(
                ibus_lookup_table_get_number_of_candidates(session.native.table),
                0
            );
            assert_eq!(
                candidate_clicked_at(&mut session as *mut EngineSession, 0),
                None
            );
        }
    }

    #[test]
    fn table_update_rejects_nul_without_skipping_candidates() {
        unsafe {
            let session = adapter_session(1, 1, 0);
            let suggestions = vec!["ok".to_owned(), "bad\0candidate".to_owned()];
            assert!(session
                .native
                .update_lookup_table(&suggestions, "aux", 0)
                .is_err());
            assert_eq!(
                ibus_lookup_table_get_number_of_candidates(session.native.table),
                0
            );
        }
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

    #[test]
    fn idle_request_stops_before_touching_a_dead_runtime() {
        let request = Box::new(DestroyRequest {
            runtime: 1 as *mut Runtime,
            runtime_alive: Arc::new(AtomicBool::new(false)),
            session: 1 as *mut EngineSession,
        });
        let request_ptr = Box::into_raw(request);
        let result = unsafe { session_destroy_idle_cb(request_ptr as *mut c_void) };
        assert_eq!(result, FALSE);
        unsafe {
            destroy_request_notify(request_ptr as *mut c_void);
        }
    }

    struct FailIdleAllocation;

    impl FailIdleAllocation {
        fn new() -> Self {
            FAIL_IDLE_ALLOCATION.with(|flag| flag.set(true));
            Self
        }
    }

    impl Drop for FailIdleAllocation {
        fn drop(&mut self) {
            FAIL_IDLE_ALLOCATION.with(|flag| flag.set(false));
        }
    }

    struct NativeReentrancyHookGuard;

    impl Drop for NativeReentrancyHookGuard {
        fn drop(&mut self) {
            NATIVE_REENTRANCY_HOOK.with(|slot| *slot.borrow_mut() = None);
            NATIVE_UNREF_REENTRANCY_HOOK.with(|slot| *slot.borrow_mut() = None);
        }
    }

    fn set_native_reentrancy_hook(hook: impl FnMut() + 'static) -> NativeReentrancyHookGuard {
        NATIVE_REENTRANCY_HOOK.with(|slot| *slot.borrow_mut() = Some(Box::new(hook)));
        NativeReentrancyHookGuard
    }

    fn set_native_unref_reentrancy_hook(hook: impl FnMut() + 'static) -> NativeReentrancyHookGuard {
        NATIVE_UNREF_REENTRANCY_HOOK.with(|slot| *slot.borrow_mut() = Some(Box::new(hook)));
        NativeReentrancyHookGuard
    }

    #[test]
    fn failed_idle_cleanup_runs_at_callback_exit() {
        let mut runtime = empty_runtime();
        let session_ptr = insert_test_session(&mut runtime);
        let callback_data = callback_user_data(unsafe { (*session_ptr).callback_id });
        let _failure = FailIdleAllocation::new();
        let outer_guard = CallbackGuard::new(callback_data).unwrap();
        let alive_before = Arc::strong_count(&runtime.alive);

        unsafe {
            engine_destroy_cb(null_mut(), callback_data);
        }

        // The outer key/UI callback is still active. The failed request must
        // be reclaimed, but the session must remain until that callback exits.
        assert!(runtime.sessions.contains(session_ptr));
        assert_eq!(Arc::strong_count(&runtime.alive), alive_before);
        drop(outer_guard);
        assert_eq!(runtime.sessions.len(), 0);
    }

    #[test]
    #[ignore = "requires a private D-Bus and native iBus lifecycle support"]
    fn reentrant_idle_teardown_preserves_real_native_handles() {
        let _guard = bus_lock();
        let bus = PrivateBus::new()
            .expect("private D-Bus setup unavailable for native iBus lifecycle test");
        unsafe {
            let mut runtime = empty_runtime();
            let mut engine_finalized: *mut c_void = null_mut();
            let mut table_finalized: *mut c_void = null_mut();
            let mut destroys = AtomicUsize::new(0);
            let engine = make_session(
                &mut runtime,
                bus.connection,
                "/org/freedesktop/IBus/Engine/ReentrantIdleTest",
                &mut engine_finalized,
                &mut table_finalized,
                &mut destroys,
            );
            let session_ptr =
                runtime.sessions.sessions[0].as_ref() as *const EngineSession as *mut EngineSession;
            let callback_data = callback_user_data((*session_ptr).callback_id);
            let outer_guard = CallbackGuard::new(callback_data).unwrap();
            let native = with_session(session_ptr, |session| session.native.clone()).unwrap();
            assert_eq!(Arc::strong_count(&(*session_ptr).native.objects), 2);

            // Run a real destroy emission and then execute the idle source while
            // the outer callback is still active. The session and both native
            // objects must remain alive until the outer guard and handle drop.
            ibus_object_destroy(engine as *mut c_void);
            for _ in 0..16 {
                g_main_context_iteration(null_mut(), FALSE);
            }
            assert!(runtime.sessions.contains(session_ptr));

            // Disposal clears weak pointers, so verify ownership with native
            // reference operations rather than treating those pointers as a
            // liveness indicator.
            let engine_ref = g_object_ref(native.ibus_engine as *mut c_void);
            assert!(!engine_ref.is_null());
            g_object_unref(engine_ref);
            let table_ref = g_object_ref(native.table as *mut c_void);
            assert!(!table_ref.is_null());
            g_object_unref(table_ref);
            native.reset_ui();
            drop(native);

            drop(outer_guard);
            assert_eq!(runtime.sessions.len(), 0);
            assert_eq!(destroys.load(Ordering::SeqCst), 1);
        }
    }

    #[test]
    #[ignore = "requires a private D-Bus and native iBus lifecycle support"]
    fn lookup_update_stops_after_reentrant_native_destroy() {
        let _guard = bus_lock();
        let bus = PrivateBus::new()
            .expect("private D-Bus setup unavailable for native update destruction test");
        unsafe {
            let mut runtime = empty_runtime();
            let mut engine_finalized: *mut c_void = null_mut();
            let mut table_finalized: *mut c_void = null_mut();
            let mut destroys = AtomicUsize::new(0);
            let engine = make_session(
                &mut runtime,
                bus.connection,
                "/org/freedesktop/IBus/Engine/UpdateDestroyTest",
                &mut engine_finalized,
                &mut table_finalized,
                &mut destroys,
            );
            let session_ptr =
                runtime.sessions.sessions[0].as_ref() as *const EngineSession as *mut EngineSession;
            let native = with_session(session_ptr, |session| session.native.clone()).unwrap();
            let destroy_engine = engine;
            let _hook = set_native_reentrancy_hook(move || {
                ibus_object_destroy(destroy_engine as *mut c_void);
            });

            let result =
                native.update_lookup_table(&["first".to_owned(), "second".to_owned()], "aux", 0);

            assert!(result.is_ok());
            assert!(native.destroyed.load(Ordering::SeqCst));
            drop(native);
            drop(runtime);
        }
    }

    #[test]
    fn failed_idle_allocation_cleans_at_destroy_callback_exit() {
        let mut runtime = empty_runtime();
        let session_ptr = insert_test_session(&mut runtime);
        let callback_data = callback_user_data(unsafe { (*session_ptr).callback_id });
        let _failure = FailIdleAllocation::new();

        unsafe {
            engine_destroy_cb(null_mut(), callback_data);
        }

        assert_eq!(runtime.sessions.len(), 0);
    }

    #[test]
    fn failed_idle_allocation_leaves_session_in_destroy_body() {
        let mut runtime = empty_runtime();
        let session_ptr = insert_test_session(&mut runtime);
        let _failure = FailIdleAllocation::new();
        let alive_before = Arc::strong_count(&runtime.alive);

        schedule_session_destroy_at(session_ptr);

        assert_eq!(unsafe { (*session_ptr).callback_depth }, 0);
        assert!(runtime.sessions.contains(session_ptr));
        assert_eq!(Arc::strong_count(&runtime.alive), alive_before);
        drop(runtime.sessions.remove(session_ptr));
    }

    #[test]
    fn late_callback_after_runtime_teardown_is_ignored() {
        let callback_data = {
            let mut runtime = empty_runtime();
            let session_ptr = insert_test_session(&mut runtime);
            callback_user_data(unsafe { (*session_ptr).callback_id })
        };

        assert!(CallbackGuard::new(callback_data).is_none());
        assert_eq!(
            unsafe { process_key_event_cb(null_mut(), b'h' as u32, 0, 0, callback_data) },
            FALSE
        );
    }

    #[test]
    fn late_callback_after_session_removal_is_ignored() {
        let mut runtime = empty_runtime();
        let session_ptr = insert_test_session(&mut runtime);
        let callback_data = callback_user_data(unsafe { (*session_ptr).callback_id });
        drop(runtime.sessions.remove(session_ptr));

        assert!(CallbackGuard::new(callback_data).is_none());
        assert_eq!(
            unsafe { process_key_event_cb(null_mut(), b'h' as u32, 0, 0, callback_data) },
            FALSE
        );
    }

    #[test]
    fn late_create_engine_callback_after_runtime_teardown_is_ignored() {
        let engine_name = CString::new("OpenBangla").unwrap();
        let callback_data = {
            let mut runtime = empty_runtime();
            let callback_id = attach_runtime_callback(&mut runtime);
            let callback_data = callback_user_data(callback_id);
            assert!(CallbackGuard::new_runtime(callback_data).is_some());
            assert!(CallbackGuard::new(callback_data).is_none());
            callback_data
        };

        // The runtime and its native objects are gone. The callback must use
        // the registry/liveness guard and return without touching either one.
        assert!(callback_context(callback_data).is_none());
        let engine = unsafe { create_engine_cb(null_mut(), engine_name.as_ptr(), callback_data) };
        assert!(engine.is_null());
    }

    #[test]
    #[ignore = "requires a private D-Bus and native iBus lifecycle support"]
    fn create_engine_stops_when_runtime_dies_during_native_setup() {
        let _guard = bus_lock();
        let bus = PrivateBus::new()
            .expect("private D-Bus setup unavailable for native iBus lifecycle test");
        let address = unsafe { CStr::from_ptr(g_test_dbus_get_bus_address(bus.dbus)) }.to_owned();
        let daemon = Command::new("ibus-daemon")
            .args([
                "--single",
                "--panel=disable",
                "--emoji-extension=disable",
                "--config=disable",
                "--replace",
            ])
            .env(
                "DBUS_SESSION_BUS_ADDRESS",
                address.to_string_lossy().as_ref(),
            )
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("could not start private ibus-daemon");
        let _daemon_guard = IbusDaemonGuard(daemon);
        let engine_name = CString::new("OpenBangla").unwrap();
        let mut runtime = empty_runtime();

        unsafe {
            runtime.bus = ibus_bus_new();
            assert!(!runtime.bus.is_null());
            for _ in 0..100 {
                if ibus_bus_is_connected(runtime.bus) != FALSE {
                    break;
                }
                g_main_context_iteration(null_mut(), FALSE);
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            assert_ne!(ibus_bus_is_connected(runtime.bus), FALSE);
            let callback_id = attach_runtime_callback(&mut runtime);
            let callback_data = callback_user_data(callback_id);
            let runtime_ptr = &mut *runtime as *mut Runtime;
            let _hook = set_native_reentrancy_hook(move || {
                (*runtime_ptr).alive.store(false, Ordering::SeqCst);
            });

            let engine = create_engine_cb(null_mut(), engine_name.as_ptr(), callback_data);
            assert!(engine.is_null());
        }
    }

    #[test]
    fn request_name_accepts_only_primary_or_already_owner_replies() {
        assert!(!request_name_succeeded(0));
        assert!(request_name_succeeded(1));
        assert!(!request_name_succeeded(2));
        assert!(!request_name_succeeded(3));
        assert!(request_name_succeeded(4));
        assert!(!request_name_succeeded(5));
    }

    #[test]
    #[ignore = "requires a private D-Bus and ibus-daemon; run native tests explicitly"]
    fn request_name_accepts_an_already_owned_name() {
        let _guard = bus_lock();
        let _bus =
            PrivateBus::new().expect("private D-Bus setup unavailable for name request test");
        let address = unsafe { CStr::from_ptr(g_test_dbus_get_bus_address(_bus.dbus)) }.to_owned();
        let daemon = Command::new("ibus-daemon")
            .args([
                "--single",
                "--panel=disable",
                "--emoji-extension=disable",
                "--config=disable",
                "--replace",
            ])
            .env(
                "DBUS_SESSION_BUS_ADDRESS",
                address.to_string_lossy().as_ref(),
            )
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("could not start private ibus-daemon");
        let _daemon_guard = IbusDaemonGuard(daemon);
        let name = CString::new(format!(
            "org.freedesktop.IBus.OpenBangla.Test.test{}",
            std::process::id()
        ))
        .unwrap();

        unsafe {
            let ibus_bus = ibus_bus_new();
            assert!(!ibus_bus.is_null());
            for _ in 0..100 {
                if ibus_bus_is_connected(ibus_bus) != FALSE {
                    break;
                }
                g_main_context_iteration(null_mut(), FALSE);
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            assert_ne!(ibus_bus_is_connected(ibus_bus), FALSE);
            let first = ibus_bus_request_name(ibus_bus, name.as_ptr(), 0);
            assert_eq!(first, 1, "first request was not PRIMARY_OWNER");
            let second = ibus_bus_request_name(ibus_bus, name.as_ptr(), 0);
            assert_eq!(second, 4, "second request was not ALREADY_OWNER");
            assert!(request_name_succeeded(second));
            ibus_object_destroy(ibus_bus as *mut c_void);
            g_object_unref(ibus_bus as *mut c_void);
        }
    }

    #[test]
    #[ignore = "requires a private D-Bus and native iBus lifecycle support"]
    fn engine_destroy_callback_removes_session_and_releases_native_objects() {
        let _guard = bus_lock();
        let bus = PrivateBus::new()
            .expect("private D-Bus setup unavailable for native iBus lifecycle test");
        unsafe {
            let mut runtime = empty_runtime();
            let mut engine_finalized: *mut c_void = null_mut();
            let mut table_finalized: *mut c_void = null_mut();
            let mut destroys = AtomicUsize::new(0);
            let engine = make_session(
                &mut runtime,
                bus.connection,
                "/org/freedesktop/IBus/Engine/IdleTest",
                &mut engine_finalized,
                &mut table_finalized,
                &mut destroys,
            );

            g_object_run_dispose(engine as *mut c_void);
            for _ in 0..16 {
                g_main_context_iteration(null_mut(), FALSE);
                if runtime.sessions.len() == 0 {
                    break;
                }
            }

            assert_eq!(runtime.sessions.len(), 0);
            assert_eq!(destroys.load(Ordering::SeqCst), 1);
            assert!(table_finalized.is_null());
            assert!(engine_finalized.is_null());
        }
    }

    #[test]
    #[ignore = "requires a private D-Bus and native iBus lifecycle support"]
    fn runtime_teardown_cancels_pending_destroy_request() {
        let _guard = bus_lock();
        let bus = PrivateBus::new()
            .expect("private D-Bus setup unavailable for native iBus lifecycle test");
        unsafe {
            let mut runtime = empty_runtime();
            let mut engine_finalized: *mut c_void = null_mut();
            let mut table_finalized: *mut c_void = null_mut();
            let mut destroys = AtomicUsize::new(0);
            let engine = make_session(
                &mut runtime,
                bus.connection,
                "/org/freedesktop/IBus/Engine/PendingTest",
                &mut engine_finalized,
                &mut table_finalized,
                &mut destroys,
            );

            ibus_object_destroy(engine as *mut c_void);
            assert_eq!(runtime.sessions.len(), 1);
            drop(runtime);

            assert!(engine_finalized.is_null());
            assert!(table_finalized.is_null());
            assert_eq!(destroys.load(Ordering::SeqCst), 1);
            for _ in 0..4 {
                g_main_context_iteration(null_mut(), FALSE);
            }
        }
    }

    #[test]
    #[ignore = "requires a private D-Bus and native iBus lifecycle support"]
    fn runtime_teardown_destroys_engine_and_factory_services() {
        let _guard = bus_lock();
        let bus = PrivateBus::new()
            .expect("private D-Bus setup unavailable for native iBus lifecycle test");
        unsafe {
            let factory = ibus_factory_new(bus.connection);
            assert!(!factory.is_null());
            let factory = g_object_ref_sink(factory as *mut c_void) as *mut IBusFactory;
            let mut factory_finalized: *mut c_void = factory as *mut c_void;
            let mut factory_destroys = AtomicUsize::new(0);
            g_object_add_weak_pointer(factory as *mut c_void, &mut factory_finalized);
            connect_signal(
                factory as *mut c_void,
                b"destroy\0",
                count_destroy as *const c_void,
                &mut factory_destroys as *mut AtomicUsize as *mut c_void,
            );

            let mut runtime = empty_runtime();
            runtime.factory = factory;
            let mut engine_finalized: *mut c_void = null_mut();
            let mut table_finalized: *mut c_void = null_mut();
            let mut engine_destroys = AtomicUsize::new(0);
            make_session(
                &mut runtime,
                bus.connection,
                "/org/freedesktop/IBus/Engine/TeardownTest",
                &mut engine_finalized,
                &mut table_finalized,
                &mut engine_destroys,
            );

            drop(runtime);

            assert_eq!(engine_destroys.load(Ordering::SeqCst), 1);
            assert_eq!(factory_destroys.load(Ordering::SeqCst), 1);
            assert!(engine_finalized.is_null());
            assert!(table_finalized.is_null());
            assert!(factory_finalized.is_null());
        }
    }
}
