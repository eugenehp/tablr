mod server;

use anyhow::{Context, Result, bail};
use clap::Parser;
use std::io::Write;
use tablr::app::{Cli, Format, column_info, convert, load_table, output_format, validate};
use tablr::reader;
use tablr::render::{self, Align, View};
use tablr::table::Table;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let result = if args.get(1).map(String::as_str) == Some("serve") {
        server::run(&args[2..])
    } else {
        run(Cli::parse())
    };
    if let Err(e) = result {
        eprintln!("tablr: {e:#}");
        std::process::exit(1);
    }
}

fn run(cli: Cli) -> Result<()> {
    if cli.list_sheets {
        for (i, name) in reader::list_sheets(&cli.input)?.iter().enumerate() {
            println!("{}\t{name}", i + 1);
        }
        return Ok(());
    }
    validate(&cli)?;
    let table = load_table(&cli)?;
    if cli.info {
        print_info(&table);
        return Ok(());
    }
    let format = output_format(&cli);
    if format == Format::Pdf && cli.output.is_none() {
        bail!("PDF output needs a file: use -o table.pdf");
    }

    let out = convert(&cli, table)?;
    if let Some(note) = &out.fit_note {
        eprintln!("tablr: {note}");
    }
    match &cli.output {
        Some(p) => {
            std::fs::write(p, &out.bytes).with_context(|| format!("writing {}", p.display()))?;
            if let Some((src, ext)) = out.source.filter(|_| cli.keep_source) {
                let path = p.with_extension(ext);
                std::fs::write(&path, src)?;
                eprintln!("tablr: wrote {}", path.display());
            }
            if let Some(engine) = out.engine {
                eprintln!("tablr: wrote {} ({engine:?})", p.display());
            }
        }
        None => std::io::stdout().write_all(&out.bytes)?,
    }
    Ok(())
}

fn print_info(table: &Table) {
    println!("{} rows x {} columns\n", table.rows.len(), table.ncols());
    let rows = column_info(table)
        .into_iter()
        .enumerate()
        .map(|(i, c)| {
            vec![
                (i + 1).to_string(),
                c.name,
                c.kind.into(),
                c.filled.to_string(),
                c.example,
            ]
        })
        .collect();
    let view = View {
        headers: ["#", "Column", "Type", "Non-empty", "Example"]
            .map(String::from)
            .to_vec(),
        rows,
        aligns: vec![
            Align::Right,
            Align::Left,
            Align::Left,
            Align::Right,
            Align::Left,
        ],
        widths: vec![None; 5],
        rotate: vec![false; 5],
        rotate_cells: Vec::new(),
        header_lines: Vec::new(),
    };
    print!("{}", render::text(&view, false));
}
