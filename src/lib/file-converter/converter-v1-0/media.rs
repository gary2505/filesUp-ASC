use super::engines::{self, Engines};
use super::{check_canceled, output_name, Settings};
use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::cancel::OpHandle;

const GIF_WIDTH: i32 = 640;

/// Converts audio and video through the FFmpeg add-on and moves the staged
/// result next to the originals without overwriting existing files.
pub(super) fn publish(
    source: &Path,
    stem: &str,
    settings: &Settings,
    engines: &Engines,
    directory: &Path,
    handle: &OpHandle,
) -> Result<Vec<PathBuf>> {
    let target = settings.target.as_str();
    // Staging in the output folder keeps the final rename on the same volume.
    let staging = tempfile::tempdir_in(directory).context("Cannot create a temporary output folder")?;
    let staged = staging.path().join(format!("out.{target}"));
    let binary = engines.ffmpeg()?;
    let mut command = Command::new(binary);
    command.arg("-hide_banner").arg("-y").arg("-i").arg(source);
    match target {
        "mp3" => command.args(["-c:a", "libmp3lame", "-q:a", "2"]),
        "wav" => command.args(["-c:a", "pcm_s16le"]),
        "flac" => command.args(["-c:a", "flac"]),
        "aac" => command.args(["-c:a", "aac", "-b:a", "192k"]),
        "mp4" => command.args([
            "-c:v",
            "libx264",
            "-preset",
            "medium",
            "-crf",
            "23",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-b:a",
            "160k",
            "-movflags",
            "+faststart",
        ]),
        "webm" => command.args(["-c:v", "libvpx-vp9", "-crf", "30", "-b:v", "0", "-c:a", "libopus"]),
        "mkv" => command.args([
            "-c:v",
            "libx264",
            "-preset",
            "medium",
            "-crf",
            "23",
            "-c:a",
            "aac",
            "-b:a",
            "160k",
        ]),
        "gif" => command.args([
            "-an",
            "-vf",
            &format!(
                "fps=12,scale={GIF_WIDTH}:-1:flags=lanczos,split[s0][s1];[s0]palettegen[p];[s1][p]paletteuse"
            ),
        ]),
        _ => bail!("Unsupported media output: {target}"),
    };
    command.arg(&staged);
    engines::run_command(command, "FFmpeg", handle)?;
    check_canceled(handle)?;
    if std::fs::metadata(&staged).is_ok_and(|meta| meta.len() > 0) {
        let published = publish_move(directory, stem, target, &staged)?;
        staging.close().context("Cannot remove the temporary output folder")?;
        return Ok(vec![published]);
    }
    bail!("FFmpeg did not produce an output file")
}

/// Moves a converted file next to the originals, adding a suffix on collisions.
fn publish_move(directory: &Path, stem: &str, extension: &str, file: &Path) -> Result<PathBuf> {
    for index in 0..10_000 {
        let target = directory.join(output_name(stem, extension, index));
        match std::fs::rename(file, &target) {
            Ok(()) => return Ok(target),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(error).with_context(|| format!("Cannot save {}", target.display()))
            }
        }
    }
    bail!("Unable to find an unused output filename")
}
