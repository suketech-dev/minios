use std::sync::{Mutex, OnceLock};
use std::time::Instant;

static FRECENCY: OnceLock<Mutex<Vec<(String, u32, Instant)>>> = OnceLock::new();

pub fn score(query: &str, target: &str) -> Option<i32> {
    let q: Vec<char> = query.trim().to_lowercase().chars().collect();
    if q.is_empty() {
        return None;
    }
    let t: Vec<char> = target.to_lowercase().chars().collect();
    let mut qi = 0usize;
    let mut pts = 0i32;
    let mut prev: Option<usize> = None;

    for (i, &ch) in t.iter().enumerate() {
        if ch == q[qi] {
            pts += 10;
            if i == 0 {
                pts += 25;
            } else if matches!(t[i - 1], ' ' | '-' | '_' | '/' | '.' | ':') {
                pts += 20;
            }
            if prev == Some(i.saturating_sub(1)) {
                pts += 16;
            }
            prev = Some(i);
            qi += 1;
            if qi == q.len() {
                break;
            }
        }
    }
    if qi < q.len() {
        return None;
    }
    if t == q {
        pts += 120;
    } else if t.starts_with(&q) {
        pts += 80;
    }
    pts -= i32::try_from(t.len().min(60)).unwrap_or(60);
    Some(pts)
}

pub fn record_use(key: &str) {
    let k = key.trim();
    if k.is_empty() {
        return;
    }
    let lock = FRECENCY.get_or_init(|| Mutex::new(Vec::new()));
    let Ok(mut list) = lock.lock() else { return; };
    let now = Instant::now();
    if let Some(entry) = list.iter_mut().find(|(name, _, _)| name == k) {
        entry.1 = entry.1.saturating_add(1);
        entry.2 = now;
    } else {
        list.push((k.to_string(), 1, now));
    }
    list.sort_by_key(|a| std::cmp::Reverse(a.2));
    list.truncate(50);
}

pub fn frecency_bonus(key: &str) -> i32 {
    let Some(lock) = FRECENCY.get() else { return 0; };
    let Ok(list) = lock.lock() else { return 0; };
    let Some((_, count, ts)) = list.iter().find(|(name, _, _)| name == key) else {
        return 0;
    };
    let freq = i32::try_from(count.saturating_mul(12).min(60)).unwrap_or(60);
    let mins = ts.elapsed().as_secs() / 60;
    let rec = i32::try_from(30u64.saturating_sub(mins)).unwrap_or(0);
    freq + rec
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scores_prefix_and_subsequence() {
        let p = score("fire", "Firefox").unwrap_or(-999);
        let s = score("frfx", "Firefox").unwrap_or(-999);
        assert!(p > s);
        assert!(s > -100);
        assert!(score("xyz", "Firefox").is_none());
    }

    #[test]
    fn tracks_frecency_in_ram() {
        record_use("TestApp_Frecency");
        assert!(frecency_bonus("TestApp_Frecency") > 0);
    }
}
