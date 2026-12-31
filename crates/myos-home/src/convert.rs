#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConvertHit {
    pub display: String,
    pub copy_value: String,
}

fn fmt_num(v: f64) -> String {
    let r = (v * 10_000.0).round() / 10_000.0;
    if r.fract().abs() < 1e-9 {
        format!("{r:.0}")
    } else {
        format!("{r:.4}").trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

fn parse_u64_any(s: &str) -> Option<u64> {
    let t = s.trim();
    if let Some(h) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        u64::from_str_radix(h, 16).ok()
    } else if let Some(b) = t.strip_prefix("0b").or_else(|| t.strip_prefix("0B")) {
        u64::from_str_radix(b, 2).ok()
    } else {
        t.parse::<u64>().ok()
    }
}

fn eval_hex_color(q: &str) -> Option<ConvertHit> {
    let h = q.strip_prefix('#')?;
    let (r, g, b) = match h.len() {
        6 => (
            u8::from_str_radix(&h[0..2], 16).ok()?,
            u8::from_str_radix(&h[2..4], 16).ok()?,
            u8::from_str_radix(&h[4..6], 16).ok()?,
        ),
        3 => {
            let d = |i: usize| u8::from_str_radix(&h[i..=i], 16).ok().map(|v| v * 17);
            (d(0)?, d(1)?, d(2)?)
        }
        _ => return None,
    };
    let rgb = format!("rgb({r}, {g}, {b})");
    Some(ConvertHit { display: rgb.clone(), copy_value: rgb })
}

fn split_to(lower: &str) -> Option<(&str, &str)> {
    for sep in [" to ", " in ", " -> ", " เป็น "] {
        if let Some((a, b)) = lower.split_once(sep) {
            return Some((a.trim(), b.trim()));
        }
    }
    None
}

fn eval_base(lower: &str) -> Option<ConvertHit> {
    if let Some(h) = lower.strip_prefix("0x")
        && !h.is_empty() && !h.contains(' ')
        && let Ok(n) = u64::from_str_radix(h, 16)
    {
        return Some(ConvertHit { display: format!("{n}  ·  0b{n:b}"), copy_value: n.to_string() });
    }
    if let Some(b) = lower.strip_prefix("0b")
        && !b.is_empty() && !b.contains(' ')
        && let Ok(n) = u64::from_str_radix(b, 2)
    {
        return Some(ConvertHit { display: format!("{n}  ·  0x{n:x}"), copy_value: n.to_string() });
    }
    let (lhs, rhs) = split_to(lower)?;
    let n = parse_u64_any(lhs)?;
    let out = match rhs {
        "hex" => format!("0x{n:x}"),
        "bin" => format!("0b{n:b}"),
        "dec" => n.to_string(),
        _ => return None,
    };
    Some(ConvertHit { display: out.clone(), copy_value: out })
}

fn eval_percent(lower: &str) -> Option<ConvertHit> {
    let (lhs, rhs) = lower.split_once(" of ").or_else(|| lower.split_once(" ของ "))?;
    let p: f64 = lhs.trim().strip_suffix('%')?.trim().parse().ok()?;
    let v: f64 = rhs.trim().parse().ok()?;
    let res = fmt_num(p / 100.0 * v);
    Some(ConvertHit { display: res.clone(), copy_value: res })
}

fn split_num_unit(s: &str) -> Option<(f64, &str)> {
    let idx = s.find(|c: char| !c.is_ascii_digit() && c != '.' && c != '-')?;
    let val: f64 = s[..idx].trim().parse().ok()?;
    let unit = s[idx..].trim();
    if unit.is_empty() { None } else { Some((val, unit)) }
}

fn factor(u: &str) -> Option<(u8, f64, &'static str)> {
    match u {
        "mm" => Some((1, 0.001, "mm")), "cm" => Some((1, 0.01, "cm")),
        "m" => Some((1, 1.0, "m")), "km" => Some((1, 1000.0, "km")),
        "in" | "inch" => Some((1, 0.0254, "in")), "ft" => Some((1, 0.3048, "ft")),
        "yd" => Some((1, 0.9144, "yd")), "mi" => Some((1, 1609.344, "mi")),
        "g" => Some((2, 1.0, "g")), "kg" => Some((2, 1000.0, "kg")),
        "oz" => Some((2, 28.349_523_125, "oz")), "lb" | "lbs" => Some((2, 453.592_37, "lb")),
        "b" => Some((3, 1.0, "B")), "kb" => Some((3, 1024.0, "KB")),
        "mb" => Some((3, 1_048_576.0, "MB")), "gb" => Some((3, 1_073_741_824.0, "GB")),
        "tb" => Some((3, 1_099_511_627_776.0, "TB")),
        _ => None,
    }
}

fn eval_units(lower: &str) -> Option<ConvertHit> {
    let (lhs, rhs) = split_to(lower)?;
    let (val, from) = split_num_unit(lhs)?;
    if from == rhs {
        return None;
    }
    let temp = match (from, rhs) {
        ("c" | "°c", "f" | "°f") => Some((val * 9.0 / 5.0 + 32.0, "°F")),
        ("f" | "°f", "c" | "°c") => Some(((val - 32.0) * 5.0 / 9.0, "°C")),
        ("c" | "°c", "k") => Some((val + 273.15, "K")),
        ("k", "c" | "°c") => Some((val - 273.15, "°C")),
        _ => None,
    };
    if let Some((out, label)) = temp {
        let num = fmt_num(out);
        return Some(ConvertHit { display: format!("{num} {label}"), copy_value: num });
    }
    let (g1, f1, _) = factor(from)?;
    let (g2, f2, label) = factor(rhs)?;
    if g1 != g2 {
        return None;
    }
    let num = fmt_num(val * f1 / f2);
    Some(ConvertHit { display: format!("{num} {label}"), copy_value: num })
}

pub fn eval_convert(raw: &str) -> Option<ConvertHit> {
    let q = raw.trim();
    if q.len() < 2 {
        return None;
    }
    if let Some(hit) = eval_hex_color(q) {
        return Some(hit);
    }
    let lower = q.to_lowercase();
    eval_base(&lower).or_else(|| eval_percent(&lower)).or_else(|| eval_units(&lower))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_units_bases_percent_and_color() {
        assert_eq!(eval_convert("#6366f1").map(|h| h.copy_value), Some("rgb(99, 102, 241)".into()));
        assert_eq!(eval_convert("0xff").map(|h| h.copy_value), Some("255".into()));
        assert_eq!(eval_convert("255 to hex").map(|h| h.copy_value), Some("0xff".into()));
        assert_eq!(eval_convert("15% of 2400").map(|h| h.copy_value), Some("360".into()));
        assert_eq!(eval_convert("32c to f").map(|h| h.copy_value), Some("89.6".into()));
        assert_eq!(eval_convert("2.5gb to mb").map(|h| h.copy_value), Some("2560".into()));
    }
}
