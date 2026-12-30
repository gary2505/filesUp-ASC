use super::{check_canceled, Addons, Capabilities, AUDIO, IMAGES, VIDEO};
use anyhow::{anyhow, bail, Context, Result};
use std::collections::BTreeMap;
use std::io::{Read, Seek};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::cancel::OpHandle;

pub(super) struct Engines {
    office: Option<PathBuf>,
    poppler: Option<PathBuf>,
    tesseract: Option<PathBuf>,
    ffmpeg: Option<PathBuf>,
}

impl Engines {
    pub(super) fn discover() -> Self {
        Self {
            office: find_office(),
            poppler: which::which("pdftoppm").ok(),
            tesseract: find_executable("tesseract", "Tesseract-OCR/tesseract.exe"),
            ffmpeg: find_ffmpeg(),
        }
    }

    pub(super) fn enabled(self, addons: &Addons) -> Self {
        Self {
            office: self.office.filter(|_| addons.libre_office),
            poppler: self.poppler.filter(|_| addons.poppler),
            tesseract: self.tesseract.filter(|_| addons.tesseract),
            ffmpeg: self.ffmpeg.filter(|_| addons.ffmpeg),
        }
    }

    pub(super) fn capabilities(&self, addons: &Addons) -> Capabilities {
        let installed = BTreeMap::from([
            ("libreOffice", self.office.is_some()),
            ("poppler", self.poppler.is_some()),
            ("tesseract", self.tesseract.is_some()),
            ("ffmpeg", self.ffmpeg.is_some()),
        ]);
        let office = addons.libre_office && self.office.is_some();
        let rasterize = addons.poppler && self.poppler.is_some();
        let media = addons.ffmpeg && self.ffmpeg.is_some();
        let mut targets = BTreeMap::new();
        for ext in IMAGES {
            targets.insert(
                *ext,
                IMAGES
                    .iter()
                    .copied()
                    .filter(|candidate| candidate != ext)
                    .chain(["pdf"])
                    .collect(),
            );
        }
        let mut pdf = vec!["docx", "odt", "txt"];
        if cfg!(windows) || rasterize {
            pdf.extend(["png", "jpg"]);
        }
        targets.insert("pdf", pdf);
        targets.insert("txt", vec!["docx", "odt", "html"]);
        for (source, cross_format) in [("docx", "odt"), ("odt", "docx")] {
            let mut formats = vec![cross_format, "txt", "html"];
            if office {
                formats.insert(0, "pdf");
            }
            targets.insert(source, formats);
        }
        if office {
            targets.insert("xlsx", vec!["ods", "csv", "pdf"]);
            targets.insert("ods", vec!["xlsx", "csv", "pdf"]);
        }
        if media {
            for ext in AUDIO {
                targets.insert(
                    *ext,
                    AUDIO
                        .iter()
                        .copied()
                        .filter(|candidate| candidate != ext)
                        .collect(),
                );
            }
            for ext in VIDEO {
                targets.insert(
                    *ext,
                    VIDEO
                        .iter()
                        .copied()
                        .filter(|candidate| candidate != ext)
                        .chain(["gif"])
                        .collect(),
                );
            }
        }
        Capabilities {
            targets,
            installed,
            ocr: cfg!(windows) || (rasterize && addons.tesseract && self.tesseract.is_some()),
        }
    }

    pub(super) fn ffmpeg(&self) -> Result<&Path> {
        self.ffmpeg
            .as_deref()
            .ok_or_else(|| anyhow!("Enable FFmpeg in Converter add-ons"))
    }

    pub(super) fn office(&self, source: &Path, target: &str, handle: &OpHandle) -> Result<Vec<u8>> {
        let binary = self
            .office
            .as_ref()
            .ok_or_else(|| anyhow!("Enable LibreOffice in Converter add-ons"))?;
        let temp = tempfile::tempdir()?;
        let profile_dir = temp.path().join("profile");
        let profile = url::Url::from_directory_path(&profile_dir)
            .map_err(|_| anyhow!("Cannot create a temporary LibreOffice profile"))?;
        let mut command = Command::new(binary);
        let filter = if target == "csv" {
            "csv:Text - txt - csv (StarCalc):44,34,76,1"
        } else {
            target
        };
        command
            .arg(format!("-env:UserInstallation={profile}"))
            .args(["--headless", "--convert-to", filter, "--outdir"])
            .arg(temp.path())
            .arg(source);
        run_command(command, "LibreOffice", handle)?;
        let filename = source
            .with_extension(target)
            .file_name()
            .ok_or_else(|| anyhow!("Invalid source name"))?
            .to_owned();
        std::fs::read(temp.path().join(filename))
            .context("LibreOffice did not produce an output file")
    }

    pub(super) fn raster(
        &self,
        source: &Path,
        page: u32,
        directory: &Path,
        dpi: Option<u16>,
        handle: &OpHandle,
    ) -> Result<PathBuf> {
        let binary = self
            .poppler
            .as_ref()
            .ok_or_else(|| anyhow!("Enable Poppler in Converter add-ons"))?;
        let prefix = directory.join("page");
        let page = page.to_string();
        let mut command = Command::new(binary);
        command.args(["-f", &page, "-l", &page]);
        if let Some(dpi) = dpi {
            command.args(["-r", &dpi.to_string(), "-cropbox"]);
        } else {
            command.args(["-scale-to", "2600"]);
        }
        command
            .args(["-png", "-singlefile"])
            .arg(source)
            .arg(&prefix);
        let output = prefix.with_extension("png");
        if output.exists() {
            std::fs::remove_file(&output)?;
        }
        run_command(command, "Poppler", handle)?;
        Ok(output)
    }

    pub(super) fn ocr(&self, source: &Path, directory: &Path, handle: &OpHandle) -> Result<String> {
        #[cfg(windows)]
        {
            use crate::commands::basic::ocr_png_path_windows;

            check_canceled(handle)?;
            let result = ocr_png_path_windows(source).map_err(anyhow::Error::msg);
            check_canceled(handle)?;
            match result {
                Ok(page) if !page.text.trim().is_empty() || self.tesseract.is_none() => {
                    if page.lines.is_empty() {
                        return Ok(page.text);
                    }
                    let lines: Vec<_> = page.lines.into_iter().map(|line| line.text).collect();
                    return Ok(lines.join("\n"));
                }
                Ok(_) => {}
                Err(error) if self.tesseract.is_some() => {
                    return self
                        .tesseract_ocr(source, directory, handle)
                        .with_context(|| format!("Windows OCR failed\n{error}"));
                }
                Err(error) => return Err(error).context("Windows OCR failed"),
            }
        }
        self.tesseract_ocr(source, directory, handle)
    }

    pub(super) fn tesseract_ocr(
        &self,
        source: &Path,
        directory: &Path,
        handle: &OpHandle,
    ) -> Result<String> {
        let binary = self
            .tesseract
            .as_ref()
            .ok_or_else(|| anyhow!("Enable Tesseract in Converter add-ons"))?;
        let mut command = Command::new(binary);
        let prefix = directory.join("ocr");
        command.arg(source).arg(&prefix).args(["-l", "eng"]);
        let output = prefix.with_extension("txt");
        if output.exists() {
            std::fs::remove_file(&output)?;
        }
        run_command(command, "Tesseract", handle)?;
        std::fs::read_to_string(output).context("Cannot read OCR output")
    }
}

fn find_office() -> Option<PathBuf> {
    #[cfg(windows)]
    return find_executable("soffice.com", "LibreOffice/program/soffice.com");
    #[cfg(not(windows))]
    return which::which("soffice").ok().or_else(|| {
        let app = PathBuf::from("/Applications/LibreOffice.app/Contents/MacOS/soffice");
        app.is_file().then_some(app)
    });
}

fn find_ffmpeg() -> Option<PathBuf> {
    which::which("ffmpeg")
        .ok()
        .or_else(|| find_executable("ffmpeg.exe", "ffmpeg/bin/ffmpeg.exe"))
}

fn find_executable(name: &str, program_files_path: &str) -> Option<PathBuf> {
    which::which(name).ok().or_else(|| {
        ["ProgramW6432", "ProgramFiles", "ProgramFiles(x86)"]
            .into_iter()
            .filter_map(std::env::var_os)
            .map(|root| PathBuf::from(root).join(program_files_path))
            .find(|path| path.is_file())
    })
}

pub(super) fn run_command(mut command: Command, name: &str, handle: &OpHandle) -> Result<()> {
    check_canceled(handle)?;
    let mut diagnostics =
        tempfile::tempfile().context("Cannot capture conversion engine errors")?;
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::from(diagnostics.try_clone()?));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    let mut child = command
        .spawn()
        .with_context(|| format!("Cannot start {name}"))?;
    let deadline = Instant::now() + Duration::from_secs(180);
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(status)) => {
                let mut bytes = Vec::new();
                let _ = diagnostics
                    .rewind()
                    .and_then(|()| (&mut diagnostics).take(4096).read_to_end(&mut bytes));
                let details = String::from_utf8_lossy(&bytes);
                let details = details.trim();
                if details.is_empty() {
                    bail!("{name} failed ({status})");
                }
                bail!("{name} failed ({status})\n{details}");
            }
            Ok(None) if Instant::now() < deadline && check_canceled(handle).is_ok() => {
                std::thread::sleep(Duration::from_millis(50));
            }
            result => {
                let _ = child.kill();
                let _ = child.wait();
                result?;
                check_canceled(handle)?;
                bail!("{name} timed out");
            }
        }
    }
}
