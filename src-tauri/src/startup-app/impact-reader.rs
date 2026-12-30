use std::{
    env,
    fs::OpenOptions,
    io::{Read, Write},
    mem::size_of,
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    thread,
    time::{Duration, Instant},
};

use parking_lot::Mutex;
use serde::{de::DeserializeOwned, Serialize};
use uuid::Uuid;
use windows::{
    core::{w, Owned, HRESULT, HSTRING, PCWSTR},
    Win32::{
        Foundation::{
            ERROR_CANCELLED, ERROR_NO_DATA, ERROR_PIPE_CONNECTED, ERROR_PIPE_LISTENING, HANDLE,
            WAIT_OBJECT_0,
        },
        Storage::FileSystem::{
            ReadFile, WriteFile, FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX,
            PIPE_ACCESS_INBOUND, SECURITY_IDENTIFICATION,
        },
        System::{
            Com::{
                CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
            },
            Pipes::{
                ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe,
                GetNamedPipeClientProcessId, GetNamedPipeServerProcessId, PIPE_NOWAIT,
                PIPE_REJECT_REMOTE_CLIENTS,
            },
            Threading::{
                GetProcessId, OpenProcess, WaitForSingleObject, PROCESS_QUERY_LIMITED_INFORMATION,
            },
        },
        UI::Shell::{
            ShellExecuteExW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS,
            SHELLEXECUTEINFOW,
        },
    },
};

use super::machine_change;
use super::reports::{self, Reports};
use crate::{cancel::OpHandle, windows_scan::check_cancel};

const READER_ARG: &str = "--read-startup-impact";
const MAX_MESSAGE: usize = 24 * 1024 * 1024;
const POLL_INTERVAL: Duration = Duration::from_millis(20);
const READER_TIMEOUT: Duration = Duration::from_secs(20);
static REQUEST: Mutex<()> = Mutex::new(());
const PROCEED: [u8; 1] = [1];

struct Apartment;

impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

fn pipe_name(id: Uuid) -> String {
    format!(r"\\.\pipe\filesup-startup-impact-{id}")
}

pub(super) fn request() -> Result<Reports, String> {
    request_reply(READER_ARG, None, None)
}

pub(super) fn request_machine_change(payload: &str, handle: &OpHandle) -> Result<bool, String> {
    request_reply(machine_change::ARGUMENT, Some(payload), Some(handle))
}

fn request_reply<T: DeserializeOwned>(
    argument: &str,
    payload: Option<&str>,
    authorize: Option<&OpHandle>,
) -> Result<T, String> {
    let _request = REQUEST
        .try_lock()
        .ok_or("Another Windows administrator request is in progress.")?;
    let id = Uuid::new_v4();
    let pipe = open_pipe(id, authorize.is_some())?;
    let process = launch(argument, id, payload)?;
    let deadline = Instant::now() + READER_TIMEOUT;
    connect(*pipe, *process, deadline)?;
    if let Some(handle) = authorize {
        // Only the confirmed helper gets the go-ahead, and only after the
        // Windows prompt returns and the FilesUp request is still active.
        check_cancel(handle)?;
        send_proceed(*pipe)?;
    }
    receive_reply(*pipe, deadline)
}

fn open_pipe(id: Uuid, duplex: bool) -> Result<Owned<HANDLE>, String> {
    let name = HSTRING::from(pipe_name(id));
    let access = if duplex {
        PIPE_ACCESS_DUPLEX
    } else {
        PIPE_ACCESS_INBOUND
    };
    let pipe = unsafe {
        CreateNamedPipeW(
            PCWSTR(name.as_ptr()),
            access | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_NOWAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            if duplex { 64 } else { 0 },
            64 * 1024,
            0,
            None,
        )
    };
    if pipe.is_invalid() {
        let error = windows::core::Error::from_win32();
        return Err(format!(
            "Could not open the startup report connection: {error}"
        ));
    }
    Ok(unsafe { Owned::new(pipe) })
}

fn send_proceed(pipe: HANDLE) -> Result<(), String> {
    let mut sent = 0;
    unsafe { WriteFile(pipe, Some(&PROCEED), Some(&mut sent), None) }
        .map_err(|error| format!("Could not authorize the Windows startup helper: {error}"))?;
    if sent != PROCEED.len() as u32 {
        return Err("The Windows startup helper did not receive authorization.".into());
    }
    Ok(())
}

fn receive_reply<T: DeserializeOwned>(pipe: HANDLE, deadline: Instant) -> Result<T, String> {
    let mut length = [0u8; size_of::<u32>()];
    receive(pipe, &mut length, deadline)?;
    let length = u32::from_le_bytes(length) as usize;
    if length == 0 || length > MAX_MESSAGE {
        return Err("Windows returned an invalid startup report size.".into());
    }
    let mut payload = vec![0u8; length];
    receive(pipe, &mut payload, deadline)?;
    serde_json::from_slice(&payload)
        .map_err(|error| format!("Could not decode the Windows startup report: {error}"))?
}

fn launch(argument: &str, id: Uuid, payload: Option<&str>) -> Result<Owned<HANDLE>, String> {
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }
        .ok()
        .map_err(|error| format!("Could not initialize the Windows startup reader: {error}"))?;
    let _apartment = Apartment;
    let executable = env::current_exe().map_err(|error| error.to_string())?;
    let directory = reports::windows_directory().map_err(|error| error.to_string())?;
    let executable = HSTRING::from(executable.as_os_str());
    let directory = HSTRING::from(directory.as_os_str());
    // Payloads are encoded before this call and passed directly to FilesUp.exe.
    let arguments = HSTRING::from(format!(
        "{argument} {id} {} {}",
        std::process::id(),
        payload.unwrap_or("")
    ));
    let mut launch = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(executable.as_ptr()),
        lpDirectory: PCWSTR(directory.as_ptr()),
        lpParameters: PCWSTR(arguments.as_ptr()),
        nShow: 0, // SW_HIDE: the reader has no user interface outside the Windows approval prompt.
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut launch) }.map_err(|error| {
        if error.code() == HRESULT::from_win32(ERROR_CANCELLED.0) {
            "Windows administrator approval was canceled.".into()
        } else {
            format!("Could not open the Windows startup reader: {error}")
        }
    })?;
    let process = launch.hProcess;
    if process.is_invalid() {
        return Err("Windows did not return a handle for the startup reader.".into());
    }
    Ok(unsafe { Owned::new(process) })
}

fn connect(pipe: HANDLE, process: HANDLE, deadline: Instant) -> Result<(), String> {
    let expected_pid = unsafe { GetProcessId(process) };
    if expected_pid == 0 {
        return Err("Could not identify the Windows startup reader.".into());
    }
    while Instant::now() < deadline {
        let connected = match unsafe { ConnectNamedPipe(pipe, None) } {
            Ok(()) => true,
            Err(error) if error.code() == HRESULT::from_win32(ERROR_PIPE_CONNECTED.0) => true,
            Err(error) if error.code() == HRESULT::from_win32(ERROR_PIPE_LISTENING.0) => false,
            Err(error) if error.code() == HRESULT::from_win32(ERROR_NO_DATA.0) => {
                let _ = unsafe { DisconnectNamedPipe(pipe) };
                false
            }
            Err(error) => {
                return Err(format!(
                    "Could not connect to the Windows startup reader: {error}"
                ))
            }
        };
        if connected {
            let mut pid = 0;
            if unsafe { GetNamedPipeClientProcessId(pipe, &mut pid) }.is_ok() {
                if pid == expected_pid {
                    return Ok(());
                }
                // Only accept the one helper process returned by Windows.
                let _ = unsafe { DisconnectNamedPipe(pipe) };
            }
        }
        if unsafe { WaitForSingleObject(process, 0) } == WAIT_OBJECT_0 {
            return Err(
                "The Windows startup reader exited before it could return a report.".into(),
            );
        }
        thread::sleep(POLL_INTERVAL);
    }
    Err("The Windows startup reader did not connect in time.".into())
}

fn receive(pipe: HANDLE, mut out: &mut [u8], deadline: Instant) -> Result<(), String> {
    while !out.is_empty() && Instant::now() < deadline {
        let mut size = 0;
        match unsafe { ReadFile(pipe, Some(&mut *out), Some(&mut size), None) } {
            Ok(()) if size > 0 => out = &mut out[size as usize..],
            Ok(()) => thread::sleep(POLL_INTERVAL),
            Err(error) if error.code() == HRESULT::from_win32(ERROR_NO_DATA.0) => {
                thread::sleep(POLL_INTERVAL);
            }
            Err(error) => {
                return Err(format!(
                    "Could not receive the Windows startup report: {error}"
                ))
            }
        }
    }
    if out.is_empty() {
        Ok(())
    } else {
        Err("The Windows startup report timed out.".into())
    }
}

// main calls this before initializing Tauri. The elevated process only serves this request.
pub fn run_if_requested() -> Option<i32> {
    let mut args = env::args_os().skip(1);
    let command = args.next()?;
    let machine = command == machine_change::ARGUMENT;
    if !machine && command != READER_ARG {
        return None;
    }
    let mut read = || {
        let id = args.next()?.to_str()?.parse::<Uuid>().ok()?;
        let pid = args.next()?.to_str()?.parse::<u32>().ok()?;
        if machine {
            let payload = args.next()?;
            let payload = payload.to_str()?;
            if args.next().is_some() {
                return None;
            }
            serve(id, pid, true, |_| machine_change::apply(payload)).ok()
        } else {
            if args.next().is_some() {
                return None;
            }
            serve(id, pid, false, read_for_server).ok()
        }
    };
    Some(if read().is_some() { 0 } else { 1 })
}

fn serve<T: Serialize>(
    id: Uuid,
    expected_server: u32,
    require_proceed: bool,
    work: impl FnOnce(u32) -> Result<T, String>,
) -> Result<(), String> {
    let mut pipe = OpenOptions::new()
        .read(require_proceed)
        .write(true)
        // The elevated client never allows the standard-privilege server to impersonate it.
        .security_qos_flags(SECURITY_IDENTIFICATION.0)
        .open(pipe_name(id))
        .map_err(|error| error.to_string())?;
    let mut server = 0;
    unsafe { GetNamedPipeServerProcessId(HANDLE(pipe.as_raw_handle()), &mut server) }
        .map_err(|error| error.to_string())?;
    if server == 0 || server != expected_server {
        return Err("The startup report connection belongs to another process.".into());
    }
    if require_proceed {
        let mut received = [0];
        pipe.read_exact(&mut received)
            .map_err(|error| error.to_string())?;
        if received != PROCEED {
            return Err("The startup setting change was not authorized.".into());
        }
    }
    let reply = work(server);
    let payload = serde_json::to_vec(&reply).map_err(|error| error.to_string())?;
    if payload.len() > MAX_MESSAGE {
        return Err("The Windows startup report is too large.".into());
    }
    pipe.write_all(&(payload.len() as u32).to_le_bytes())
        .map_err(|error| error.to_string())?;
    pipe.write_all(&payload)
        .map_err(|error| error.to_string())?;
    // Keep the client connected until the standard-privilege side receives the frame.
    pipe.sync_all().map_err(|error| error.to_string())
}

fn read_for_server(server: u32) -> Result<Reports, String> {
    let process = unsafe {
        Owned::new(
            OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, server)
                .map_err(|error| format!("Could not identify the FilesUp account: {error}"))?,
        )
    };
    Reports::for_process(*process)
        .map_err(|error| format!("Could not read Windows startup reports: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    };
    use windows::Win32::System::Threading::GetCurrentProcess;

    #[test]
    fn helper_cannot_apply_a_change_before_the_parent_sends_approval() {
        for proceed in [false, true] {
            let id = Uuid::new_v4();
            let pipe = open_pipe(id, true).unwrap();
            let invoked = Arc::new(AtomicBool::new(false));
            let observed = Arc::clone(&invoked);
            let helper = thread::spawn(move || {
                serve(id, std::process::id(), true, |_| {
                    observed.store(true, Ordering::SeqCst);
                    Ok(true)
                })
            });
            let deadline = Instant::now() + Duration::from_secs(5);
            connect(*pipe, unsafe { GetCurrentProcess() }, deadline).unwrap();
            assert!(!invoked.load(Ordering::SeqCst));
            if proceed {
                send_proceed(*pipe).unwrap();
                assert!(receive_reply::<bool>(*pipe, deadline).unwrap());
            }
            drop(pipe);
            let result = helper.join().unwrap();
            assert_eq!(result.is_ok(), proceed);
            assert_eq!(invoked.load(Ordering::SeqCst), proceed);
        }
    }
}
