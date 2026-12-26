// Linux abstract Unix-socket single-instance guard.
//
// OpenBangla Keyboard
// Copyright (C) 2016-2026 Muhammad Mominul Huque and contributors
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// The single-instance socket approach is based on the legacy SingleInstance
// implementation from https://github.com/nuttyartist/notes, licensed under
// MPL 2.0. The legacy name and second-instance behavior are preserved.

use std::{
    io,
    os::linux::net::SocketAddrExt,
    os::unix::net::{SocketAddr, UnixListener, UnixStream},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
    time::Duration,
};

use gtk::prelude::*;
use gtk::{MessageDialog, Window};

use super::UiError;

extern "C" {
    fn geteuid() -> u32;
}

pub const SINGLE_INSTANCE_NAME: &str = "com.openbangla.keyboard";

// Linux's sockaddr_un.sun_path has 108 bytes, including the leading NUL used
// for an abstract socket name.
const ABSTRACT_SOCKET_NAME_MAX: usize = 107;

/// Include the effective UID in the abstract socket name while retaining the
/// public base name. Abstract sockets have no filesystem permissions, so a
/// shared name would otherwise let one user block another user's instance.
#[doc(hidden)]
pub fn user_abstract_name(name: &str, uid: u32) -> String {
    format!("{name}.{uid}")
}

/// Validate the final per-user name, including the UID suffix, before it is
/// passed to the operating system.
#[doc(hidden)]
pub fn validate_user_abstract_name(name: &str, uid: u32) -> io::Result<()> {
    validate_name(name)?;
    let final_name = user_abstract_name(name, uid);
    if final_name.len() > ABSTRACT_SOCKET_NAME_MAX {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "single-instance abstract socket name exceeds Linux's 107-byte limit",
        ));
    }
    Ok(())
}

pub enum Acquisition {
    Acquired(SingleInstance),
    AlreadyRunning,
}

/// Keeps the listening socket alive for the lifetime of the application.
/// Abstract sockets disappear when the listener is dropped; there is no
/// filesystem entry to unlink and no replacement-socket race in Drop.
pub struct SingleInstance {
    stop: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn validate_name(name: &str) -> io::Result<()> {
    if name.is_empty() || name == "." || name == ".." || name.contains('/') || name.contains('\0') {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "single-instance name must be a non-empty socket name",
        ));
    }
    Ok(())
}

fn abstract_address(name: &str) -> io::Result<SocketAddr> {
    <SocketAddr as SocketAddrExt>::from_abstract_name(name.as_bytes())
}

fn start_listener(listener: UnixListener) -> io::Result<Acquisition> {
    listener.set_nonblocking(true)?;
    let stop = Arc::new(AtomicBool::new(false));
    let thread_stop = Arc::clone(&stop);
    let handle = thread::spawn(move || {
        while !thread_stop.load(Ordering::Acquire) {
            match listener.accept() {
                Ok((_stream, _address)) => {}
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(50));
                }
                Err(_) => break,
            }
        }
    });
    Ok(Acquisition::Acquired(SingleInstance {
        stop,
        thread: Some(handle),
    }))
}

fn acquire_address(address: SocketAddr) -> io::Result<Acquisition> {
    // Binding is atomic in the abstract namespace. If another process wins a
    // race, probe it again instead of removing or replacing its socket.
    for attempt in 0..2 {
        match UnixStream::connect_addr(&address) {
            Ok(_) => return Ok(Acquisition::AlreadyRunning),
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
                ) => {}
            Err(error) => return Err(error),
        }

        match UnixListener::bind_addr(&address) {
            Ok(listener) => return start_listener(listener),
            Err(error) if error.kind() == io::ErrorKind::AddrInUse && attempt == 0 => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AddrInUse,
        "could not acquire single-instance socket",
    ))
}

/// Acquire the per-user legacy instance name in Linux's abstract socket
/// namespace.
pub fn acquire(name: &str) -> io::Result<Acquisition> {
    validate_name(name)?;
    // SAFETY: geteuid has no arguments, no memory safety requirements, and
    // cannot fail. The resulting UID is used only to namespace the socket.
    let uid = unsafe { geteuid() };
    validate_user_abstract_name(name, uid)?;
    acquire_address(abstract_address(&user_abstract_name(name, uid))?)
}

/// Show the same informational behavior as the original second-instance path.
pub fn show_already_running() -> Result<(), UiError> {
    gtk::init()?;
    let dialog = MessageDialog::new(
        None::<&Window>,
        gtk::DialogFlags::MODAL,
        gtk::MessageType::Info,
        gtk::ButtonsType::Close,
        "OpenBangla Keyboard is already running on this system and\nrunning more than one instance is not allowed.",
    );
    dialog.run();
    dialog.hide();
    Ok(())
}
