use super::basic::seed_file_dialog_from_suggested_path;
use std::io::Write;
use std::path::Path;
use tauri::Window;

fn format_label(format: &str) -> Option<&'static str> {
    match format {
        "docx" => Some("Word document"),
        "odt" => Some("OpenDocument text"),
        "pdf" => Some("PDF document"),
        "txt" | "md" | "js" | "ts" | "json" | "html" | "xml" => Some("Text or code document"),
        _ => None,
    }
}

#[tauri::command]
pub fn pick_document_files(
    window: Window,
    suggested_path: Option<String>,
    multiple: Option<bool>,
    extensions: Option<Vec<String>>,
) -> Vec<String> {
    let dialog = rfd::FileDialog::new().set_parent(&window);
    let dialog = seed_file_dialog_from_suggested_path(dialog, suggested_path);
    let files = if multiple == Some(false) {
        dialog
            .set_title("Choose a document template")
            .add_filter(
                "Document templates",
                &[
                    "docx", "odt", "pdf", "txt", "md", "js", "ts", "json", "html", "xml",
                ],
            )
            .pick_file()
            .into_iter()
            .collect()
    } else {
        let dialog = match extensions {
            Some(extensions) if !extensions.is_empty() => {
                dialog.add_filter("Documents", &extensions)
            }
            _ => dialog,
        };
        dialog.pick_files().unwrap_or_default()
    };
    files
        .into_iter()
        .map(|path| path.to_string_lossy().into_owned())
        .collect()
}

#[tauri::command]
pub fn pick_document_save(
    window: Window,
    suggested_path: Option<String>,
    format: String,
    display_name: Option<String>,
    alternative_formats: Option<Vec<String>>,
    compare_text: Option<bool>,
) -> Result<Option<String>, String> {
    let label = if compare_text.unwrap_or(false) {
        "Text or code document"
    } else {
        format_label(&format).ok_or("Unsupported document format")?
    };
    let alternatives = alternative_formats.unwrap_or_default();
    let base_name = display_name.as_deref().unwrap_or("Untitled");
    let filename = if alternatives.is_empty() && !format.is_empty() {
        format!("{base_name}.{format}")
    } else {
        base_name.to_owned()
    };
    let mut dialog = rfd::FileDialog::new()
        .set_parent(&window)
        .set_file_name(filename);
    if !format.is_empty() {
        dialog = dialog.add_filter(format!("{label} (.{format})"), &[format.as_str()]);
    }
    for alternative in alternatives {
        if let Some(label) = format_label(&alternative).filter(|_| alternative != format) {
            dialog =
                dialog.add_filter(format!("{label} (.{alternative})"), &[alternative.as_str()]);
        }
    }
    Ok(seed_file_dialog_from_suggested_path(dialog, suggested_path)
        .save_file()
        .map(|mut path| {
            if path.extension().is_none() && !format.is_empty() {
                path.set_extension(format);
            }
            path.to_string_lossy().into_owned()
        }))
}

#[tauri::command]
pub async fn create_blank_document(
    path: String,
    format: String,
    template_path: Option<String>,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let path = Path::new(&path);
        if format_label(&format).is_none()
            || !path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case(&format))
        {
            return Err(format!("Use the .{format} extension for this document"));
        }
        super::document_drafts::atomic_document_write(
            path,
            |file| write_document(file, &format, template_path.as_deref()),
            || Ok(()),
            true,
        )
    })
    .await
    .map_err(|error| error.to_string())?
}

pub(super) fn write_document(
    file: &mut std::fs::File,
    format: &str,
    template_path: Option<&str>,
) -> Result<(), String> {
    if let Some(template_path) = template_path {
        let template = Path::new(&template_path);
        if !template.is_file()
            || !template
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case(&format))
        {
            return Err(format!("Choose a .{format} file as the template"));
        }
        let mut source = std::fs::File::open(template).map_err(|error| error.to_string())?;
        std::io::copy(&mut source, file).map_err(|error| error.to_string())?;
    } else {
        match format {
            "pdf" => {
                let page = [0, 0, 612, 792]
                    .into_iter()
                    .map(lopdf::Object::Integer)
                    .collect();
                super::pdf::blank_pdf(page)
                    .save_to(file)
                    .map_err(|error| error.to_string())?;
            }
            "docx" | "odt" => {
                let bytes = crate::converter_backend::encode_text_document("", format)
                    .map_err(|error| error.to_string())?;
                file.write_all(&bytes).map_err(|error| error.to_string())?;
            }
            "json" => file.write_all(b"{}\n").map_err(|error| error.to_string())?,
            _ => {}
        }
    }
    Ok(())
}
