//! Checks how Dota was launched through Windows' read-only process information.

use std::{
    slice,
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};

use eframe::egui;
use serde::Deserialize;
use windows_sys::Win32::{Foundation::LocalFree, UI::Shell::CommandLineToArgvW};

pub const GSI_OPTION: &str = "-gamestateintegration";

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    Unknown,
    Closed,
    WithoutGsi,
    WithGsi,
    RunningUnknown,
}

#[derive(Deserialize)]
struct Process {
    #[serde(rename = "CommandLine")]
    command_line: Option<String>,
}

pub struct Monitor(Arc<Mutex<Status>>);

impl Monitor {
    pub fn start(ctx: &egui::Context) -> Self {
        let status = Arc::new(Mutex::new(Status::Unknown));
        let shared = Arc::downgrade(&status);
        let ctx = ctx.clone();
        let _ = thread::Builder::new()
            .name("dota-status".into())
            .spawn(move || {
                let mut connection = None;
                while shared.strong_count() > 0 {
                    if connection.is_none() {
                        connection = wmi::WMIConnection::new().ok();
                    }
                    let next = connection
                        .as_ref()
                        .and_then(|connection| query(connection).ok());
                    if next.is_none() {
                        connection = None;
                    }
                    let Some(status) = shared.upgrade() else {
                        break;
                    };
                    let mut current = status.lock().unwrap();
                    let next = next.unwrap_or_default();
                    if *current != next {
                        *current = next;
                        ctx.request_repaint();
                    }
                    drop(current);
                    drop(status);
                    thread::sleep(Duration::from_secs(3));
                }
            });
        Self(status)
    }

    pub fn status(&self) -> Status {
        *self.0.lock().unwrap()
    }
}

fn query(connection: &wmi::WMIConnection) -> wmi::WMIResult<Status> {
    let processes: Vec<Process> =
        connection.raw_query("SELECT CommandLine FROM Win32_Process WHERE Name = 'dota2.exe'")?;
    Ok(match processes.as_slice() {
        [] => Status::Closed,
        processes
            if processes
                .iter()
                .filter_map(|process| process.command_line.as_deref())
                .any(has_gsi) =>
        {
            Status::WithGsi
        }
        processes
            if processes
                .iter()
                .all(|process| process.command_line.is_some()) =>
        {
            Status::WithoutGsi
        }
        _ => Status::RunningUnknown,
    })
}

fn has_gsi(command_line: &str) -> bool {
    let command_line: Vec<u16> = command_line.encode_utf16().chain([0]).collect();
    let mut count = 0;
    // SAFETY: Windows splits this NUL-terminated command line into an allocated array
    // of NUL-terminated strings. The array and all its strings remain valid until LocalFree.
    unsafe {
        let arguments = CommandLineToArgvW(command_line.as_ptr(), &mut count);
        if arguments.is_null() {
            return false;
        }
        let matches = slice::from_raw_parts(arguments, count as usize)
            .iter()
            .skip(1)
            .any(|&argument| {
                let mut len = 0;
                while *argument.add(len) != 0 {
                    len += 1;
                }
                String::from_utf16_lossy(slice::from_raw_parts(argument, len))
                    .eq_ignore_ascii_case(GSI_OPTION)
            });
        LocalFree(arguments.cast());
        matches
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_a_complete_launch_argument() {
        assert!(has_gsi(
            r#""C:\Dota 2\dota2.exe" -console "-GameStateIntegration""#
        ));
        assert!(!has_gsi(
            r#""C:\Dota 2\dota2.exe" -gamestateintegration_test"#
        ));
        assert!(!has_gsi(
            r#""C:\Dota 2\dota2.exe" -message "example -gamestateintegration flag""#
        ));
    }
}
