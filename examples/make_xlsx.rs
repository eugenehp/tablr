//! Writes examples/sales.xlsx (two sheets, real dates and numbers) for trying
//! the Excel path: `cargo run --example make_xlsx`.
use rust_xlsxwriter::{ExcelDateTime, Format, Workbook};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let csv = std::fs::read_to_string("examples/sales.csv")?;
    let mut rdr = csv::Reader::from_reader(csv.as_bytes());
    let mut wb = Workbook::new();
    let money = Format::new().set_num_format("$#,##0.00");
    let pct = Format::new().set_num_format("0%");
    let date = Format::new().set_num_format("yyyy-mm-dd");

    let ws = wb.add_worksheet().set_name("Sales")?;
    for (c, h) in rdr.headers()?.iter().enumerate() {
        ws.write_string(0, c as u16, h)?;
    }
    for (r, rec) in rdr.records().enumerate() {
        let rec = rec?;
        let r = r as u32 + 1;
        let num = |s: &str| {
            s.replace(['$', ',', '%', '(', ')'], "")
                .parse::<f64>()
                .unwrap_or(0.0)
        };
        ws.write_string(r, 0, &rec[0])?;
        ws.write_string(r, 1, &rec[1])?;
        ws.write_string(r, 2, &rec[2])?;
        ws.write_number(r, 3, num(&rec[3]))?;
        ws.write_number_with_format(r, 4, num(&rec[4]), &money)?;
        let sign = if rec[5].starts_with('(') { -1.0 } else { 1.0 };
        ws.write_number_with_format(r, 5, sign * num(&rec[5]) / 100.0, &pct)?;
        let d: Vec<u16> = rec[6].split('-').map(|p| p.parse().unwrap()).collect();
        ws.write_datetime_with_format(
            r,
            6,
            &ExcelDateTime::from_ymd(d[0], d[1] as u8, d[2] as u8)?,
            &date,
        )?;
        ws.write_string(r, 7, &rec[7])?;
    }

    let ws = wb.add_worksheet().set_name("Targets")?;
    for (c, h) in ["Region", "Target"].iter().enumerate() {
        ws.write_string(0, c as u16, *h)?;
    }
    for (r, (region, t)) in [("EU", 30000.0), ("US", 50000.0), ("APAC", 20000.0)]
        .iter()
        .enumerate()
    {
        ws.write_string(r as u32 + 1, 0, *region)?;
        ws.write_number_with_format(r as u32 + 1, 1, *t, &money)?;
    }
    wb.save("examples/sales.xlsx")?;
    println!("wrote examples/sales.xlsx");
    Ok(())
}
