use std::cmp::Ordering;
use std::env;
use std::fs;
use std::process::ExitCode;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum NamedOrder {
    GoCmp,
    IeeeTotal,
}

impl NamedOrder {
    fn parse(text: &str) -> Result<Self, String> {
        match text {
            "go-cmp" => Ok(Self::GoCmp),
            "ieee-total" => Ok(Self::IeeeTotal),
            other => Err(format!("unknown order {other:?}")),
        }
    }

    fn from_id(id: u8) -> Result<Self, String> {
        match id {
            1 => Ok(Self::GoCmp),
            2 => Ok(Self::IeeeTotal),
            other => Err(format!("unknown corpus order id {other}")),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::GoCmp => "go-cmp",
            Self::IeeeTotal => "ieee-total",
        }
    }

    fn compare(self, a: f64, b: f64) -> Ordering {
        match self {
            Self::GoCmp => go_cmp(a, b),
            Self::IeeeTotal => a.total_cmp(&b),
        }
    }
}

fn go_cmp(a: f64, b: f64) -> Ordering {
    match (a.is_nan(), b.is_nan()) {
        (true, true) => Ordering::Equal,
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
        (false, false) => a.partial_cmp(&b).expect("non-NaN partial order"),
    }
}

#[derive(Default)]
struct Stats {
    runs: usize,
    accepted_runs: usize,
    rejected_runs: usize,
    sorted_under_expected: usize,
    accepted_store_total: usize,
    accepted_store_hits: usize,
    all_store_total: usize,
    all_store_hits: usize,
    absent_total: usize,
    absent_hits: usize,
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("sorted-consumer: {error}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<(), String> {
    let mut expected_name = None;
    let mut path = None;
    let mut force = false;
    let mut audit_adjacent = false;
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--expect" => expected_name = args.next(),
            "--force-order" => force = true,
            "--audit-adjacent" => {
                force = true;
                audit_adjacent = true;
            }
            value if value.starts_with("--") => return Err(format!("unknown flag {value}")),
            value => {
                if path.replace(value.to_owned()).is_some() {
                    return Err("multiple corpus paths supplied".into());
                }
            }
        }
    }
    let expected = NamedOrder::parse(expected_name.as_deref().ok_or("--expect is required")?)?;
    let path = path.ok_or("corpus path is required")?;
    let data = fs::read(path).map_err(|error| error.to_string())?;
    let (actual, runs) = parse_corpus(&data)?;
    if actual != expected && !force {
        return Err(format!(
            "descriptor mismatch: corpus={} consumer={}",
            actual.name(),
            expected.name()
        ));
    }

    let mut stats = Stats {
        runs: runs.len(),
        ..Stats::default()
    };
    let absent_bits = [123.5f64.to_bits(), (-456.25f64).to_bits()];
    for run in runs {
        let keys: Vec<f64> = run.into_iter().map(f64::from_bits).collect();
        let sorted = keys
            .windows(2)
            .all(|pair| expected.compare(pair[0], pair[1]) != Ordering::Greater);
        if sorted {
            stats.sorted_under_expected += 1;
        }
        if audit_adjacent && !sorted {
            stats.rejected_runs += 1;
            continue;
        }
        stats.accepted_runs += 1;
        for &key in &keys {
            let hit = keys
                .binary_search_by(|probe| expected.compare(*probe, key))
                .is_ok();
            stats.all_store_total += 1;
            stats.accepted_store_total += 1;
            if hit {
                stats.all_store_hits += 1;
                stats.accepted_store_hits += 1;
            }
        }
        for bits in absent_bits {
            let key = f64::from_bits(bits);
            let hit = keys
                .binary_search_by(|probe| expected.compare(*probe, key))
                .is_ok();
            stats.absent_total += 1;
            if hit {
                stats.absent_hits += 1;
            }
        }
    }

    println!(
        "descriptor={} expected={} force={} audit={} runs={} accepted_runs={} rejected_runs={} sorted_under_expected={} accepted_store_total={} accepted_store_hits={} all_store_total={} all_store_hits={} absent_total={} absent_hits={}",
        actual.name(),
        expected.name(),
        force,
        audit_adjacent,
        stats.runs,
        stats.accepted_runs,
        stats.rejected_runs,
        stats.sorted_under_expected,
        stats.accepted_store_total,
        stats.accepted_store_hits,
        stats.all_store_total,
        stats.all_store_hits,
        stats.absent_total,
        stats.absent_hits,
    );
    if audit_adjacent && stats.accepted_store_hits != stats.accepted_store_total {
        return Err(format!(
            "sorted handoff missed stored keys: {}/{}",
            stats.accepted_store_total - stats.accepted_store_hits,
            stats.accepted_store_total
        ));
    }
    Ok(())
}

fn parse_corpus(data: &[u8]) -> Result<(NamedOrder, Vec<Vec<u64>>), String> {
    if data.len() < 16 || &data[..4] != b"SORD" || data[4] != 1 {
        return Err("invalid corpus header".into());
    }
    let actual = NamedOrder::from_id(data[5])?;
    if data[6] != 0 || data[7] != 0 || data[12..16] != [0, 0, 0, 0] {
        return Err("nonzero reserved header bytes".into());
    }
    let count = u32::from_le_bytes(data[8..12].try_into().unwrap()) as usize;
    if count > 1_000_000 {
        return Err(format!("corpus count {count} exceeds limit"));
    }
    let mut cursor = 16usize;
    let mut runs = Vec::with_capacity(count);
    for _ in 0..count {
        let length = read_u16(data, &mut cursor)? as usize;
        if length > 1 << 20 {
            return Err(format!("run length {length} exceeds limit"));
        }
        let mut run = Vec::with_capacity(length);
        for _ in 0..length {
            let start = cursor;
            cursor = cursor.checked_add(8).ok_or("corpus offset overflow")?;
            let bytes = data.get(start..cursor).ok_or("truncated corpus word")?;
            run.push(u64::from_le_bytes(bytes.try_into().unwrap()));
        }
        runs.push(run);
    }
    if cursor != data.len() {
        return Err("trailing corpus bytes".into());
    }
    Ok((actual, runs))
}

fn read_u16(data: &[u8], cursor: &mut usize) -> Result<u16, String> {
    let start = *cursor;
    *cursor = cursor.checked_add(2).ok_or("corpus offset overflow")?;
    let bytes = data.get(start..*cursor).ok_or("truncated corpus length")?;
    Ok(u16::from_le_bytes(bytes.try_into().unwrap()))
}
