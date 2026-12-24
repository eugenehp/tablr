use rust_xlsxwriter::{ExcelDateTime, Format, Workbook};
use std::path::{Path, PathBuf};
use std::process::Command;

fn tablr(args: &[&str]) -> (bool, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_tablr"))
        .args(args)
        .output()
        .expect("run tablr");
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn ok(args: &[&str]) -> String {
    let (success, stdout, stderr) = tablr(args);
    assert!(success, "tablr {args:?} failed:\n{stderr}");
    stdout
}

fn sample_csv() -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("examples/sales.csv")
        .to_string_lossy()
        .into_owned()
}

fn workbook(dir: &Path) -> PathBuf {
    let path = dir.join("book.xlsx");
    let mut wb = Workbook::new();
    let date = Format::new().set_num_format("yyyy-mm-dd");

    let ws = wb.add_worksheet();
    ws.set_name("Summary").unwrap();
    ws.write_string(0, 0, "Note").unwrap();
    ws.write_string(1, 0, "see Data").unwrap();

    let ws = wb.add_worksheet();
    ws.set_name("Data").unwrap();
    for (c, h) in ["Item", "Qty", "Price", "Shipped", "Active"]
        .iter()
        .enumerate()
    {
        ws.write_string(0, c as u16, *h).unwrap();
    }
    let rows = [
        ("Bolt", 100.0, 0.25, (2026, 1, 5), true),
        ("Nut", 2500.0, 0.05, (2026, 2, 17), false),
        ("Gear #3", 7.0, 12.5, (2026, 3, 1), true),
    ];
    for (i, (item, qty, price, (y, m, d), active)) in rows.iter().enumerate() {
        let r = i as u32 + 1;
        ws.write_string(r, 0, *item).unwrap();
        ws.write_number(r, 1, *qty).unwrap();
        ws.write_number(r, 2, *price).unwrap();
        let dt = ExcelDateTime::from_ymd(*y, *m, *d).unwrap();
        ws.write_datetime_with_format(r, 3, &dt, &date).unwrap();
        ws.write_boolean(r, 4, *active).unwrap();
    }
    wb.save(&path).unwrap();
    path
}

#[test]
fn sniffs_delimiter_outside_quoted_headers() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("quoted.csv");
    let csv = path.to_str().unwrap();
    for contents in [
        "Name;\"City, State, Country\"\nAlice;\"Boston, MA, USA\"\n",
        "\"Details, \"\"quoted\"\",\ncontinued\";Name\n\"a, b, c\";Alice\n",
    ] {
        std::fs::write(&path, contents).unwrap();
        let automatic = ok(&[csv, "-f", "md"]);
        let explicit = ok(&[csv, "-f", "md", "--delimiter", ";"]);
        assert_eq!(automatic, explicit);
        assert!(automatic.contains("Alice"));
    }
}

#[test]
fn lists_and_selects_excel_sheets() {
    let dir = tempfile::tempdir().unwrap();
    let book = workbook(dir.path());
    let book = book.to_str().unwrap();

    assert_eq!(ok(&[book, "--list-sheets"]), "1\tSummary\n2\tData\n");

    let md = ok(&[book, "-s", "Data", "-f", "md"]);
    assert_eq!(
        md,
        "\
| Item    |  Qty | Price | Shipped    | Active |
| :------ | ---: | ----: | :--------- | :----- |
| Bolt    |  100 |  0.25 | 2026-01-05 | TRUE   |
| Nut     | 2500 |  0.05 | 2026-02-17 | FALSE  |
| Gear #3 |    7 |  12.5 | 2026-03-01 | TRUE   |
"
    );

    // Sheet by index, filter on a date, sort, decimals.
    let md = ok(&[
        book,
        "-s",
        "2",
        "-c",
        "Item,Price",
        "-w",
        "Shipped>=2026-02-01",
        "--sort",
        "Price:desc",
        "--decimals",
        "2",
        "-f",
        "md",
    ]);
    assert_eq!(
        md,
        "\
| Item    | Price |
| :------ | ----: |
| Gear #3 | 12.50 |
| Nut     |  0.05 |
"
    );

    let (success, _, err) = tablr(&[book, "-s", "Nope"]);
    assert!(!success);
    assert!(err.contains("Available sheets: Summary, Data"), "{err}");
}

#[test]
fn filters_sort_and_column_ranges() {
    let csv = sample_csv();
    let out = ok(&[
        &csv,
        "-c",
        "Rep,Units..Margin",
        "-w",
        "Region~^(EU|US)$",
        "-w",
        "Margin>20%",
        "--sort",
        "Units:desc",
        "-f",
        "csv",
    ]);
    assert_eq!(
        out,
        "\
Rep,Units,Revenue,Margin
Carla Díaz,300,\"$45,000.00\",41%
Ana Müller,120,\"$14,400.00\",32%
Eve Novak,80,\"$12,000.00\",38%
"
    );

    // --any, case-insensitive contains, exclusion, empty test.
    let out = ok(&[
        &csv,
        "-c",
        "Rep",
        "-w",
        "notes*=PILOT",
        "-w",
        "Margin<0",
        "--any",
        "-i",
        "-f",
        "csv",
    ]);
    assert_eq!(out, "Rep\nDan Wu\nFrank O'Neil\n");
    let out = ok(&[&csv, "-c", "Rep", "-w", "Notes=", "-f", "tsv"]);
    assert_eq!(out, "Rep\nBob Smith\nEve Novak\nHugo Lefèvre\n");

    let (success, _, err) = tablr(&[&csv, "-w", "Nope>3"]);
    assert!(!success);
    assert!(err.contains("unknown column 'Nope'"), "{err}");
}

#[test]
fn alignment_formatting_and_markdown() {
    let csv = sample_csv();
    let out = ok(&[
        &csv,
        "-c",
        "Rep,Revenue,Margin",
        "-n",
        "2",
        "--offset",
        "1",
        "-a",
        "c,Margin=l",
        "--decimals",
        "Revenue=0",
        "--row-numbers",
        "-f",
        "md",
    ]);
    // Positional 'c' hits the first column, which is the row number.
    assert_eq!(
        out,
        "\
|  #  | Rep        | Revenue | Margin |
| :-: | :--------- | ------: | :----- |
|  2  | Bob Smith  |  $2,250 | 18%    |
|  3  | Carla Díaz | $45,000 | 41%    |
"
    );

    let out = ok(&[
        &csv,
        "-c",
        "Notes",
        "-w",
        "Rep^=Frank",
        "--max-width",
        "12",
        "-f",
        "md",
    ]);
    assert!(out.contains("| Discounted … |"), "{out}");
}

#[test]
fn latex_escapes_and_acm_template() {
    let csv = sample_csv();
    let frag = ok(&[
        &csv,
        "-c",
        "Product,Notes",
        "-n",
        "1",
        "--caption",
        "A & B",
        "--label",
        "tab:x",
        "-f",
        "latex",
        "--placement",
        "float",
    ]);
    assert!(
        frag.contains("\\begin{table}[htbp]\n\\centering\n\\caption{A \\& B}\n\\label{tab:x}"),
        "{frag}"
    );
    assert!(
        frag.contains("Widget Pro & Renewal \\& upsell \\tabularnewline"),
        "{frag}"
    );
    assert!(frag.contains("\\toprule"));

    let doc = ok(&[&csv, "-f", "latex", "--standalone", "--title", "T_1"]);
    assert!(doc.contains("\\documentclass[sigconf,nonacm]{acmart}"));
    assert!(
        doc.contains("\\twocolumn[{%"),
        "two-column ACM puts the table in a spanning header"
    );
    assert!(doc.contains("T\\_1"));

    let doc = ok(&[
        &csv,
        "-f",
        "latex",
        "--standalone",
        "--template",
        "article",
        "--latex-style",
        "grid",
    ]);
    assert!(doc.contains("\\documentclass[11pt]{article}"));
    // Grid rules around every column; the fitter may wrap text columns (p{}).
    let spec = doc
        .lines()
        .find(|l| l.starts_with("\\begin{tabular}"))
        .unwrap();
    assert!(
        spec.starts_with("\\begin{tabular}{|l|") && spec.contains("|r|r|r|"),
        "{spec}"
    );
    assert_eq!(spec.matches('|').count(), 9, "{spec}");
}

fn have(bin: &str) -> bool {
    Command::new("which")
        .arg(bin)
        .output()
        .is_ok_and(|o| o.status.success())
        || Path::new("/Library/TeX/texbin").join(bin).exists()
}

#[test]
fn compiles_pdf_via_latex_and_markdown() {
    if !have("xelatex") && !have("pdflatex") && !have("lualatex") {
        eprintln!("skipping: no LaTeX engine");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let csv = sample_csv();
    let pdf = dir.path().join("t.pdf");
    let p = pdf.to_str().unwrap();
    ok(&[&csv, "--caption", "Sales", "--striped", "-o", p]);
    assert!(std::fs::read(&pdf).unwrap().starts_with(b"%PDF"));

    if have("pandoc") {
        let pdf = dir.path().join("m.pdf");
        ok(&[
            &csv,
            "--pdf-via",
            "markdown",
            "--keep-source",
            "-o",
            pdf.to_str().unwrap(),
        ]);
        assert!(std::fs::read(&pdf).unwrap().starts_with(b"%PDF"));
        assert!(dir.path().join("m.md").exists());
    }
}

fn write(dir: &Path, name: &str, body: &str) -> String {
    let p = dir.join(name);
    std::fs::write(&p, body).unwrap();
    p.to_string_lossy().into_owned()
}

#[test]
fn blank_headers_stay_blank() {
    let dir = tempfile::tempdir().unwrap();
    let csv = write(dir.path(), "b.csv", "Name,,Score\nAda,x,10\n");
    assert_eq!(
        ok(&[&csv, "-f", "csv"]),
        "Name,,Score\nAda,x,10\n",
        "no Col2 invented"
    );
    // A blank column is still addressable by position.
    assert_eq!(ok(&[&csv, "-c", "#2", "-f", "csv"]), "\"\"\nx\n");
}

#[test]
fn transpose_turns_records_into_columns() {
    let csv = sample_csv();
    let out = ok(&[
        &csv,
        "-c",
        "Rep,Units",
        "-n",
        "2",
        "--transpose",
        "-f",
        "csv",
    ]);
    assert_eq!(out, "Rep,Ana Müller,Bob Smith\nUnits,120,45\n");
}

fn wide_csv(dir: &Path) -> String {
    let mut s = String::from("Region");
    for q in 1..=16 {
        s.push_str(&format!(",Quarter {q}"));
    }
    s.push('\n');
    for r in ["North America", "Europe"] {
        s.push_str(r);
        for _ in 0..16 {
            s.push_str(",\"1,234,567\"");
        }
        s.push('\n');
    }
    write(dir, "wide.csv", &s)
}

#[test]
fn wide_tables_are_fitted_split_or_rotated() {
    let dir = tempfile::tempdir().unwrap();
    let wide = wide_csv(dir.path());

    // Auto: a standalone page shrinks the font and turns landscape.
    let (success, doc, err) = tablr(&[&wide, "-f", "latex", "--standalone"]);
    assert!(success, "{err}");
    assert!(err.contains("fit to"), "{err}");
    assert!(doc.contains("\\geometry{landscape}"), "{doc}");

    // Portrait is respected; the table is scaled instead.
    let (_, doc, _) = tablr(&[
        &wide,
        "-f",
        "latex",
        "--standalone",
        "--orientation",
        "portrait",
    ]);
    assert!(
        !doc.contains("\\geometry{landscape}") && doc.contains("adjustbox"),
        "{doc}"
    );

    // Split: parts repeat the key column and continue the table number.
    let (_, frag, err) = tablr(&[&wide, "-f", "latex", "--fit", "split", "--caption", "Q"]);
    assert!(err.contains("split into"), "{err}");
    let parts = frag.matches("\\textbf{Region}").count();
    assert!(parts >= 2, "{frag}");
    assert_eq!(frag.matches("\\caption{Q (continued)}").count(), parts - 1);
    assert_eq!(frag.matches("\\addtocounter{table}{-1}").count(), parts - 1);

    // Landscape in a fragment rotates the table itself, on its own page,
    // with graphicx (which acmart loads) rather than the rotating package.
    let frag = ok(&[&wide, "-f", "latex", "--landscape", "--caption", "R"]);
    assert!(
        frag.contains("\\begin{table*}[p]") && frag.contains("\\rotatebox{90}{\\begin{minipage}"),
        "{frag}"
    );
    assert!(!frag.contains("Requires"), "{frag}");
}

#[test]
fn fragments_paste_into_an_acmart_paper() {
    // Nothing beyond what acmart loads: no array, adjustbox, rotating,
    // longtable or xcolor[table]; symbol macros come with the fragment.
    let dir = tempfile::tempdir().unwrap();
    let csv = write(
        dir.path(),
        "t.csv",
        &format!(
            "ID,Task,Notes\n{}",
            (0..150)
                .map(|i| format!("{i},Task {i},some notes that are a little long to wrap ≥ ✓\n"))
                .collect::<String>()
        ),
    );
    let (_, frag, err) = tablr(&[&csv, "-f", "latex", "--caption", "C", "--striped"]);
    assert!(err.contains("rows continue over"), "{err}");
    for banned in [
        "arraybackslash",
        "adjustbox",
        "sidewaystable",
        "longtable",
        "Requires",
    ] {
        assert!(!frag.contains(banned), "{banned} in {frag}");
    }
    assert!(frag.starts_with("% Row stripes need"), "{frag}");
    assert!(
        frag.contains("\\providecommand{\\tablrsym}[2]{#2}"),
        "{frag}"
    );
    assert!(frag.contains("\\ifdefined\\rowcolors"), "{frag}");
    // Continued parts stay in order: placed, not floated.
    assert!(!frag.contains("\\begin{table}"), "{frag}");
    assert_eq!(
        frag.matches("\\caption{C (continued)}").count() + 1,
        frag.matches("\\begin{minipage}").count()
    );
    // Wrapped columns take their alignment inside each cell.
    assert!(
        frag.contains("p{") && frag.contains("\\raggedright some notes"),
        "{frag}"
    );

    // By default a fragment is set where it is pasted, as one \halign whose
    // rows continue in the next column and page.
    let (_, frag, err) = tablr(&[&csv, "-f", "latex"]);
    assert!(err.contains("rows continue in the next column"), "{err}");
    assert_eq!(frag.matches("\\halign").count(), 1, "{frag}");
    assert!(
        !frag.contains("\\begin{table") && !frag.contains("minipage"),
        "{frag}"
    );
    // A continuation without a caption leaves the table counter alone.
    assert!(!frag.contains("addtocounter"), "{frag}");

    // Too wide for one column: spans both, every column in one table.
    let wide = write(
        dir.path(),
        "w.csv",
        &format!(
            "{}\n{}\n",
            (0..9)
                .map(|i| format!("Heading {i}"))
                .collect::<Vec<_>>()
                .join(","),
            (0..9)
                .map(|i| format!("value number {i}"))
                .collect::<Vec<_>>()
                .join(",")
        ),
    );
    let (_, frag, err) = tablr(&[&wide, "-f", "latex", "--caption", "W"]);
    assert!(
        err.contains("spans both columns") && !err.contains("split"),
        "{err}"
    );
    assert!(frag.contains("\\begin{table*}"), "{frag}");
    assert_eq!(frag.matches("Heading 0").count(), 1, "{frag}");
    assert!(frag.contains("Heading 8"), "{frag}");
}

#[test]
fn rejects_latex_injection_in_raw_options() {
    let csv = sample_csv();
    for args in [
        ["--margin", "1cm}\\input{/etc/passwd"],
        ["--col-width", "Notes=1cm}\\input{x"],
        ["--label", "x}\\input{y"],
    ] {
        let (success, _, err) = tablr(&[&csv, "-f", "latex", args[0], args[1]]);
        assert!(!success, "{args:?} accepted");
        assert!(err.contains(args[0]), "{err}");
    }
}

#[test]
fn padding_is_configurable_and_used_when_fitting() {
    let dir = tempfile::tempdir().unwrap();
    let wide = wide_csv(dir.path());
    let (_, default_doc, default_note) = tablr(&[&wide, "-f", "latex", "--standalone"]);
    let (success, doc, note) = tablr(&[
        &wide,
        "-f",
        "latex",
        "--standalone",
        "--col-padding",
        "2pt",
        "--row-padding",
        "1.4",
    ]);
    assert!(success, "{note}");
    assert!(doc.contains("\\setlength{\\tabcolsep}{2pt}"), "{doc}");
    assert!(doc.contains("\\renewcommand{\\arraystretch}{1.4}"), "{doc}");
    assert!(!default_doc.contains("\\tabcolsep"));
    // Tighter columns leave room for a larger font than the default padding.
    assert!(default_note.contains("font footnotesize"), "{default_note}");
    assert!(!note.contains("font "), "{note}");

    let html = ok(&[
        &sample_csv(),
        "-n",
        "1",
        "-f",
        "html",
        "--col-padding",
        "0.3em",
    ]);
    assert!(html.contains("padding:0.35em 0.3em"), "{html}");

    let (success, _, err) = tablr(&[&wide, "-f", "latex", "--row-padding", "9"]);
    assert!(!success && err.contains("--row-padding"), "{err}");
}

#[test]
fn headers_rotate_only_where_they_are_the_widest_part() {
    let dir = tempfile::tempdir().unwrap();
    let mut csv = String::from("Customer");
    for q in [
        "Onboarding experience",
        "Documentation quality",
        "API stability",
        "Support response time",
        "Pricing transparency",
        "Dashboard usability",
        "Report accuracy",
        "Integration effort",
        "Performance under load",
        "Security posture",
        "Feature roadmap clarity",
        "Overall satisfaction",
    ] {
        csv.push(',');
        csv.push_str(q);
    }
    csv.push('\n');
    for c in ["Acme", "Globex", "Umbrella"] {
        csv.push_str(c);
        csv.push_str(&",4".repeat(12));
        csv.push('\n');
    }
    let path = write(dir.path(), "survey.csv", &csv);
    // Headers stay horizontal unless rotation is asked for.
    let (_, plain, _) = tablr(&[&path, "-f", "latex", "--standalone"]);
    assert!(!plain.contains("\\rotatebox"), "{plain}");
    let (success, doc, note) = tablr(&[
        &path,
        "-f",
        "latex",
        "--standalone",
        "--rotate-headers",
        "auto",
    ]);
    assert!(success, "{note}");
    assert!(note.contains("rotated headers"), "{note}");
    assert!(
        doc.contains("\\rotatebox{90}{\\textbf{Onboarding experience}}"),
        "{doc}"
    );
    // The name column's header is no wider than its values: it stays put.
    assert!(
        !doc.contains("\\rotatebox{90}{\\textbf{Customer}}"),
        "{doc}"
    );
    let (_, doc, _) = tablr(&[
        &path,
        "-f",
        "latex",
        "--standalone",
        "--rotate-headers",
        "off",
    ]);
    assert!(!doc.contains("\\rotatebox"));
}

#[test]
fn symbols_and_scripts_reach_latex_readably() {
    let dir = tempfile::tempdir().unwrap();
    let csv = write(
        dir.path(),
        "s.csv",
        "A\nx ≥ 3 ✓ α\nМосква\n北京\nשלום עולם\n😀\n",
    );
    let tex = ok(&[&csv, "-f", "latex"]);
    // Symbols: the character for XeLaTeX, a command for pdfLaTeX.
    assert!(tex.contains("\\tablrsym{≥}{\\ensuremath{\\geq}}"), "{tex}");
    assert!(
        tex.contains("\\tablrsym{✓}{\\ensuremath{\\checkmark}}"),
        "{tex}"
    );
    assert!(
        tex.contains("\\tablrsym{α}{\\ensuremath{\\alpha}}"),
        "{tex}"
    );
    assert!(tex.contains("\\tablrother{М}"), "{tex}");
    assert!(tex.contains("\\tablrcjk{北京}"), "{tex}");
    assert!(tex.contains("\\tablremoji{😀}"), "{tex}");
    // Right-to-left words laid out last to first.
    assert!(tex.contains("\\tablrrtl{עולם שלום}"), "{tex}");
}

#[test]
fn native_pdf_writer_needs_no_tex() {
    let dir = tempfile::tempdir().unwrap();
    let pdf = dir.path().join("n.pdf");
    let csv = write(dir.path(), "h.csv", "Name,Word\nAda,שלום\n");
    ok(&[
        &csv,
        "--pdf-via",
        "native",
        "--caption",
        "Native",
        "-o",
        pdf.to_str().unwrap(),
    ]);
    let bytes = std::fs::read(&pdf).unwrap();
    assert!(bytes.starts_with(b"%PDF"));
    if have("pdftotext") {
        let out = Command::new("pdftotext")
            .arg(&pdf)
            .arg("-")
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(
            text.contains("Table 1: Native") && text.contains("Ada"),
            "{text}"
        );
    }
}

#[test]
fn fit_rotate_sets_short_text_vertically_in_tall_rows() {
    let dir = tempfile::tempdir().unwrap();
    let long = "the migration of billing to the new platform needs careful review ".repeat(4);
    let mut csv = String::from("ID,Status,Owner,Description,Criteria\n");
    for i in 0..6 {
        csv.push_str(&format!("{i},In review,Carla Díaz,{long},{long}\n"));
    }
    let path = write(dir.path(), "t.csv", &csv);
    let (success, doc, note) = tablr(&[&path, "-f", "latex", "--standalone", "--fit", "rotate"]);
    assert!(success, "{note}");
    // Only rotations that make the table shorter are kept.
    assert!(note.contains("vertical text in Owner"), "{note}");
    assert!(doc.contains("\\rotatebox{-90}{Carla Díaz}"), "{doc}");
    // Numbers never turn.
    assert!(!doc.contains("\\rotatebox{-90}{0}"), "{doc}");
    // Plain auto leaves it alone while wrapping suffices.
    let (_, doc, _) = tablr(&[&path, "-f", "latex", "--standalone"]);
    assert!(!doc.contains("\\rotatebox{-90}"));
}

#[test]
fn vertical_cells_are_chosen_per_cell_with_tight_padding() {
    let dir = tempfile::tempdir().unwrap();
    let long = "the migration of billing to the new platform needs careful review ".repeat(4);
    let mut csv = String::from("ID,Owner,Description,Criteria\n");
    for i in 0..6 {
        csv.push_str(&format!("{i},Carla Díaz,{long},{long}\n"));
    }
    // A short row: its long name can't run vertically there.
    csv.push_str("9,Dr. Alexandra Featherstonehaugh-Smith,Short.,Done.\n");
    let path = write(dir.path(), "m.csv", &csv);
    let (success, doc, note) = tablr(&[&path, "-f", "latex", "--standalone", "--fit", "rotate"]);
    assert!(success, "{note}");
    assert!(note.contains("Owner (6 of 7)"), "{note}");
    assert!(doc.contains("\\rotatebox{-90}{Carla Díaz}"), "{doc}");
    assert!(!doc.contains("\\rotatebox{-90}{Dr. Alexandra"), "{doc}");
    // The vertical column takes tight padding.
    assert!(doc.contains("@{\\hspace{1.5pt}}"), "{doc}");
}

#[test]
fn headers_break_onto_lines_and_phrases_go_vertical_on_lines() {
    let dir = tempfile::tempdir().unwrap();
    let long = "the migration of billing to the new platform needs careful review ".repeat(5);
    let mut csv = String::from("ID,Current status,Description,Criteria\n");
    for i in 0..6 {
        csv.push_str(&format!("{i},Blocked by security review,{long},{long}\n"));
    }
    let path = write(dir.path(), "p.csv", &csv);
    let (success, doc, note) = tablr(&[&path, "-f", "latex", "--standalone", "--fit", "rotate"]);
    assert!(success, "{note}");
    // Never a rotated header; a long one breaks onto lines.
    assert!(!doc.contains("\\rotatebox{90}{\\textbf"), "{doc}");
    assert!(
        doc.contains("\\textbf{Current}\\\\\\textbf{status}"),
        "{doc}"
    );
    // A three-word phrase runs vertically on more than one line.
    assert!(
        doc.contains("\\rotatebox{-90}{\\begin{tabular}[b]{@{}l@{}}"),
        "{doc}"
    );
    let (_, up, _) = tablr(&[
        &path,
        "-f",
        "latex",
        "--standalone",
        "--fit",
        "rotate",
        "--vertical-text",
        "up",
    ]);
    assert!(up.contains("\\rotatebox{90}{\\begin{tabular}"), "{up}");
}

#[test]
fn fitting_a_large_text_table_stays_fast() {
    // Regression: the fitter once re-measured every cell for each layout it
    // tried, taking seconds on a few hundred rows (and freezing the page).
    let dir = tempfile::tempdir().unwrap();
    let words =
        "the migration of billing service to the new platform requires careful coordination";
    let mut csv = String::from("ID,Status,Owner,Description,Criteria\n");
    for i in 0..400 {
        csv.push_str(&format!(
            "{i},Waiting on vendor,Carla Díaz,{},{}\n",
            words.repeat(1 + i % 4),
            words.repeat(1 + i % 3)
        ));
    }
    let path = write(dir.path(), "big.csv", &csv);
    for args in [
        vec!["-f", "latex"],
        vec!["-f", "latex", "--standalone", "--fit", "rotate"],
        vec!["-f", "pdf", "--pdf-via", "native", "--fit", "rotate"],
    ] {
        let out = dir.path().join("o");
        let started = std::time::Instant::now();
        let mut a: Vec<&str> = vec![&path];
        a.extend(&args);
        a.extend(["-o", out.to_str().unwrap()]);
        ok(&a);
        // Generous for unoptimized test builds; release takes milliseconds.
        assert!(
            started.elapsed().as_secs_f64() < 8.0,
            "{args:?} took {:?}",
            started.elapsed()
        );
    }
}
