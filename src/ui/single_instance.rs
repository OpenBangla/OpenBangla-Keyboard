// Linux Unix-socket single-instance guard.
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
    env, fs, io,
    os::unix::fs::FileTypeExt,
    os::unix::net::{UnixListener, UnixStream},
    path::{Path, PathBuf},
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

pub const SINGLE_INSTANCE_NAME: &str = "com.openbangla.keyboard";

pub enum Acquisition {
    Acquired(SingleInstance),
    AlreadyRunning,
}

/// Keeps the listening socket alive for the lifetime of the application.
pub struct SingleInstance {
    stop: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
    socket_path: PathBuf,
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        if let Ok(metadata) = fs::symlink_metadata(&self.socket_path) {
            if metadata.file_type().is_socket() {
                let _ = fs::remove_file(&self.socket_path);
            }
        }
    }
}

fn validate_name(name: &str) -> io::Result<()> {
    if name.is_empty() || name == "." || name == ".." || name.contains('/') || name.contains('\0') {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "single-instance name must be a non-empty file name",
        ));
    }
    Ok(())
}

fn remove_stale_socket(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_socket() => fs::remove_file(path),
        Ok(_) => Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("refusing to replace non-socket path {}", path.display()),
        )),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

fn start_listener(listener: UnixListener, socket_path: PathBuf) -> io::Result<Acquisition> {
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
        socket_path,
    }))
}

/// Acquire a named instance in a specific directory. This is public to allow
/// non-interactive tests to use an isolated socket directory.
pub fn acquire_at(name: &str, directory: &Path) -> io::Result<Acquisition> {
    validate_name(name)?;
    fs::create_dir_all(directory)?;
    let socket_path = directory.join(name);

    // A second pass handles a socket created by another process between the
    // first probe and bind. Only a socket can ever be removed as stale.
    for attempt in 0..2 {
        match UnixStream::connect(&socket_path) {
            Ok(_) => return Ok(Acquisition::AlreadyRunning),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) if error.kind() == io::ErrorKind::ConnectionRefused => {
                remove_stale_socket(&socket_path)?;
            }
            Err(error) => return Err(error),
        }

        if let Ok(metadata) = fs::symlink_metadata(&socket_path) {
            if !metadata.file_type().is_socket() {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    format!(
                        "refusing to replace non-socket path {}",
                        socket_path.display()
                    ),
                ));
            }
        }

        match UnixListener::bind(&socket_path) {
            Ok(listener) => return start_listener(listener, socket_path),
            Err(error) if error.kind() == io::ErrorKind::AddrInUse && attempt == 0 => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AddrInUse,
        "could not acquire single-instance socket",
    ))
}

/// Acquire the legacy instance name in the system temporary directory.
pub fn acquire(name: &str) -> io::Result<Acquisition> {
    acquire_at(name, &env::temp_dir())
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
