use bir_pdf_compare::{CompareOptions, compare_pdf_files};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 || args.len() > 4 {
        eprintln!(
            "usage: bir-pdf-compare REFERENCE.pdf NATIVE.pdf [dpi] [subpixel-steps]\n\
             pass rule: over16 <= 8% and mean diff <= 12 after best shift within +/-3 px"
        );
        std::process::exit(2);
    }
    let dpi = args.get(2).and_then(|x| x.parse().ok()).unwrap_or(150.0);
    let subpixel_steps = args.get(3).and_then(|x| x.parse().ok()).unwrap_or(1);
    let options = CompareOptions {
        dpi,
        subpixel_steps,
        ..CompareOptions::default()
    };
    match compare_pdf_files(&args[0], &args[1], options) {
        Ok(report) => {
            println!(
                "pages reference={} native={} match={}",
                report.reference_pages, report.native_pages, report.page_count_match
            );
            println!(
                "fonts reference_embedded={} native_embedded={}",
                report.reference_fonts_embedded, report.native_fonts_embedded
            );
            for page in &report.pages {
                println!(
                    "page {} a4={} size={:.2}x{:.2}pt over16={:.3}% mean={:.3} shift=({:+.3},{:+.3})px pass={}",
                    page.page,
                    page.a4,
                    page.width_pt,
                    page.height_pt,
                    page.over16_percent,
                    page.mean_diff,
                    page.shift_x_px,
                    page.shift_y_px,
                    page.pass
                );
            }
            println!("pass={}", report.pass);
            if !report.pass {
                std::process::exit(1);
            }
        }
        Err(error) => {
            let kind = match error {
                bir_pdf_compare::CompareError::Io { .. } => "input/output",
                bir_pdf_compare::CompareError::Pdf { .. } => "PDF parse",
                bir_pdf_compare::CompareError::MissingPage { .. } => "missing page",
                bir_pdf_compare::CompareError::Dimensions { .. } => "dimensions",
            };
            eprintln!("comparison failed: {kind}");
            std::process::exit(2);
        }
    }
}
