use crate::cancel::{cleanup_op, is_canceled, register_op, wait_for_cancel, OpHandle, E_CANCELED};
use serde::Serialize;
use std::{io, process::Stdio};
use tauri::{ipc::Channel, WebviewWindow};
use tokio::{
    io::{AsyncRead, AsyncReadExt},
    process::{Child, Command},
};

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TerminalEvent {
    Output { stderr: bool, bytes: Vec<u8> },
    Finished { status: Result<String, String> },
}

#[tauri::command]
pub async fn run_terminal_command(
    window: WebviewWindow,
    command: String,
    cwd: Option<String>,
    op_id: String,
    on_output: Channel<TerminalEvent>,
) -> Result<(), String> {
    if window.label() != "main" || command.trim().is_empty() {
        return Err("A command from the main window is required".into());
    }
    let cancel = register_op(&op_id);
    let status = run(&command, cwd.as_deref(), &cancel, &on_output).await;
    cleanup_op(&op_id);
    on_output
        .send(TerminalEvent::Finished { status })
        .map_err(|error| error.to_string())
}

async fn run(
    command: &str,
    cwd: Option<&str>,
    cancel: &OpHandle,
    output: &Channel<TerminalEvent>,
) -> Result<String, String> {
    if is_canceled(cancel) {
        return Err(E_CANCELED.into());
    }

    let mut shell = shell_command(command);
    if let Some(cwd) = cwd {
        shell.current_dir(cwd);
    }
    let mut child = shell
        .env("NO_COLOR", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|error| error.to_string())?;
    let pid = child.id();
    let stdout = child.stdout.take().expect("stdout configured as a pipe");
    let stderr = child.stderr.take().expect("stderr configured as a pipe");

    let result = tokio::select! {
        result = async {
            let (_, _, status) = tokio::try_join!(
                stream_output(stdout, false, output),
                stream_output(stderr, true, output),
                child.wait(),
            )?;
            Ok::<_, io::Error>(status)
        } => result.map(|status| status.to_string()).map_err(|error| error.to_string()),
        _ = wait_for_cancel(cancel) => Err(E_CANCELED.into()),
    };
    if result.is_err() {
        stop_process_tree(&mut child, pid).await;
    }
    result
}

async fn stream_output(
    mut reader: impl AsyncRead + Unpin,
    stderr: bool,
    output: &Channel<TerminalEvent>,
) -> io::Result<()> {
    let mut bytes = [0; 4096];
    loop {
        let length = reader.read(&mut bytes).await?;
        if length == 0 {
            return Ok(());
        }
        output
            .send(TerminalEvent::Output {
                stderr,
                bytes: bytes[..length].to_vec(),
            })
            .map_err(io::Error::other)?;
    }
}

#[cfg(windows)]
fn shell_command(command: &str) -> Command {
    let mut shell = Command::new("cmd.exe");
    shell
        .args(["/D", "/S", "/C"])
        .raw_arg(format!("\"chcp 65001 >nul & {command}\""))
        .creation_flags(0x08000000); // CREATE_NO_WINDOW
    shell
}

#[cfg(unix)]
fn shell_command(command: &str) -> Command {
    let mut shell = Command::new("/bin/sh");
    shell.args(["-c", command]).process_group(0);
    shell
}

async fn stop_process_tree(child: &mut Child, pid: Option<u32>) {
    if let Some(pid) = pid {
        #[cfg(windows)]
        let mut kill = {
            let mut taskkill = Command::new("taskkill.exe");
            taskkill
                .args(["/F", "/T", "/PID", &pid.to_string()])
                .creation_flags(0x08000000);
            taskkill
        };
        #[cfg(unix)]
        let mut kill = {
            let mut kill = Command::new("/bin/kill");
            kill.args(["-KILL", "--", &format!("-{pid}")]);
            kill
        };
        let _ = kill.output().await;
    }
    let _ = child.kill().await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[tokio::test]
    async fn streams_stdout_and_stderr_and_reports_exit_status() {
        let streams = Arc::new(Mutex::new([Vec::new(), Vec::new()]));
        let received = Arc::clone(&streams);
        let output = Channel::new(move |body| {
            let event: serde_json::Value = body.deserialize()?;
            let stream = usize::from(event["stderr"] == true);
            let bytes: Vec<u8> = serde_json::from_value(event["bytes"].clone())?;
            received.lock().unwrap()[stream].extend(bytes);
            Ok(())
        });
        #[cfg(windows)]
        let command = "echo p0-out& echo p0-err 1>&2& exit /b 7";
        #[cfg(unix)]
        let command = "echo p0-out; echo p0-err >&2; exit 7";
        let op_id = "terminal-test-output";
        let cancel = register_op(op_id);
        let status = run(command, None, &cancel, &output).await;
        cleanup_op(op_id);

        let streams = streams.lock().unwrap();
        assert!(String::from_utf8_lossy(&streams[0]).contains("p0-out"));
        assert!(String::from_utf8_lossy(&streams[1]).contains("p0-err"));
        assert!(status.unwrap().ends_with('7'));
    }
}
