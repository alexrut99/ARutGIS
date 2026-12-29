//! Well logs in the Canadian Well Logging Society's Log ASCII Standard (LAS 1.2 and 2.0): text
//! that shares its extension with LiDAR point clouds. A file becomes a table with a row for each
//! depth: the well, the depth in metres and a column for each curve (gamma ray, resistivity, …).

use crate::loss::{LossCode, Note, Notes};
use crate::{DataError, Dataset, Field, FieldType, GeometryType, ReadReport, Result, Value};

/// The most curves read, and the most rows.
const MAX_CURVES: usize = 500;
const MAX_ROWS: usize = 5_000_000;
const FOOT: f64 = 0.3048;

/// Whether bytes are a well log rather than a point cloud: text whose first line that isn't
/// empty or a comment opens a section (`~Version …`).
pub fn looks_like_well_log(bytes: &[u8]) -> bool {
    let head = bytes.get(..4096).unwrap_or(bytes);
    let head = head.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(head);
    head.split(|b| matches!(b, b'\n' | b'\r'))
        .map(<[u8]>::trim_ascii)
        .find(|l| !l.is_empty() && !l.starts_with(b"#"))
        .is_some_and(|l| l.starts_with(b"~") && l.get(1).is_some_and(u8::is_ascii_alphabetic))
}

/// Whether the file at `path` is a well log ([`looks_like_well_log`]).
pub fn is_well_log_path(path: &std::path::Path) -> bool {
    use std::io::Read;
    let named = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("las"));
    let mut head = Vec::new();
    named && crate::provenance::open(path).is_ok_and(|f| f.take(4096).read_to_end(&mut head).is_ok()) && looks_like_well_log(&head)
}

/// A header line, `MNEM.UNIT  DATA : DESCRIPTION`: its mnemonic, unit and data. The last colon
/// is the one that parts them.
fn header(line: &str) -> Option<(&str, &str, &str)> {
    let (name, rest) = line.split_once('.')?;
    let rest = rest.rsplit_once(':').map_or(rest, |(data, _)| data);
    let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
    let (unit, data) = rest.split_at(end);
    Some((name.trim(), unit.trim(), data.trim())).filter(|(n, ..)| !n.is_empty())
}

/// What a header gives as a well's name, where it names one: loggers write `N/A` for none.
fn named(v: &str) -> Option<String> {
    let none = ["", "N/A", "NA", "NONE", "UNKNOWN", "-"].iter().any(|n| v.eq_ignore_ascii_case(n));
    (!none).then(|| v.to_string())
}

/// The text of a log: UTF-8, else Thai Windows-874, which takes any byte.
fn text(bytes: &[u8]) -> std::borrow::Cow<'_, str> {
    match std::str::from_utf8(bytes) {
        Ok(t) => t.trim_start_matches('\u{feff}').into(),
        Err(_) => encoding_rs::WINDOWS_874.decode_without_bom_handling(bytes).0,
    }
}

/// Reads a log as a table named `name`, with `WELL`, `DEPTH_M` and its curves.
pub fn read_bytes(bytes: &[u8], name: &str) -> Result<(Dataset, ReadReport)> {
    let text = text(bytes);
    let bad = |what: String| DataError::Format(format!("not a readable well log ({what})"));
    let (mut section, mut wrapped, mut null, mut delimiter) = (' ', false, None::<f64>, None::<char>);
    // LAS 1.2 writes a well's name after the colon, where 2.0 has the description.
    let mut swapped = false;
    let (mut well, mut uwi) = (None::<String>, None::<String>);
    let mut curves: Vec<(String, String)> = Vec::new();
    let mut undescribed: Vec<String> = Vec::new();
    let mut rows: Vec<Vec<f64>> = Vec::new();
    let mut held: Vec<f64> = Vec::new();
    let (mut unread, mut longer, mut garbled) = (0usize, 0usize, 0usize);
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(title) = line.strip_prefix('~') {
            // One log's data ends where another section starts: LAS 3 can hold several.
            if section == 'A' {
                break;
            }
            section = title.chars().next().unwrap_or(' ').to_ascii_uppercase();
            if section == 'A' && curves.is_empty() {
                return Err(bad("it names no curves before its data".into()));
            }
            // Its line can name the columns. Where that is more than the header describes, the
            // ones after those are columns too.
            if section == 'A' {
                let names: Vec<&str> = title[1..].split_whitespace().collect();
                let depth = names.first().is_some_and(|n| n.to_ascii_uppercase().starts_with("DEP"));
                if depth && names.len() <= MAX_CURVES {
                    let more = names.iter().skip(curves.len()).map(|n| ((*n).to_string(), String::new()));
                    let more: Vec<_> = more.collect();
                    undescribed.extend(more.iter().map(|(n, _)| n.clone()));
                    curves.extend(more);
                }
            }
            continue;
        }
        match section {
            'V' => match header(line) {
                Some((n, _, v)) if n.eq_ignore_ascii_case("VERS") => swapped = v.parse::<f64>().is_ok_and(|v| v < 2.0),
                Some((n, _, v)) if n.eq_ignore_ascii_case("WRAP") => wrapped = v.to_ascii_uppercase().starts_with('Y'),
                Some((n, _, v)) if n.eq_ignore_ascii_case("DLM") => {
                    delimiter = match v.to_ascii_uppercase().as_str() {
                        "COMMA" => Some(','),
                        "TAB" => Some('\t'),
                        _ => None,
                    }
                }
                _ => {}
            },
            'W' => match header(line).map(|(n, unit, v)| {
                let named = ["WELL", "UWI", "API"].iter().any(|k| n.eq_ignore_ascii_case(k));
                (n, unit, line.rsplit_once(':').filter(|_| swapped && named).map_or(v, |(_, after)| after.trim()))
            }) {
                Some((n, _, v)) if n.eq_ignore_ascii_case("NULL") => null = v.parse().ok(),
                Some((n, _, v)) if n.eq_ignore_ascii_case("WELL") => well = named(v),
                Some((n, _, v)) if n.eq_ignore_ascii_case("UWI") || n.eq_ignore_ascii_case("API") => uwi = uwi.or_else(|| named(v)),
                _ => {}
            },
            'C' => {
                if let Some((n, unit, _)) = header(line) {
                    if curves.len() > MAX_CURVES {
                        return Err(bad(format!("more than {MAX_CURVES} curves")));
                    }
                    curves.push((n.into(), unit.into()));
                }
            }
            'A' => {
                let number = |t: &str| t.trim().parse::<f64>().ok().filter(|v| v.is_finite()).unwrap_or(f64::NAN);
                let from = held.len();
                match delimiter {
                    Some(d) => held.extend(line.split(d).map(number)),
                    None => held.extend(line.split_whitespace().map(number)),
                }
                if wrapped {
                    // A depth has a line of its own, and its values follow on as many as they need.
                    if held.len() < curves.len() {
                        continue;
                    }
                } else {
                    debug_assert_eq!(from, 0, "each line is a row");
                }
                // Values past the last curve belong to none; those before are the curves' own.
                if !wrapped && held.len() > curves.len() {
                    held.truncate(curves.len());
                    longer += 1;
                }
                garbled += held.iter().skip(1).filter(|v| v.is_nan()).count();
                if held.len() == curves.len() && held.first().is_some_and(|d| d.is_finite()) {
                    if rows.len() >= MAX_ROWS {
                        return Err(bad(format!("more than {MAX_ROWS} depths")));
                    }
                    rows.push(std::mem::take(&mut held));
                } else {
                    unread += 1;
                    held.clear();
                }
            }
            _ => {}
        }
    }
    unread += usize::from(!held.is_empty());
    let Some(((_, depth_unit), logged)) = curves.split_first() else { return Err(bad("it has no curves".into())) };
    if rows.is_empty() {
        return Err(bad(format!("no row of its data holds a depth and its {} curves", logged.len())));
    }
    let mut messages = Notes::default();
    let to_metres = match depth_unit.to_ascii_uppercase().as_str() {
        "M" | "METER" | "METERS" | "METRE" | "METRES" => 1.0,
        "F" | "FT" | "FEET" | "FOOT" => {
            messages.push("its depths are in feet: read as metres in DEPTH_M");
            FOOT
        }
        other => {
            messages.push(format!("its depths are in '{other}', which is neither metres nor feet: taken for metres"));
            1.0
        }
    };
    if unread > 0 {
        messages.push(Note::loss(
            LossCode::DroppedFeature,
            format!("{unread} row(s) of the log don't hold a depth and a value for each curve: left out"),
        ));
    }
    if garbled > 0 {
        messages.push(Note::loss(LossCode::DroppedValue, format!("{garbled} value(s) of the log aren't numbers: left empty")));
    }
    if longer > 0 {
        messages.push(Note::loss(
            LossCode::DroppedExtraAttributes,
            format!("{longer} row(s) of the log hold more values than it has curves: the values after the last curve are left out"),
        ));
    }
    if !undescribed.is_empty() {
        messages.push(format!("its header doesn't describe {}: named as over its data", undescribed.join(", ")));
    }
    if well.is_none() && uwi.is_none() {
        messages.push(format!("it doesn't name its well: '{name}', its file's name, is taken"));
    }
    let mut fields = vec![Field::new("WELL", FieldType::Text), Field::new("DEPTH_M", FieldType::Double)];
    for (n, _) in logged {
        let mut field = n.clone();
        let mut k = 1;
        while fields.iter().any(|f| f.name.eq_ignore_ascii_case(&field)) {
            k += 1;
            field = format!("{n}_{k}");
        }
        fields.push(Field::new(field, FieldType::Double));
    }
    let id = well.or(uwi).unwrap_or_else(|| name.to_string());
    let mut out = Dataset::new(name.to_string(), GeometryType::None, fields);
    // The value the header gives for "none", and the usual one where it gives none.
    let none = null.unwrap_or(-999.25);
    for row in rows {
        let mut attrs = vec![Value::Text(id.clone())];
        for (k, v) in row.into_iter().enumerate() {
            attrs.push(match k {
                0 => Value::Float(v * to_metres),
                _ if v.is_nan() || (v - none).abs() < 1e-6 => Value::Null,
                _ => Value::Float(v),
            });
        }
        out.push_next(None, attrs);
    }
    Ok((out, ReadReport { skipped: unread, messages, ..ReadReport::default() }))
}

/// Whether a table is laid out as [`read_bytes`] lays out a log.
pub fn is_log_table(t: &Dataset) -> bool {
    t.geometry_type == GeometryType::None && ["WELL", "DEPTH_M"].iter().enumerate().all(|(i, n)| t.field_index(n) == Some(i))
}

/// The usual name of a curve that loggers name differently: the normal resistivities.
fn usual(name: &str) -> &str {
    match name.to_ascii_uppercase().as_str() {
        "SN" | "SHN" => "SHN",
        "LN" | "LONG" => "LONG",
        _ => name,
    }
}

/// Several wells' logs as one table named `name`, with a column for each curve any of them has.
/// Where a probe lost its signal its readings are empty: a Robertson probe then sends a self
/// potential of −1000 or a temperature of −9.919, and any may send 0 for every other curve.
/// How many such depths there were.
pub fn join(logs: &[&Dataset], name: &str) -> (Dataset, usize) {
    let mut fields = vec![Field::new("WELL", FieldType::Text), Field::new("DEPTH_M", FieldType::Double)];
    let mut places: Vec<Vec<usize>> = Vec::new();
    for log in logs {
        let mut to = Vec::new();
        for f in log.fields.iter().skip(2) {
            let n = usual(&f.name);
            // A log with both names keeps both.
            let n = if n != f.name && log.field_index(n).is_some() { f.name.as_str() } else { n };
            let at = fields.iter().position(|x| x.name.eq_ignore_ascii_case(n)).unwrap_or_else(|| {
                fields.push(Field::new(n, f.ty));
                fields.len() - 1
            });
            to.push(at);
        }
        places.push(to);
    }
    let width = fields.len();
    let mut out = Dataset::new(name.to_string(), GeometryType::None, fields);
    let mut lost = 0;
    for (log, to) in logs.iter().zip(&places) {
        let named = |n: &str| log.fields.iter().position(|f| f.name.eq_ignore_ascii_case(n));
        let (sp, temp) = (named("SP"), named("TEMP"));
        let measured: Vec<usize> = (2..log.fields.len())
            .filter(|i| Some(*i) != sp && Some(*i) != temp && !log.fields[*i].name.eq_ignore_ascii_case("TIME"))
            .collect();
        for row in 0..log.features.len() {
            let n = |f: usize| log.value(row, f).as_f64();
            let is = |f: Option<usize>, v: f64| f.and_then(n).is_some_and(|x| (x - v).abs() < 1e-6);
            let none = measured.len() > 1 && measured.iter().all(|f| n(*f) == Some(0.0));
            let mut attrs = vec![Value::Null; width];
            for (i, slot) in attrs.iter_mut().enumerate().take(2) {
                *slot = log.value(row, i).into();
            }
            if none || is(sp, -1000.0) || is(temp, -9.919) {
                lost += 1;
            } else {
                for (i, at) in to.iter().enumerate() {
                    attrs[*at] = log.value(row, i + 2).into();
                }
            }
            out.push_next(None, attrs);
        }
    }
    (out, lost)
}

/// How far apart, in metres, two readings of a curve lie before there is a gap in the log between
/// them: five times its usual step, and at least a metre. A digitized curve has its own, uneven
/// depths, so an empty cell on another curve's row is no gap.
pub fn gap_over(depths: impl IntoIterator<Item = f64>) -> f64 {
    let mut depths: Vec<f64> = depths.into_iter().collect();
    depths.sort_by(f64::total_cmp);
    let mut steps: Vec<f64> = depths.windows(2).filter_map(|w| Some(w.get(1)? - w.first()?)).filter(|d| *d > 0.0).collect();
    steps.sort_by(f64::total_cmp);
    steps.get(steps.len() / 2).map_or(1.0, |s| (s * 5.0).max(1.0))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_gap_is_told_by_the_curves_own_step() {
        assert_eq!(super::gap_over([0.0, 0.1, 0.2, 9.0]), 1.0);
        assert_eq!(super::gap_over([30.0, 2.0, 2.0, 1.0, 0.0]), 5.0);
        assert_eq!(super::gap_over([4.0]), 1.0);
    }

    use super::*;

    const LOG: &str = "~Version Information\n VERS.   2.0 : CWLS\n WRAP.   NO  :\n~Well\n STRT.M  10.0 :\n NULL.   -999.25 :\n WELL.   BK-03 : WELL name\n~Curve\n DEPT.M  : depth\n GR .GAPI : gamma\n GR .GAPI : again\n~A  DEPTH GR GR\n 10.0 55.5 1\n# a comment\n 10.5 -999.25 2\n 11.0 60\n";

    fn n(ds: &Dataset, r: usize, f: &str) -> Option<f64> {
        ds.value(r, ds.field_index(f).unwrap()).as_f64()
    }

    #[test]
    fn a_log_is_a_table_of_depths_and_curves() {
        assert!(looks_like_well_log(LOG.as_bytes()) && looks_like_well_log(b"\n# made by\r\n~V"));
        assert!(!looks_like_well_log(b"LASF\0\0") && !looks_like_well_log(b"~ 1 2") && !looks_like_well_log(b""));
        let (ds, report) = read_bytes(LOG.as_bytes(), "log").unwrap();
        assert_eq!(ds.fields.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["WELL", "DEPTH_M", "GR", "GR_2"]);
        assert_eq!(ds.value(0, 0).to_string(), "BK-03");
        assert_eq!((n(&ds, 0, "GR"), n(&ds, 1, "GR"), n(&ds, 1, "GR_2")), (Some(55.5), None, Some(2.0)));
        let older = LOG.replace("2.0 : CWLS", "1.2 : CWLS").replace("BK-03 : WELL name", "WELL : BK-03");
        assert_eq!(read_bytes(older.as_bytes(), "log").unwrap().0.value(0, 0).to_string(), "BK-03");
        // The short row is left out, and said.
        assert_eq!((ds.features.len(), report.skipped), (2, 1));
        assert!(report.messages.iter().any(|m| m.text.contains("1 row(s) of the log")));
    }

    #[test]
    fn wrapped_rows_feet_and_a_log_with_no_well_name_are_read() {
        let log = "~V\nWRAP. YES:\n~W\nNULL. -1:\nWELL. : none given\n~C\nDEPT.FT :\nA.: \nB.OHMM :\n~A\n100\n1 2\n101\n-1\n4\n";
        let (ds, report) = read_bytes(log.as_bytes(), "well 7").unwrap();
        assert_eq!(ds.features.len(), 2);
        assert!((n(&ds, 0, "DEPTH_M").unwrap() - 30.48).abs() < 1e-9);
        assert_eq!((ds.value(0, 0).to_string().as_str(), n(&ds, 1, "A"), n(&ds, 1, "B")), ("well 7", None, Some(4.0)));
        assert!(report.messages.iter().any(|m| m.text.contains("feet")));
        for (bad, why) in [("~V\n~A\n1 2\n", "names no curves"), ("~C\nD.M:\nA.:\n~A\n", "no row"), ("~V\n", "no curves")] {
            let e = read_bytes(bad.as_bytes(), "x").unwrap_err().to_string();
            assert!(e.contains(why), "{e}");
        }
    }

    /// As logs from the field come: no well name, a curve only the data's own line names, and rows
    /// that go on past the curves.
    #[test]
    fn a_log_whose_header_is_short_of_its_data_is_read() {
        let log = "~V\nVERS.\t2\t:\n~W\nNULL.\t-999.25\t:\nWELL.\tN/A\t:WELL\n~C\nDEPT.M\t\t:DEPTH\nSN.Ohm-M\t\t\":16 Inch\"\n~ADEPTH   SN\tLONG\n0.2 .9\t6\n0.3 8.9. 5\n0.4 1 7 35.7\n0.6 2\n";
        let (ds, report) = read_bytes(log.as_bytes(), "Wat 50 m").unwrap();
        assert_eq!(ds.fields.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["WELL", "DEPTH_M", "SN", "LONG"]);
        assert_eq!((ds.features.len(), ds.value(0, 0).to_string().as_str(), n(&ds, 2, "LONG")), (3, "Wat 50 m", Some(7.0)));
        for said in [
            "1 value(s) of the log aren't",
            "1 row(s) of the log don't",
            "1 row(s) of the log hold more",
            "doesn't describe LONG",
            "doesn't name its well",
        ] {
            assert!(report.messages.iter().any(|m| m.text.contains(said)), "{said}");
        }
    }

    #[test]
    fn logs_of_several_wells_are_one_table() {
        let one = "~W\nWELL. A:\n~C\nDEPTH.M:\nSHN.OHMM:\nNGAM.API:\nSP.mV:\nTEMP.DEGC:\n~A\n3 0 0 -1000 30\n2 0 0 12 30\n1 5 60 12 30\n";
        let two = "~W\nWELL. B:\n~C\nDEPT.M:\nNGAM.CPS:\nSN.Ohm-M:\n~A\n1 70 0\n";
        let logs = [one, two].map(|t| read_bytes(t.as_bytes(), "x").unwrap().0);
        assert!(logs.iter().all(is_log_table));
        let (ds, lost) = join(&logs.iter().collect::<Vec<_>>(), "Well logs");
        assert_eq!(ds.fields.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["WELL", "DEPTH_M", "SHN", "NGAM", "SP", "TEMP"]);
        // Both lost depths stay as depths without readings; one curve at 0 alone is a reading.
        assert_eq!((ds.features.len(), lost), (4, 2));
        assert_eq!((n(&ds, 0, "DEPTH_M"), n(&ds, 0, "SP"), n(&ds, 1, "TEMP"), n(&ds, 2, "SHN")), (Some(3.0), None, None, Some(5.0)));
        assert_eq!((ds.value(3, 0).to_string().as_str(), n(&ds, 3, "SHN"), n(&ds, 3, "NGAM")), ("B", Some(0.0), Some(70.0)));
    }
}
