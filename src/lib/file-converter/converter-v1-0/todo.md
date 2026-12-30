# File Converter

- [x] Register one cancellable Rust conversion backend and CoreBridge policy.
- [x] Add P2 Quick Convert, P3 preview actions, and Explorer navigation and Home links.
- [x] Build the P3 batch workspace with file picking, P2 drag-and-drop, presets and format-specific settings.
- [x] Preserve originals and existing results, and expose results, progress, history and retries.
- [x] Support optional LibreOffice, Poppler and Tesseract engines with capability-based menus.
- [x] Check the frontend build and test JPEG, BMP, WebP, ICO, TIFF, combined PDFs, editable documents and output collisions. Smoke-test JPG conversion in the desktop workspace.
- [x] Verify real LibreOffice, Poppler and Tesseract conversions and open the batch workspace from the left sidebar.
- [x] i18n the converter UI across all 7 locales (ar/en/es/fr/ja/ru/zh) with `converter.*` keys, `$_()` calls and search-label comments.
- [x] Add audio conversion in v2: MP3, WAV, FLAC, AAC.
- [x] Add video conversion in v2: MP4, WebM, MKV, GIF.
- [x] Both v2 tracks use FFmpeg as an optional add-on engine, detected and enabled like LibreOffice/Poppler/Tesseract (no Tauri plugins).
- [ ] Smoke-test v2 conversions and the i18n'd UI in the desktop workspace.

## Optional engines

Enable detected engines in **Conversion add-ons**. LibreOffice supplies Office-to-PDF and spreadsheet conversions. FFmpeg supplies audio and video conversions, including animated GIF with a 640px palette. CSV exports the first sheet. [LibreOffice command-line conversion](https://help.libreoffice.org/latest/en-GB/text/shared/guide/start_parameters.html) · [CSV export parameters](https://help.libreoffice.org/latest/en-ZA/text/shared/guide/csv_params.html) · [FFmpeg download](https://ffmpeg.org/download.html)

Windows PNG and JPG exports and Windows OCR share the PDF.js renderer with PDF Preview. Tesseract remains an optional Windows OCR fallback. On macOS and Linux, enable Poppler for PDF-to-image exports and enable Tesseract as well for OCR. Tesseract requires English language data. [Poppler pdftoppm reference](https://manpages.debian.org/unstable/poppler-utils/pdftoppm.1.en.html) · [Tesseract language data](https://tesseract-ocr.github.io/tessdoc/Installation.html)

PDF-to-image exports default to 144 DPI and accept 36–600 DPI. Large pages can require a lower DPI. PNG and JPG store the chosen density in their metadata.

Run the add-on tests with all four engines available.

```powershell
cargo test --manifest-path src-tauri/Cargo.toml --locked --lib 'converter_backend::tests::addons' -- --ignored
```
