//! Linux print-spooler proof driver. It is not an app entry point: the binary initializes GTK,
//! runs the main loop on its main thread, and lets the crate's worker-thread print seam use the
//! same GtkPrintJob source-file path as the print dialog.

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("linux-print-proof runs only on Linux");
    std::process::exit(2);
}

#[cfg(all(target_os = "linux", debug_assertions))]
mod proof {
    use sha2::Digest;
    use std::path::PathBuf;
    use std::process::ExitCode;
    use std::sync::mpsc;
    use std::thread;

    use base64::Engine as _;
    use gtk::glib;
    use gtk4 as gtk;

    fn usage() -> ExitCode {
        eprintln!(
            "usage: linux-print-proof --printers | --make-native <output.pdf> | --file <input.pdf> <output.pdf> | --printer <input.pdf> <printer-name> | --raster-printer <input.pdf> <printer-name> | --raster-printer-dir <png-dir> <printer-name>"
        );
        ExitCode::from(2)
    }

    fn uri(path: &str) -> String {
        glib::filename_to_uri(path, None)
            .map(|uri| uri.to_string())
            .unwrap_or_else(|_| format!("file://{path}"))
    }

    fn list_printers() -> ExitCode {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(nsh_app_ebirforms::linux_printers_for_test());
        });
        let context = glib::MainContext::default();
        let result = loop {
            if let Ok(result) = rx.try_recv() {
                break result;
            }
            context.iteration(true);
        };
        match result {
            Ok(lines) => {
                for line in lines {
                    println!("{line}");
                }
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("{}", bir_core::logging::redact_secrets(&error));
                ExitCode::from(1)
            }
        }
    }

    fn png_size(bytes: &[u8]) -> Result<(u32, u32), String> {
        if bytes.len() < 24 || &bytes[..8] != b"\x89PNG\r\n\x1a\n" {
            return Err("The raster page is not a PNG.".to_owned());
        }
        Ok((
            u32::from_be_bytes(bytes[16..20].try_into().map_err(|_| "bad PNG width")?),
            u32::from_be_bytes(bytes[20..24].try_into().map_err(|_| "bad PNG height")?),
        ))
    }

    /// Rasterize the same empty committed 2307 sheet through lane C's native raster painter.
    /// The input path still names the native PDF being compared; the output itself is not
    /// re-rendered here, so this proof exercises the real production fallback input.
    fn native_raster_images() -> Result<Vec<nsh_app_ebirforms::SheetImage>, String> {
        const RASTER_PRINT_DPI: f64 = 192.0;
        let data = bir_sheet::embedded_sheet("2307-2018")
            .map_err(|error| format!("The committed sheet could not be read: {error}"))?;
        let filled = bir_sheet::FilledSheet::empty(&data);
        let pages = bir_sheet::layout(&filled)
            .map_err(|error| format!("The committed sheet did not lay out: {error}"))?;
        pages
            .iter()
            .map(|page| {
                bir_sheet::raster::rasterize_page(page, RASTER_PRINT_DPI)
                    .map_err(|error| {
                        format!("The native raster page could not be painted: {error}")
                    })
                    .and_then(nsh_app_ebirforms::raster_sheet_image_for_test)
            })
            .collect()
    }

    /// Makes the fallback input from PNG pages already rendered outside the container. The container
    /// image intentionally carries no PDF rasterizer; rendering the same native PDF on the host and
    /// passing the pages here still exercises the exact GTK draw-page fallback under test.
    fn images_from_pngs(files: Vec<PathBuf>) -> Result<Vec<nsh_app_ebirforms::SheetImage>, String> {
        let mut images = Vec::new();
        for file in files {
            let bytes = std::fs::read(&file)
                .map_err(|error| format!("Could not read {}: {error}", file.display()))?;
            let (width, height) = png_size(&bytes)?;
            images.push(nsh_app_ebirforms::SheetImage {
                src: format!(
                    "data:image/png;base64,{}",
                    base64::engine::general_purpose::STANDARD.encode(bytes)
                ),
                width: f64::from(width) / 2.0,
                height: f64::from(height) / 2.0,
            });
        }
        Ok(images)
    }

    /// Reads every PNG page in `dir`, in filename order.
    fn raster_images_from_dir(dir: &str) -> Result<Vec<nsh_app_ebirforms::SheetImage>, String> {
        let mut files = std::fs::read_dir(dir)
            .map_err(|error| format!("Could not read {dir}: {error}"))?
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| path.extension().is_some_and(|ext| ext == "png"))
            .collect::<Vec<_>>();
        files.sort();
        let images = images_from_pngs(files)?;
        if images.is_empty() {
            return Err(format!("{dir} holds no PNG pages"));
        }
        Ok(images)
    }

    fn report(result: Result<(), String>) -> ExitCode {
        match result {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("{}", bir_core::logging::redact_secrets(&error));
                ExitCode::from(1)
            }
        }
    }

    fn make_native(path: &str) -> ExitCode {
        let result = (|| -> Result<(), String> {
            let data = bir_sheet::embedded_sheet("2307-2018")
                .map_err(|error| format!("The committed sheet could not be read: {error}"))?;
            let filled = bir_sheet::FilledSheet::empty(&data);
            let pages = bir_sheet::layout(&filled)
                .map_err(|error| format!("The committed sheet did not lay out: {error}"))?;
            let mut fonts = bir_sheet::pdf::Fonts::default();
            let pdf = bir_sheet::pdf::write_pdf(&pages, &mut fonts)
                .map_err(|error| format!("The native PDF could not be written: {error}"))?;
            let envelope_hash = sha2::Sha256::digest(b"linux-print-proof:2307-2018:blank")
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>();
            let expectation = bir_print::html_output::PdfExpectation {
                form_code: "2307".to_owned(),
                revision: "2018".to_owned(),
                envelope_hash,
                expected_page_count: pages.len(),
                width_points: bir_sheet::PAPER_WIDTH_PT,
                height_points: bir_sheet::PAPER_HEIGHT_PT,
            };
            let (pdf, _) = bir_print::pdf_output::finalize_native_pdf(&pdf, &expectation)
                .map_err(|error| format!("The native PDF did not validate: {error}"))?;
            std::fs::write(path, pdf).map_err(|error| format!("Could not write {path}: {error}"))
        })();
        match result {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("{}", bir_core::logging::redact_secrets(&error));
                ExitCode::from(1)
            }
        }
    }

    pub(super) fn run() -> ExitCode {
        let args: Vec<String> = std::env::args().skip(1).collect();
        if let [mode, output] = args.as_slice()
            && mode == "--make-native"
        {
            return make_native(output);
        }
        if args.len() == 1 && args[0] == "--printers" {
            if gtk::init().is_err() {
                eprintln!("GTK could not be initialized");
                return ExitCode::from(1);
            }
            return list_printers();
        }
        if let [mode, input, printer] = args.as_slice()
            && (mode == "--raster-printer" || mode == "--raster-printer-dir")
        {
            let images = match if mode == "--raster-printer" {
                native_raster_images()
            } else {
                raster_images_from_dir(input)
            } {
                Ok(images) => images,
                Err(error) => return report(Err(error)),
            };
            if gtk::init().is_err() {
                return report(Err("GTK could not be initialized".to_owned()));
            }
            let (tx, rx) = mpsc::channel();
            let printer = printer.clone();
            thread::spawn(move || {
                let _ = tx.send(nsh_app_ebirforms::linux_print_raster_to_printer_for_test(
                    images, "proof", &printer,
                ));
            });
            let context = glib::MainContext::default();
            let result = loop {
                if let Ok(result) = rx.try_recv() {
                    break result;
                }
                context.iteration(true);
            };
            return report(result);
        }
        let (file, input, printer) = match args.as_slice() {
            [mode, input, output] if mode == "--file" => {
                (Some(output.clone()), input.clone(), None)
            }
            [mode, input, name] if mode == "--printer" => (None, input.clone(), Some(name.clone())),
            _ => return usage(),
        };
        if gtk::init().is_err() {
            eprintln!("GTK could not be initialized");
            return ExitCode::from(1);
        }
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let result = if let Some(output) = file {
                nsh_app_ebirforms::linux_print_pdf_to_file_for_test(
                    PathBuf::from(input),
                    "proof",
                    &uri(&output),
                )
            } else {
                nsh_app_ebirforms::linux_print_pdf_to_printer_for_test(
                    PathBuf::from(input),
                    "proof",
                    printer.as_deref().unwrap_or("PDF"),
                )
            };
            let _ = tx.send(result);
        });
        let context = glib::MainContext::default();
        let result = loop {
            if let Ok(result) = rx.try_recv() {
                break result;
            }
            context.iteration(true);
        };
        match result {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("{}", bir_core::logging::redact_secrets(&error));
                ExitCode::from(1)
            }
        }
    }
}

#[cfg(all(target_os = "linux", debug_assertions))]
fn main() -> std::process::ExitCode {
    proof::run()
}

#[cfg(all(target_os = "linux", not(debug_assertions)))]
fn main() {
    eprintln!(
        "linux-print-proof is a development proof binary and is unavailable in release builds"
    );
    std::process::exit(2);
}
