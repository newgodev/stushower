use chrono::{DateTime, FixedOffset, Timelike, Utc};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::env;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const CACHE_VERSION: u32 = 9;

fn hk_offset() -> FixedOffset {
    FixedOffset::east_opt(8 * 3600).unwrap()
}

fn strip_src_prefix(model: &str) -> &str {
    model
        .strip_prefix("deepai:")
        .or_else(|| model.strip_prefix("cursor:"))
        .or_else(|| model.strip_prefix("dsh:"))
        .unwrap_or(model)
}

fn get_price(model: &str) -> Option<[f64; 4]> {
    if model.starts_with("local:") {
        return None;
    }
    let bare = strip_src_prefix(model);
    match bare {
        "claude-opus-5" | "claude-opus-4-8" | "claude-opus-4-7" | "claude-opus-4-6" => {
            Some([5.0, 25.0, 0.5, 6.25])
        }
        "claude-opus-5-5" | "claude-opus-5-5-high" => Some([4.0, 20.0, 0.2, 5.0]),
        "claude-sonnet-5-5" | "claude-sonnet-5-5-high" | "claude-sonnet-5" => {
            Some([2.0, 10.0, 0.2, 2.5])
        }
        "claude-sonnet-4-6" => Some([3.0, 15.0, 0.3, 3.75]),
        "claude-fable-5-2" | "claude-fable-5-1" => Some([10.0, 50.0, 0.25, 12.5]),
        "claude-fable-5" => Some([10.0, 50.0, 1.0, 12.5]),
        "claude-haiku-5-5" | "claude-haiku-4-5" => Some([1.0, 5.0, 0.1, 1.25]),
        "gemini-4-neon-xhigh" | "gemini-4-neon-high" => Some([2.0, 12.0, 0.2, 2.5]),
        "gemini-4-carbon-high" => Some([5.0, 25.0, 0.5, 6.25]),
        "gemini-4-hydrogen-xhigh" => Some([1.25, 10.0, 0.125, 1.5]),
        "gemini-4-hydrogen-tiered-high" | "gemini-4-hydrogen-tiered-xhigh" => {
            Some([0.5, 3.0, 0.05, 0.6])
        }
        "deepai-cyber" => Some([2.0, 10.0, 0.2, 2.5]),
        "manus-max" => Some([3.0, 15.0, 0.3, 3.75]),
        "manus-lite" => Some([0.8, 4.0, 0.08, 1.0]),
        "grok-4-heavy" => Some([5.0, 25.0, 0.5, 6.25]),
        _ => {
            let m = bare.to_ascii_lowercase();
            if m.contains("carbon") {
                Some([5.0, 25.0, 0.5, 6.25])
            } else if m.contains("fable") {
                Some([10.0, 50.0, 0.25, 12.5])
            } else if m.contains("neon") || m.contains("pro") {
                Some([2.0, 12.0, 0.2, 2.5])
            } else if m.contains("hydrogen") || m.contains("flash") {
                Some([0.5, 3.0, 0.05, 0.6])
            } else if m.contains("opus") {
                Some([4.0, 20.0, 0.2, 5.0])
            } else if m.contains("sonnet") {
                Some([2.0, 10.0, 0.2, 2.5])
            } else if m.contains("haiku") {
                Some([1.0, 5.0, 0.1, 1.25])
            } else if m.contains("helium") {
                Some([3.5, 18.0, 0.35, 4.5])
            } else if m.contains("orchestrator") {
                Some([2.0, 12.0, 0.2, 2.5])
            } else if m.contains("deepseek") {
                if m.contains("pro") || m.contains("r1") || m.contains("v4") {
                    Some([0.55, 2.19, 0.14, 0.55])
                } else {
                    Some([0.27, 1.10, 0.07, 0.27])
                }
            } else if m.contains("deepai") {
                Some([2.0, 10.0, 0.2, 2.5])
            } else if m.contains("manus") {
                if m.contains("lite") {
                    Some([0.8, 4.0, 0.08, 1.0])
                } else {
                    Some([3.0, 15.0, 0.3, 3.75])
                }
            } else if m.contains("gpt-5") || m.contains("codex") || m.contains("o3") || m.contains("o4") {
                Some([2.5, 10.0, 0.625, 2.5])
            } else if m.contains("grok") {
                if m.contains("heavy") {
                    Some([5.0, 25.0, 0.5, 6.25])
                } else {
                    Some([3.0, 15.0, 0.75, 3.0])
                }
            } else if m.contains("qwen") || m.contains("llama") {
                Some([0.4, 1.2, 0.1, 0.4])
            } else {
                // Auto-fallback tier for brand-new unseen cloud models so API value never drops to $0
                Some([1.5, 7.5, 0.15, 1.875])
            }
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct ModelMeta {
    id: String,
    name: String,
    source: String,
    price: [f64; 4],
    hsl: [f32; 3],
    first_seen: String,
    auto_detected: bool,
    total_tok: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct ModelRegistry {
    version: u32,
    models: BTreeMap<String, ModelMeta>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct HealthCheck {
    local_ag: usize,
    peer_ag: usize,
    local_dsh: usize,
    peer_dsh: usize,
    local_deepai: usize,
    peer_deepai: usize,
    local_claude: usize,
    peer_claude: usize,
    local_cursor: usize,
    peer_cursor: usize,
    local_manus: usize,
    peer_manus: usize,
    local_grok: usize,
    peer_grok: usize,
    local_ag_tok: u64,
    peer_ag_tok: u64,
    local_dsh_tok: u64,
    peer_dsh_tok: u64,
    local_deepai_tok: u64,
    peer_deepai_tok: u64,
    local_cursor_tok: u64,
    peer_cursor_tok: u64,
    local_manus_tok: u64,
    peer_manus_tok: u64,
    local_grok_tok: u64,
    peer_grok_tok: u64,
    peer_merged: bool,
    total_models: usize,
    auto_models: usize,
}

fn fnv1a_hash(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in s.as_bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn infer_model_source(model: &str, file_src: &str) -> String {
    let low = model.to_ascii_lowercase();
    if low.starts_with("local:") || file_src == "local" {
        "local".to_string()
    } else if low.starts_with("deepai:") || low.starts_with("deepai-") || file_src == "deepai" {
        "deepai".to_string()
    } else if low.starts_with("cursor:") || file_src == "cursor" {
        "cursor".to_string()
    } else if low.starts_with("manus-") || low == "manus" || file_src == "manus" {
        "manus".to_string()
    } else if low.starts_with("grok-") || low == "grok" || file_src == "grok" {
        "grok".to_string()
    } else if low.starts_with("deepseek") || low.starts_with("dsh:") || file_src == "dsh" {
        "dsh".to_string()
    } else if low.starts_with("gemini")
        || low.starts_with("model_placeholder")
        || file_src == "ag"
        || low.ends_with("-high")
        || low.ends_with("-xhigh")
        || low.ends_with("-medium")
        || low.ends_with("-low")
    {
        "ag".to_string()
    } else if !file_src.is_empty() {
        file_src.to_string()
    } else {
        "claude".to_string()
    }
}

fn is_builtin_known_model(m: &str) -> bool {
    matches!(
        m,
        "claude-opus-5"
            | "claude-opus-4-8"
            | "claude-opus-4-7"
            | "claude-opus-4-6"
            | "claude-opus-5-5"
            | "claude-opus-5-5-high"
            | "claude-sonnet-5-5"
            | "claude-sonnet-5-5-high"
            | "claude-sonnet-5"
            | "claude-sonnet-4-6"
            | "claude-fable-5-1"
            | "claude-fable-5"
            | "claude-haiku-4-5"
            | "gemini-4-neon-xhigh"
            | "gemini-4-neon-high"
            | "gemini-4-carbon-high"
            | "gemini-4-hydrogen-xhigh"
            | "gemini-4-hydrogen-tiered-high"
            | "gemini-4-hydrogen-tiered-xhigh"
    )
}

fn auto_pretty_name(m: &str, src: &str) -> String {
    match m {
        "gemini-4-neon-xhigh" => return "Gemini 4 Neon (XHigh)".to_string(),
        "gemini-4-neon-high" => return "Gemini 4 Neon (High)".to_string(),
        "gemini-4-neon-medium" => return "Gemini 4 Neon (Med)".to_string(),
        "gemini-4-neon-low" => return "Gemini 4 Neon (Low)".to_string(),
        "gemini-4-carbon-high" => return "Gemini 4 Carbon (High)".to_string(),
        "gemini-4-carbon-medium" => return "Gemini 4 Carbon (Med)".to_string(),
        "gemini-4-carbon-low" => return "Gemini 4 Carbon (Low)".to_string(),
        "gemini-4-hydrogen-xhigh" => return "Gemini 4 Hydrogen (XH)".to_string(),
        "gemini-4-hydrogen-medium" => return "Gemini 4 Hydrogen (Med)".to_string(),
        "gemini-4-hydrogen-tiered-high" => return "Gemini 4 Hydrogen Tiered".to_string(),
        "gemini-4-hydrogen-tiered-xhigh" => return "Gemini 4 Hydrogen Tiered+".to_string(),
        "gemini-helium-xhigh" => return "Gemini Helium (XH)".to_string(),
        "gemini-pro-orchestrator" => return "Gemini Pro Orchestrator".to_string(),
        "deepseek-flash" => return "DeepSeek Flash (DSH)".to_string(),
        "deepseek-v4-pro" => return "DeepSeek V4 Pro (DSH)".to_string(),
        "deepai-cyber" => return "DeepAI Cyber".to_string(),
        "cursor:cursor-agent" => return "Cursor Agent".to_string(),
        "manus-max" => return "Manus Max".to_string(),
        "manus-lite" => return "Manus Lite".to_string(),
        "manus-agent" => return "Manus Agent".to_string(),
        "grok-4.7-build" => return "Grok 4.7 Build".to_string(),
        "grok-4-heavy" => return "Grok 4 Heavy".to_string(),
        "grok-build" => return "Grok Build".to_string(),
        "claude-opus-5-5-high" => return "Opus 5.5 (AG)".to_string(),
        "claude-sonnet-5-5-high" => return "Sonnet 5.5 (AG)".to_string(),
        _ => {}
    }
    if m.starts_with("MODEL_PLACEHOLDER") {
        return "AG Model (Preview)".to_string();
    }
    let clean = m
        .strip_prefix("local:")
        .or_else(|| m.strip_prefix("deepai:"))
        .or_else(|| m.strip_prefix("cursor:"))
        .or_else(|| m.strip_prefix("dsh:"))
        .unwrap_or(m);
    let raw_segs: Vec<&str> = clean.split(|c| c == '-' || c == '_').filter(|s| !s.is_empty()).collect();
    if raw_segs.first().map(|s| s.eq_ignore_ascii_case("claude")).unwrap_or(false) && raw_segs.len() >= 2 {
        let mut fam = String::new();
        let mut ver: Vec<&str> = Vec::new();
        let mut tag: Option<&str> = None;
        for &seg in &raw_segs[1..] {
            let low = seg.to_ascii_lowercase();
            if low == "high" || low == "xhigh" || low == "medium" || low == "low" {
                tag = Some(if src == "ag" { "AG" } else { seg });
            } else if seg.len() == 8 && seg.chars().all(|c| c.is_ascii_digit()) {
                // strip YYYYMMDD snapshot suffix
            } else if seg.chars().all(|c| c.is_ascii_digit()) {
                ver.push(seg);
            } else if fam.is_empty() {
                let mut ch = seg.chars();
                if let Some(c) = ch.next() {
                    fam = c.to_uppercase().to_string() + ch.as_str();
                }
            }
        }
        if !fam.is_empty() {
            let mut out = if ver.is_empty() {
                fam
            } else {
                format!("{} {}", fam, ver.join("."))
            };
            if src == "deepai" {
                out.push_str(" (DeepAI)");
            } else if src == "cursor" {
                out.push_str(" (Cursor)");
            } else if let Some(t) = tag {
                out.push_str(&format!(" ({})", t));
            }
            return out;
        }
    }
    let mut parts: Vec<String> = Vec::new();
    for seg in raw_segs {
        let low = seg.to_ascii_lowercase();
        let tok = match low.as_str() {
            "xhigh" => "(XH)".to_string(),
            "high" => "(H)".to_string(),
            "medium" => "(Med)".to_string(),
            "low" => "(Low)".to_string(),
            "deepseek" => "DeepSeek".to_string(),
            "deepai" => "DeepAI".to_string(),
            "gpt" => "GPT".to_string(),
            "v4" => "V4".to_string(),
            "v3" => "V3".to_string(),
            "v5" => "V5".to_string(),
            _ => {
                let mut ch = seg.chars();
                match ch.next() {
                    Some(c) => c.to_uppercase().to_string() + ch.as_str(),
                    None => String::new(),
                }
            }
        };
        if seg.chars().all(|c| c.is_ascii_digit()) && seg.len() <= 2 {
            if let Some(prev) = parts.last_mut() {
                if prev.chars().all(|c| c.is_ascii_digit() || c == '.') {
                    prev.push('.');
                    prev.push_str(seg);
                    continue;
                }
            }
        }
        parts.push(tok);
    }
    let joined = parts.join(" ");
    match src {
        "local" => format!("{} (Local)", joined),
        "deepai" => {
            if joined.contains("DeepAI") {
                joined
            } else {
                format!("{} (DeepAI)", joined)
            }
        }
        "cursor" => {
            if joined.contains("Cursor") {
                joined
            } else {
                format!("{} (Cursor)", joined)
            }
        }
        "dsh" => {
            if joined.contains("DSH") {
                joined
            } else {
                format!("{} (DSH)", joined)
            }
        }
        _ => joined,
    }
}

fn infer_hsl(m: &str, src: &str) -> [f32; 3] {
    let low = m.to_ascii_lowercase();
    if src == "local" || low.starts_with("local:") {
        return [145.0, 82.0, 52.0];
    }
    if src == "deepai" || low.starts_with("deepai:") || low.starts_with("deepai-") {
        if low.contains("cyber") {
            return [168.0, 86.0, 54.0];
        }
        if low.contains("deepseek") {
            return [182.0, 80.0, 56.0];
        }
        let h = fnv1a_hash(&low);
        return [164.0 + ((h % 24) as f32), 78.0, 54.0];
    }
    if src == "cursor" || low.starts_with("cursor:") {
        let h = fnv1a_hash(&low);
        return [248.0 + ((h % 18) as f32), 84.0, 66.0];
    }
    if src == "manus" || low.starts_with("manus") {
        if low.contains("lite") {
            return [344.0, 78.0, 70.0];
        }
        return [336.0, 82.0, 64.0];
    }
    if src == "grok" || low.starts_with("grok") {
        if low.contains("heavy") {
            return [32.0, 95.0, 56.0];
        }
        if low.contains("build") || low.contains("4.7") || low.contains("4.5") {
            return [46.0, 92.0, 60.0];
        }
        return [40.0, 94.0, 58.0];
    }
    if src == "dsh" || low.starts_with("deepseek") {
        if low.contains("pro") || low.contains("r1") {
            return [238.0, 84.0, 68.0];
        }
        return [217.0, 91.0, 62.0];
    }
    if low.contains("helium") {
        return [328.0, 82.0, 65.0];
    }
    if low.contains("orchestrator") {
        return [186.0, 82.0, 56.0];
    }
    if low.contains("neon") {
        if low.contains("xhigh") {
            return [199.0, 89.0, 58.0];
        } else if low.contains("high") {
            return [199.0, 85.0, 72.0];
        } else {
            return [205.0, 78.0, 66.0];
        }
    }
    if low.contains("carbon") {
        if low.contains("high") {
            return [268.0, 83.0, 68.0];
        } else {
            return [276.0, 74.0, 64.0];
        }
    }
    if low.contains("hydrogen") {
        if low.contains("tiered") {
            return [162.0, 72.0, 48.0];
        }
        return [174.0, 72.0, 54.0];
    }
    if low.ends_with("-high") && low.contains("claude") {
        return [35.0, 90.0, 60.0];
    }
    if low.contains("claude") {
        let h = fnv1a_hash(&low);
        let l = 58.0 + ((h % 5) as f32) * 5.5;
        return [15.0, 66.0, l];
    }
    // Deterministic high-contrast hue for any brand-new unknown model
    let h = fnv1a_hash(&low);
    let hue = ((h % 360) as f32 * 137.508) % 360.0;
    [hue, 78.0, 62.0]
}

fn parse_ts(s: &str) -> Option<DateTime<FixedOffset>> {
    DateTime::parse_from_rfc3339(s)
        .ok()
        .map(|dt| dt.with_timezone(&hk_offset()))
}

fn file_sig(p: &Path) -> Option<(u64, u64)> {
    let md = fs::metadata(p).ok()?;
    let mtime = md
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_nanos() as u64;
    Some((mtime, md.len()))
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct DayRec {
    s: u64,
    m: u64,
    t: u64,
    tok: u64,
    c: f64,
    sv: f64,
    cm: HashMap<String, f64>,
    bm: HashMap<String, u64>,
    u: HashMap<String, [u64; 4]>,
    h: [u64; 24],
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct HourRec {
    m: u64,
    bm: HashMap<String, u64>,
    cm: HashMap<String, f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct FileCacheEntry {
    src: String,
    sub: bool,
    sig: (u64, u64),
    offset: u64,
    title: Option<String>,
    first: Option<i64>,
    last: Option<i64>,
    last_model: Option<String>,
    days: HashMap<String, DayRec>,
    hours: HashMap<String, HourRec>,
    slots: HashMap<i64, u64>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct DiskCache {
    version: u32,
    files: HashMap<String, FileCacheEntry>,
}

#[derive(Debug, Clone, Default, Deserialize)]
struct AgMetaItem {
    title: Option<String>,
    sub: Option<bool>,
    running: Option<bool>,
}

struct WorkItem {
    path: PathBuf,
    path_str: String,
    src: &'static str,
    sub: bool,
    title: Option<String>,
    running: bool,
    sig: (u64, u64),
}

fn scan_claude(path: &Path, sub: bool, sig: (u64, u64)) -> FileCacheEntry {
    let mut days: HashMap<String, DayRec> = HashMap::new();
    let mut hours: HashMap<String, HourRec> = HashMap::new();
    let mut slots: HashMap<i64, u64> = HashMap::new();
    let mut title: Option<String> = None;
    let mut first: Option<i64> = None;
    let mut last: Option<i64> = None;
    let mut seen_ids: HashSet<String> = HashSet::new();

    if let Ok(file) = File::open(path) {
        let reader = BufReader::with_capacity(64 * 1024, file);
        for line_res in reader.lines() {
            let line = match line_res {
                Ok(l) => l,
                Err(_) => continue,
            };
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let e: Value = match serde_json::from_str(trimmed) {
                Ok(v) => v,
                Err(_) => continue,
            };
            let obj = match e.as_object() {
                Some(o) => o,
                None => continue,
            };
            let t = obj.get("type").and_then(|v| v.as_str()).unwrap_or("");
            if !sub && matches!(t, "custom-title" | "summary" | "ai-title") {
                for k in ["customTitle", "title", "aiTitle", "summary"] {
                    if let Some(s) = obj.get(k).and_then(|v| v.as_str()) {
                        let st = s.trim();
                        if !st.is_empty() {
                            title = Some(st.to_string());
                        }
                    }
                }
                continue;
            }
            if !matches!(t, "user" | "assistant" | "attachment" | "system") {
                continue;
            }
            if !sub && obj.get("isSidechain").and_then(|v| v.as_bool()).unwrap_or(false) {
                continue;
            }
            let q = match obj.get("timestamp").and_then(|v| v.as_str()).and_then(parse_ts) {
                Some(dt) => dt,
                None => continue,
            };
            let d = q.format("%Y-%m-%d").to_string();
            let hr = q.hour() as usize;
            let hk = format!("{} {:02}", d, hr);
            let ts_sec = q.timestamp();
            let day_rec = days.entry(d).or_default();
            if !sub {
                if first.is_none() {
                    first = Some(ts_sec);
                    day_rec.s += 1;
                    day_rec.h[hr] += 1;
                }
                last = Some(ts_sec);
                day_rec.m += 1;
                hours.entry(hk.clone()).or_default().m += 1;
                *slots.entry(ts_sec.div_euclid(600)).or_insert(0) += 1;
            }
            if t == "assistant" {
                if let Some(m) = obj.get("message").and_then(|v| v.as_object()) {
                    if let Some(arr) = m.get("content").and_then(|v| v.as_array()) {
                        let tc = arr
                            .iter()
                            .filter(|x| {
                                x.as_object()
                                    .and_then(|o| o.get("type"))
                                    .and_then(|v| v.as_str())
                                    == Some("tool_use")
                            })
                            .count() as u64;
                        day_rec.t += tc;
                    }
                    let model = m
                        .get("model")
                        .and_then(|v| v.as_str())
                        .unwrap_or("unknown");
                    if model != "<synthetic>" {
                        if let Some(u) = m.get("usage").and_then(|v| v.as_object()) {
                            let v = [
                                u.get("input_tokens").and_then(|x| x.as_u64()).unwrap_or(0),
                                u.get("output_tokens").and_then(|x| x.as_u64()).unwrap_or(0),
                                u.get("cache_read_input_tokens")
                                    .and_then(|x| x.as_u64())
                                    .unwrap_or(0),
                                u.get("cache_creation_input_tokens")
                                    .and_then(|x| x.as_u64())
                                    .unwrap_or(0),
                            ];
                            let tt: u64 = v.iter().sum();
                            day_rec.tok += tt;
                            *day_rec.bm.entry(model.to_string()).or_insert(0) += tt;
                            let eu = day_rec.u.entry(model.to_string()).or_insert([0; 4]);
                            for i in 0..4 {
                                eu[i] += v[i];
                            }
                            let hrec = hours.entry(hk).or_default();
                            *hrec.bm.entry(model.to_string()).or_insert(0) += tt;
                            let mid = m.get("id").and_then(|x| x.as_str());
                            let is_dup = mid.map(|id| seen_ids.contains(id)).unwrap_or(false);
                            if !is_dup {
                                if let Some(pr) = get_price(model) {
                                    let cost = (v[0] as f64 * pr[0]
                                        + v[1] as f64 * pr[1]
                                        + v[2] as f64 * pr[2]
                                        + v[3] as f64 * pr[3])
                                        / 1e6;
                                    let sv = v[2] as f64 * (pr[0] - pr[2]) / 1e6;
                                    day_rec.c += cost;
                                    day_rec.sv += sv;
                                    *day_rec.cm.entry(model.to_string()).or_insert(0.0) += cost;
                                    *hrec.cm.entry(model.to_string()).or_insert(0.0) += cost;
                                }
                            }
                            if let Some(id) = mid {
                                seen_ids.insert(id.to_string());
                            }
                        }
                    }
                }
            }
        }
    }

    FileCacheEntry {
        src: "claude".to_string(),
        sub,
        sig,
        offset: sig.1,
        title,
        first,
        last,
        last_model: None,
        days,
        hours,
        slots,
    }
}

fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() || needle.len() > haystack.len() {
        return false;
    }
    haystack.windows(needle.len()).any(|w| w == needle)
}

fn scan_ag(
    path: &Path,
    sub: bool,
    title: Option<String>,
    sig: (u64, u64),
    prev: Option<&FileCacheEntry>,
) -> FileCacheEntry {
    let can_inc = prev
        .map(|p| p.src == "ag" && p.sub == sub && p.offset <= sig.1)
        .unwrap_or(false);

    let mut entry = if can_inc {
        let mut cloned = prev.unwrap().clone();
        cloned.sig = sig;
        if title.is_some() {
            cloned.title = title;
        }
        cloned
    } else {
        FileCacheEntry {
            src: "ag".to_string(),
            sub,
            sig,
            offset: 0,
            title,
            first: None,
            last: None,
            last_model: None,
            days: HashMap::new(),
            hours: HashMap::new(),
            slots: HashMap::new(),
        }
    };

    let mut raw = Vec::new();
    if let Ok(mut fh) = File::open(path) {
        if fh.seek(SeekFrom::Start(entry.offset)).is_ok() {
            let _ = fh.read_to_end(&mut raw);
        }
    }

    let nl_pos = raw.iter().rposition(|&b| b == b'\n');
    let chunk: &[u8] = match nl_pos {
        Some(pos) => {
            entry.offset += (pos + 1) as u64;
            &raw[..=pos]
        }
        None => &[],
    };

    for bline in chunk.split(|&b| b == b'\n') {
        if bline.is_empty() {
            continue;
        }
        // Fast byte skip for tool-output GENERIC lines without token counts
        if contains_bytes(bline, b"\"GENERIC\"")
            && !contains_bytes(bline, b"\"input_tokens\"")
            && !contains_bytes(bline, b"\"output_tokens\"")
        {
            continue;
        }
        let e: Value = match serde_json::from_slice(bline) {
            Ok(v) => v,
            Err(_) => continue,
        };
        let obj = match e.as_object() {
            Some(o) => o,
            None => continue,
        };
        let t = obj.get("type").and_then(|v| v.as_str()).unwrap_or("");
        let q = match obj
            .get("created_at")
            .and_then(|v| v.as_str())
            .and_then(parse_ts)
        {
            Some(dt) => dt,
            None => continue,
        };
        let d = q.format("%Y-%m-%d").to_string();
        let hr = q.hour() as usize;
        let hk = format!("{} {:02}", d, hr);
        let ts_sec = q.timestamp();
        let day_rec = entry.days.entry(d).or_default();

        if !sub && matches!(t, "USER_INPUT" | "PLANNER_RESPONSE") {
            if entry.first.is_none() {
                entry.first = Some(ts_sec);
                day_rec.s += 1;
                day_rec.h[hr] += 1;
            }
            if entry.last.map(|l| ts_sec > l).unwrap_or(true) {
                entry.last = Some(ts_sec);
            }
            day_rec.m += 1;
            entry.hours.entry(hk.clone()).or_default().m += 1;
            *entry.slots.entry(ts_sec.div_euclid(600)).or_insert(0) += 1;
        }

        if t == "PLANNER_RESPONSE" {
            if let Some(arr) = obj.get("tool_calls").and_then(|v| v.as_array()) {
                day_rec.t += arr.len() as u64;
            }
        }

        let raw_m = obj
            .get("model")
            .and_then(|v| v.as_str())
            .map(|s| s.trim())
            .filter(|s| !s.is_empty());
        if let Some(rm) = raw_m {
            entry.last_model = Some(rm.to_string());
        }

        let has_tok = obj.get("input_tokens").and_then(|v| v.as_u64()).is_some()
            || obj.get("output_tokens").and_then(|v| v.as_u64()).is_some()
            || obj
                .get("cache_read_tokens")
                .and_then(|v| v.as_u64())
                .is_some();
        if has_tok {
            let v = [
                obj.get("input_tokens").and_then(|x| x.as_u64()).unwrap_or(0),
                obj.get("output_tokens").and_then(|x| x.as_u64()).unwrap_or(0),
                obj.get("cache_read_tokens")
                    .and_then(|x| x.as_u64())
                    .unwrap_or(0),
                0u64,
            ];
            let tt = v[0] + v[1] + v[2];
            if tt > 0 {
                let mut model = raw_m
                    .map(|s| s.to_string())
                    .or_else(|| entry.last_model.clone())
                    .unwrap_or_else(|| "gemini-4-neon-xhigh".to_string());
                if model == "MODEL_PLACEHOLDER_M535" {
                    model = entry
                        .last_model
                        .clone()
                        .unwrap_or_else(|| "gemini-4-neon-xhigh".to_string());
                }
                day_rec.tok += tt;
                *day_rec.bm.entry(model.clone()).or_insert(0) += tt;
                let eu = day_rec.u.entry(model.clone()).or_insert([0; 4]);
                for i in 0..4 {
                    eu[i] += v[i];
                }
                let hrec = entry.hours.entry(hk).or_default();
                *hrec.bm.entry(model.clone()).or_insert(0) += tt;
                if let Some(pr) = get_price(&model) {
                    let cost = (v[0] as f64 * pr[0]
                        + v[1] as f64 * pr[1]
                        + v[2] as f64 * pr[2]
                        + v[3] as f64 * pr[3])
                        / 1e6;
                    let sv = v[2] as f64 * (pr[0] - pr[2]) / 1e6;
                    day_rec.c += cost;
                    day_rec.sv += sv;
                    *day_rec.cm.entry(model.clone()).or_insert(0.0) += cost;
                    *hrec.cm.entry(model.clone()).or_insert(0.0) += cost;
                }
            }
        }
    }

    entry
}

fn collect_claude_files(root: &Path, items: &mut Vec<WorkItem>) {
    let projs = match fs::read_dir(root) {
        Ok(d) => d,
        Err(_) => return,
    };
    for proj in projs.flatten() {
        let pd = proj.path();
        if !pd.is_dir() {
            continue;
        }
        if let Ok(entries) = fs::read_dir(&pd) {
            for ent in entries.flatten() {
                let p = ent.path();
                if p.is_file() && p.extension().and_then(|s| s.to_str()) == Some("jsonl") {
                    if let Some(sig) = file_sig(&p) {
                        items.push(WorkItem {
                            path_str: p.to_string_lossy().into_owned(),
                            path: p,
                            src: "claude",
                            sub: false,
                            title: None,
                            running: false,
                            sig,
                        });
                    }
                } else if p.is_dir() {
                    let sd = p.join("subagents");
                    if sd.is_dir() {
                        if let Ok(sfiles) = fs::read_dir(&sd) {
                            for sf in sfiles.flatten() {
                                let sp = sf.path();
                                let fname = sf.file_name();
                                let fs_str = fname.to_string_lossy();
                                if sp.is_file()
                                    && fs_str.starts_with("agent-")
                                    && fs_str.ends_with(".jsonl")
                                {
                                    if let Some(sig) = file_sig(&sp) {
                                        items.push(WorkItem {
                                            path_str: sp.to_string_lossy().into_owned(),
                                            path: sp,
                                            src: "claude",
                                            sub: true,
                                            title: None,
                                            running: false,
                                            sig,
                                        });
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

fn collect_ag_files(
    ag_root: &Path,
    ag_meta: &HashMap<String, AgMetaItem>,
    items: &mut Vec<WorkItem>,
) {
    let dirs = match fs::read_dir(ag_root) {
        Ok(d) => d,
        Err(_) => return,
    };
    for ent in dirs.flatten() {
        let cid = ent.file_name().to_string_lossy().into_owned();
        let tp = ent
            .path()
            .join(".system_generated")
            .join("logs")
            .join("transcript.jsonl");
        if tp.is_file() {
            if let Some(sig) = file_sig(&tp) {
                let m = ag_meta.get(&cid);
                let sub = m.and_then(|x| x.sub).unwrap_or(false);
                let running = m.and_then(|x| x.running).unwrap_or(false);
                let short_id = if cid.len() >= 8 { &cid[..8] } else { &cid };
                let title = m
                    .and_then(|x| x.title.clone())
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| format!("AG {}", short_id));
                items.push(WorkItem {
                    path_str: tp.to_string_lossy().into_owned(),
                    path: tp,
                    src: "ag",
                    sub,
                    title: Some(title),
                    running,
                    sig,
                });
            }
        }
    }
}


fn scan_dsh(path: &Path, sig: (u64, u64)) -> (FileCacheEntry, bool) {
    scan_dsh_as(path, sig, "dsh")
}

fn scan_dsh_as(path: &Path, sig: (u64, u64), src_tag: &str) -> (FileCacheEntry, bool) {
    let mut days: HashMap<String, DayRec> = HashMap::new();
    let mut hours: HashMap<String, HourRec> = HashMap::new();
    let mut slots: HashMap<i64, u64> = HashMap::new();
    let mut title: Option<String> = None;
    let mut first: Option<i64> = None;
    let mut last: Option<i64> = None;
    let mut last_model: Option<String> = None;
    let mut sub = false;
    let mut is_live = false;
    let title_prefix = if src_tag == "deepai" { "[DeepAI]" } else { "[DSH]" };

    if let Ok(txt) = fs::read_to_string(path) {
        if let Ok(val) = serde_json::from_str::<Value>(&txt) {
            let rec = val.get("record");
            let id_obj = rec.and_then(|r| r.get("identity"));
            let rows = rec.and_then(|r| r.get("rows"));

            let created_ms = id_obj
                .and_then(|o| o.get("createdAt"))
                .and_then(|v| v.as_i64())
                .unwrap_or(0);
            let last_msg_ms = rows
                .and_then(|r| r.get("timeContext"))
                .and_then(|o| o.get("val"))
                .and_then(|o| o.get("lastMessageTime"))
                .and_then(|v| v.as_i64())
                .or_else(|| {
                    rows.and_then(|r| r.get("sessionListMetadata"))
                        .and_then(|o| o.get("val"))
                        .and_then(|o| o.get("lastPromptAt"))
                        .and_then(|v| v.as_i64())
                })
                .unwrap_or(created_ms);

            let first_sec = if created_ms > 1_000_000_000_000 {
                created_ms / 1000
            } else {
                created_ms
            };
            let last_sec = if last_msg_ms > 1_000_000_000_000 {
                last_msg_ms / 1000
            } else if last_msg_ms > 0 {
                last_msg_ms
            } else {
                first_sec
            };

            if let Some(sub_val) = rows
                .and_then(|r| r.get("subagent"))
                .and_then(|o| o.get("val"))
                .and_then(|v| v.as_object())
            {
                if !sub_val.is_empty() {
                    sub = true;
                }
            }

            let raw_title = rows
                .and_then(|r| r.get("title"))
                .and_then(|o| o.get("val"))
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .or_else(|| {
                    rows.and_then(|r| r.get("titleSnapshot"))
                        .and_then(|o| o.get("val"))
                        .and_then(|o| o.get("title"))
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.trim().is_empty())
                })
                .or_else(|| {
                    rows.and_then(|r| r.get("turnOutline"))
                        .and_then(|o| o.get("val"))
                        .and_then(|o| o.get("turns"))
                        .and_then(|v| v.as_array())
                        .and_then(|a| a.first())
                        .and_then(|t| t.get("prompt"))
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.trim().is_empty())
                });
            if let Some(rt) = raw_title {
                let clean: String = rt.trim().replace('\n', " ").chars().take(52).collect();
                if !clean.is_empty() {
                    title = Some(format!("{} {}", title_prefix, clean));
                }
            }
            if title.is_none() {
                let stem = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("session");
                let short: String = stem.trim_start_matches("session-").chars().take(8).collect();
                title = Some(format!("{} {}", title_prefix, short));
            }

            let raw_model = rows
                .and_then(|r| r.get("modelSelection"))
                .and_then(|o| o.get("val"))
                .and_then(|o| o.get("lastUsed"))
                .and_then(|o| o.get("model"))
                .and_then(|v| v.as_str())
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .unwrap_or("deepseek-flash")
                .to_string();
            let model = if src_tag == "deepai" && !raw_model.to_ascii_lowercase().starts_with("deepai") {
                format!("deepai:{}", raw_model)
            } else {
                raw_model
            };
            last_model = Some(model.clone());

            let totals = rows
                .and_then(|r| r.get("tokenUsage"))
                .and_then(|o| o.get("val"))
                .and_then(|o| o.get("totals"));
            let v = [
                totals
                    .and_then(|o| o.get("uncachedInputTokens"))
                    .and_then(|x| x.as_u64())
                    .unwrap_or(0),
                totals
                    .and_then(|o| o.get("outputTokens"))
                    .and_then(|x| x.as_u64())
                    .unwrap_or(0),
                totals
                    .and_then(|o| o.get("cacheReadTokens"))
                    .and_then(|x| x.as_u64())
                    .unwrap_or(0),
                totals
                    .and_then(|o| o.get("cacheWriteTokens"))
                    .and_then(|x| x.as_u64())
                    .unwrap_or(0),
            ];
            let tt: u64 = v.iter().sum();

            let sstats = rows
                .and_then(|r| r.get("sessionStats"))
                .and_then(|o| o.get("val"));
            let turns = sstats
                .and_then(|o| o.get("turns"))
                .and_then(|x| x.as_u64())
                .unwrap_or(0);
            let steps = sstats
                .and_then(|o| o.get("steps"))
                .and_then(|x| x.as_u64())
                .unwrap_or(0);
            let open_step = sstats
                .and_then(|o| o.get("openStep"))
                .map(|x| !x.is_null())
                .unwrap_or(false);
            let open_turn = rows
                .and_then(|r| r.get("turnBoundary"))
                .and_then(|o| o.get("val"))
                .and_then(|o| o.get("openTurnStartSeq"))
                .map(|x| !x.is_null())
                .unwrap_or(false);
            let now_sec = Utc::now().timestamp();
            if (open_step || open_turn) && last_sec > 0 && (now_sec - last_sec).abs() < 600 {
                is_live = true;
            }

            if tt > 0 || turns > 0 {
                let anchor_sec = if last_sec > 0 { last_sec } else { first_sec };
                if anchor_sec > 0 {
                    first = Some(if first_sec > 0 { first_sec } else { anchor_sec });
                    last = Some(anchor_sec);
                    if let Some(dt) = DateTime::from_timestamp(anchor_sec, 0) {
                        let q = dt.with_timezone(&hk_offset());
                        let d = q.format("%Y-%m-%d").to_string();
                        let hr = q.hour() as usize;
                        let hk = format!("{} {:02}", d, hr);
                        let day_rec = days.entry(d).or_default();
                        if !sub {
                            day_rec.s += 1;
                            day_rec.h[hr] += 1;
                            let msgs = (turns * 2).max(1);
                            day_rec.m += msgs;
                            hours.entry(hk.clone()).or_default().m += msgs;
                        }
                        day_rec.t += steps;
                        if tt > 0 {
                            day_rec.tok += tt;
                            *day_rec.bm.entry(model.clone()).or_insert(0) += tt;
                            let eu = day_rec.u.entry(model.clone()).or_insert([0; 4]);
                            for i in 0..4 {
                                eu[i] += v[i];
                            }
                            let hrec = hours.entry(hk).or_default();
                            *hrec.bm.entry(model.clone()).or_insert(0) += tt;
                            if let Some(pr) = get_price(&model) {
                                let cost = (v[0] as f64 * pr[0]
                                    + v[1] as f64 * pr[1]
                                    + v[2] as f64 * pr[2]
                                    + v[3] as f64 * pr[3])
                                    / 1e6;
                                let sv = v[2] as f64 * (pr[0] - pr[2]) / 1e6;
                                day_rec.c += cost;
                                day_rec.sv += sv;
                                *day_rec.cm.entry(model.clone()).or_insert(0.0) += cost;
                                *hrec.cm.entry(model.clone()).or_insert(0.0) += cost;
                            }
                        }
                        if !sub {
                            let s0 = first.unwrap_or(anchor_sec).div_euclid(600);
                            let s1 = anchor_sec.div_euclid(600);
                            if s1 >= s0 && (s1 - s0) <= 6 {
                                for k in s0..=s1 {
                                    *slots.entry(k).or_insert(0) += 1;
                                }
                            } else {
                                *slots.entry(s0).or_insert(0) += 1;
                                *slots.entry(s1).or_insert(0) += 1;
                            }
                        }
                    }
                }
            }
        }
    }

    (
        FileCacheEntry {
            src: src_tag.to_string(),
            sub,
            sig,
            offset: sig.1,
            title,
            first,
            last,
            last_model,
            days,
            hours,
            slots,
        },
        is_live,
    )
}

fn scan_deepai_pi(path: &Path, sig: (u64, u64)) -> (FileCacheEntry, bool) {
    let mut days: HashMap<String, DayRec> = HashMap::new();
    let mut hours: HashMap<String, HourRec> = HashMap::new();
    let mut slots: HashMap<i64, u64> = HashMap::new();
    let mut title: Option<String> = None;
    let mut first: Option<i64> = None;
    let mut last: Option<i64> = None;
    let mut last_model: Option<String> = None;
    let mut seen_ids: HashSet<String> = HashSet::new();
    let mut saw_session = false;

    if let Ok(file) = File::open(path) {
        let reader = BufReader::with_capacity(64 * 1024, file);
        for line_res in reader.lines() {
            let line = match line_res {
                Ok(l) => l,
                Err(_) => continue,
            };
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let val: Value = match serde_json::from_str(trimmed) {
                Ok(v) => v,
                Err(_) => continue,
            };
            let etype = val.get("type").and_then(|v| v.as_str()).unwrap_or("");
            if etype != "message" {
                continue;
            }
            if let Some(eid) = val.get("id").and_then(|v| v.as_str()) {
                if !seen_ids.insert(eid.to_string()) {
                    continue;
                }
            }
            let msg = match val.get("message").and_then(|v| v.as_object()) {
                Some(m) => m,
                None => continue,
            };
            let role = msg.get("role").and_then(|v| v.as_str()).unwrap_or("");
            let dt = val
                .get("timestamp")
                .and_then(|v| v.as_str())
                .and_then(parse_ts)
                .or_else(|| {
                    msg.get("timestamp")
                        .and_then(|v| v.as_i64())
                        .and_then(|ms| {
                            let sec = if ms > 1_000_000_000_000 { ms / 1000 } else { ms };
                            DateTime::from_timestamp(sec, 0).map(|u| u.with_timezone(&hk_offset()))
                        })
                });
            let q = match dt {
                Some(d) => d,
                None => continue,
            };
            let sec = q.timestamp();
            if first.map_or(true, |f| sec < f) {
                first = Some(sec);
            }
            if last.map_or(true, |l| sec > l) {
                last = Some(sec);
            }
            let d = q.format("%Y-%m-%d").to_string();
            let hr = q.hour() as usize;
            let hk = format!("{} {:02}", d, hr);

            if role == "user" {
                if title.is_none() {
                    let mut utxt = String::new();
                    if let Some(s) = msg.get("content").and_then(|v| v.as_str()) {
                        utxt = s.to_string();
                    } else if let Some(arr) = msg.get("content").and_then(|v| v.as_array()) {
                        for item in arr {
                            if let Some(t) = item.get("text").and_then(|v| v.as_str()) {
                                if !t.trim().is_empty() {
                                    utxt = t.to_string();
                                    break;
                                }
                            }
                        }
                    }
                    let clean: String = utxt.trim().replace('\n', " ").chars().take(52).collect();
                    if !clean.is_empty() {
                        title = Some(format!("[DeepAI] {}", clean));
                    }
                }
                let day_rec = days.entry(d).or_default();
                if !saw_session {
                    day_rec.s += 1;
                    saw_session = true;
                }
                day_rec.m += 1;
                day_rec.h[hr] += 1;
                hours.entry(hk).or_default().m += 1;
                *slots.entry(sec.div_euclid(600)).or_insert(0) += 1;
            } else if role == "assistant" {
                let raw_m = msg
                    .get("model")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .unwrap_or("deepai-cyber");
                let model = if raw_m.to_ascii_lowercase().starts_with("deepai") {
                    raw_m.to_string()
                } else {
                    format!("deepai:{}", raw_m)
                };
                last_model = Some(model.clone());

                let mut tools = 0u64;
                if let Some(arr) = msg.get("content").and_then(|v| v.as_array()) {
                    for item in arr {
                        let ct = item.get("type").and_then(|v| v.as_str()).unwrap_or("");
                        if ct == "toolCall" || ct == "tool_use" {
                            tools += 1;
                        }
                    }
                }
                if tools == 0 && msg.get("stopReason").and_then(|v| v.as_str()) == Some("toolUse") {
                    tools = 1;
                }

                let usage = msg.get("usage").and_then(|v| v.as_object());
                let v = [
                    usage.and_then(|u| u.get("input")).and_then(|x| x.as_u64()).unwrap_or(0),
                    usage.and_then(|u| u.get("output")).and_then(|x| x.as_u64()).unwrap_or(0),
                    usage.and_then(|u| u.get("cacheRead")).and_then(|x| x.as_u64()).unwrap_or(0),
                    usage.and_then(|u| u.get("cacheWrite")).and_then(|x| x.as_u64()).unwrap_or(0),
                ];
                let tt: u64 = v.iter().sum();

                let day_rec = days.entry(d).or_default();
                if !saw_session {
                    day_rec.s += 1;
                    saw_session = true;
                }
                day_rec.m += 1;
                day_rec.t += tools;
                day_rec.h[hr] += 1;
                let hrec = hours.entry(hk).or_default();
                hrec.m += 1;
                *slots.entry(sec.div_euclid(600)).or_insert(0) += 1;

                if tt > 0 {
                    day_rec.tok += tt;
                    *day_rec.bm.entry(model.clone()).or_insert(0) += tt;
                    let eu = day_rec.u.entry(model.clone()).or_insert([0; 4]);
                    for i in 0..4 {
                        eu[i] += v[i];
                    }
                    *hrec.bm.entry(model.clone()).or_insert(0) += tt;
                    if let Some(pr) = get_price(&model) {
                        let cost = (v[0] as f64 * pr[0]
                            + v[1] as f64 * pr[1]
                            + v[2] as f64 * pr[2]
                            + v[3] as f64 * pr[3])
                            / 1e6;
                        let sv = (v[2] as f64 * (pr[0] - pr[2])).max(0.0) / 1e6;
                        day_rec.c += cost;
                        day_rec.sv += sv;
                        *day_rec.cm.entry(model.clone()).or_insert(0.0) += cost;
                        *hrec.cm.entry(model.clone()).or_insert(0.0) += cost;
                    }
                }
            }
        }
    }

    if title.is_none() {
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("session");
        let short: String = stem.chars().rev().take(8).collect::<String>().chars().rev().collect();
        title = Some(format!("[DeepAI] {}", short));
    }
    let now_sec = Utc::now().timestamp();
    let is_live = last.map_or(false, |l| (now_sec - l).abs() < 180);

    (
        FileCacheEntry {
            src: "deepai".to_string(),
            sub: false,
            sig,
            offset: sig.1,
            title,
            first,
            last,
            last_model,
            days,
            hours,
            slots,
        },
        is_live,
    )
}

#[derive(Debug, Deserialize)]
struct ExtraEvent {
    ts: i64,
    m: String,
    #[serde(rename = "in", default)]
    t_in: u64,
    #[serde(rename = "out", default)]
    t_out: u64,
    #[serde(default)]
    cr: u64,
    #[serde(default)]
    cw: u64,
    #[serde(default)]
    msgs: u64,
    #[serde(default)]
    tools: u64,
    #[serde(default)]
    cost: Option<f64>,
}

#[derive(Debug, Deserialize)]
struct ExtraSession {
    src: String,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    sub: bool,
    #[serde(default)]
    live: bool,
    #[serde(default)]
    first: Option<i64>,
    #[serde(default)]
    last: Option<i64>,
    #[serde(default)]
    last_model: Option<String>,
    #[serde(default)]
    events: Vec<ExtraEvent>,
}

fn scan_extra(path: &Path, sig: (u64, u64)) -> (FileCacheEntry, bool) {
    let mut days: HashMap<String, DayRec> = HashMap::new();
    let mut hours: HashMap<String, HourRec> = HashMap::new();
    let mut slots: HashMap<i64, u64> = HashMap::new();
    let mut src = "extra".to_string();
    let mut sub = false;
    let mut is_live = false;
    let mut title: Option<String> = None;
    let mut first: Option<i64> = None;
    let mut last: Option<i64> = None;
    let mut last_model: Option<String> = None;

    if let Ok(txt) = fs::read_to_string(path) {
        if let Ok(sess) = serde_json::from_str::<ExtraSession>(&txt) {
            src = sess.src;
            sub = sess.sub;
            is_live = sess.live;
            title = sess.title;
            first = sess.first;
            last = sess.last;
            last_model = sess.last_model;

            let mut saw_session = false;
            for ev in &sess.events {
                let dt = match DateTime::from_timestamp(ev.ts, 0) {
                    Some(u) => u.with_timezone(&hk_offset()),
                    None => continue,
                };
                if first.map_or(true, |f| ev.ts < f) {
                    first = Some(ev.ts);
                }
                if last.map_or(true, |l| ev.ts > l) {
                    last = Some(ev.ts);
                }
                let d = dt.format("%Y-%m-%d").to_string();
                let hr = dt.hour() as usize;
                let hk = format!("{} {:02}", d, hr);

                let day_rec = days.entry(d).or_default();
                if !sub && !saw_session {
                    day_rec.s += 1;
                    saw_session = true;
                }
                if !sub {
                    day_rec.m += ev.msgs;
                    day_rec.h[hr] += ev.msgs.max(1);
                    *slots.entry(ev.ts.div_euclid(600)).or_insert(0) += 1;
                }
                day_rec.t += ev.tools;
                let hrec = hours.entry(hk).or_default();
                if !sub {
                    hrec.m += ev.msgs;
                }

                let v = [ev.t_in, ev.t_out, ev.cr, ev.cw];
                let tt: u64 = v.iter().sum();
                if tt > 0 {
                    let model = ev.m.clone();
                    last_model = Some(model.clone());
                    day_rec.tok += tt;
                    *day_rec.bm.entry(model.clone()).or_insert(0) += tt;
                    let eu = day_rec.u.entry(model.clone()).or_insert([0; 4]);
                    for i in 0..4 {
                        eu[i] += v[i];
                    }
                    *hrec.bm.entry(model.clone()).or_insert(0) += tt;

                    let pr_opt = get_price(&model);
                    let cost = if let Some(ec) = ev.cost.filter(|&c| c > 0.0) {
                        ec
                    } else if let Some(pr) = pr_opt {
                        (v[0] as f64 * pr[0]
                            + v[1] as f64 * pr[1]
                            + v[2] as f64 * pr[2]
                            + v[3] as f64 * pr[3])
                            / 1e6
                    } else {
                        0.0
                    };
                    let sv = if let Some(pr) = pr_opt {
                        (v[2] as f64 * (pr[0] - pr[2])).max(0.0) / 1e6
                    } else {
                        0.0
                    };
                    day_rec.c += cost;
                    day_rec.sv += sv;
                    *day_rec.cm.entry(model.clone()).or_insert(0.0) += cost;
                    *hrec.cm.entry(model.clone()).or_insert(0.0) += cost;
                }
            }
        }
    }

    (
        FileCacheEntry {
            src,
            sub,
            sig,
            offset: sig.1,
            title,
            first,
            last,
            last_model,
            days,
            hours,
            slots,
        },
        is_live,
    )
}

fn collect_deepai_files(deepai_root: &Path, items: &mut Vec<WorkItem>) {
    // 1) DeepAI pi native JSONL sessions: <root>/pi/deepai/sessions/**/*.jsonl
    let pi_root = deepai_root.join("pi").join("deepai").join("sessions");
    if pi_root.is_dir() {
        let mut stack = vec![pi_root];
        while let Some(dir) = stack.pop() {
            if let Ok(rd) = fs::read_dir(&dir) {
                for ent in rd.flatten() {
                    let p = ent.path();
                    if p.is_dir() {
                        stack.push(p);
                    } else if p.is_file() && p.extension().and_then(|s| s.to_str()) == Some("jsonl") {
                        if let Some(sig) = file_sig(&p) {
                            items.push(WorkItem {
                                path_str: p.to_string_lossy().into_owned(),
                                path: p,
                                src: "deepai_pi",
                                sub: false,
                                title: None,
                                running: false,
                                sig,
                            });
                        }
                    }
                }
            }
        }
    }
    // 2) DeepAI bundled DSH projcache sessions: <root>/dsh/storages/session_projcache/sessions/*.json
    let dsh_root = deepai_root
        .join("dsh")
        .join("storages")
        .join("session_projcache")
        .join("sessions");
    if dsh_root.is_dir() {
        if let Ok(rd) = fs::read_dir(&dsh_root) {
            for ent in rd.flatten() {
                let p = ent.path();
                if p.is_file() && p.extension().and_then(|s| s.to_str()) == Some("json") {
                    if let Some(sig) = file_sig(&p) {
                        items.push(WorkItem {
                            path_str: p.to_string_lossy().into_owned(),
                            path: p,
                            src: "deepai_dsh",
                            sub: false,
                            title: None,
                            running: false,
                            sig,
                        });
                    }
                }
            }
        }
    }
}

fn collect_extra_files(extra_root: &Path, items: &mut Vec<WorkItem>) {
    let rd = match fs::read_dir(extra_root) {
        Ok(d) => d,
        Err(_) => return,
    };
    for ent in rd.flatten() {
        let p = ent.path();
        if p.is_file() && p.extension().and_then(|s| s.to_str()) == Some("json") {
            if let Some(sig) = file_sig(&p) {
                items.push(WorkItem {
                    path_str: p.to_string_lossy().into_owned(),
                    path: p,
                    src: "extra",
                    sub: false,
                    title: None,
                    running: false,
                    sig,
                });
            }
        }
    }
}

fn collect_dsh_files(dsh_root: &Path, items: &mut Vec<WorkItem>) {
    let rd = match fs::read_dir(dsh_root) {
        Ok(d) => d,
        Err(_) => return,
    };
    for ent in rd.flatten() {
        let p = ent.path();
        if p.is_file() && p.extension().and_then(|s| s.to_str()) == Some("json") {
            if let Some(sig) = file_sig(&p) {
                items.push(WorkItem {
                    path_str: p.to_string_lossy().into_owned(),
                    path: p,
                    src: "dsh",
                    sub: false,
                    title: None,
                    running: false,
                    sig,
                });
            }
        }
    }
}

#[derive(Serialize)]
struct OutDay {
    d: String,
    s: u64,
    m: u64,
    t: u64,
    tok: u64,
    c: f64,
    sv: f64,
    cm: HashMap<String, f64>,
    bm: HashMap<String, u64>,
    u: HashMap<String, [u64; 4]>,
    h: [u64; 24],
    p: u64,
    src: HashMap<String, u64>,
}

#[derive(Serialize)]
struct OutLane {
    t: String,
    s: Vec<i64>,
    src: String,
}

#[derive(Serialize)]
struct OutTopChat {
    t: String,
    src: String,
    tok: u64,
    todayTok: u64,
    m: String,
    live: bool,
}

#[derive(Serialize)]
struct OutRecord {
    n: u64,
    at: String,
}

#[derive(Serialize)]
struct OutPayload {
    today: String,
    computed: String,
    ts: i64,
    engine: String,
    rustMs: u128,
    rescanned: usize,
    files: usize,
    changed: bool,
    days: Vec<OutDay>,
    todayh: Vec<HourRec>,
    lanes: Vec<OutLane>,
    todayConc: Vec<u64>,
    nowIdx: i64,
    running: u64,
    record: OutRecord,
    longestH: f64,
    activeH: f64,
    agents: u64,
    srcTok: HashMap<String, u64>,
    srcTodayTok: HashMap<String, u64>,
    topChats: Vec<OutTopChat>,
    modelCatalog: BTreeMap<String, ModelMeta>,
    newModels: Vec<String>,
    health: HealthCheck,
}


fn dedup_key(src: &str, path_str: &str) -> String {
    let norm = path_str.replace('\\', "/");
    let parts: Vec<&str> = norm.split('/').filter(|s| !s.is_empty()).collect();
    if src == "ag" {
        if let Some(idx) = parts.iter().position(|&s| s.eq_ignore_ascii_case(".system_generated")) {
            if idx > 0 {
                return format!("ag:{}", parts[idx - 1].to_ascii_lowercase());
            }
        }
    }
    if let Some(fname) = parts.last() {
        let low_fn = fname.to_ascii_lowercase();
        // Prevent any DSH session UUID from ever double-counting across ~/.dsh and ~/.deepai-code/userdata/deepai/dsh
        if (src == "dsh" || src == "deepai") && low_fn.ends_with(".json") && low_fn.len() == 41 {
            return format!("dsh_uuid:{}", low_fn);
        }
        return format!("{}:{}", src, low_fn);
    }
    format!("{}:{}", src, norm.to_ascii_lowercase())
}

fn ag_cid_from_path(path_str: &str) -> Option<String> {
    let norm = path_str.replace('\\', "/");
    let parts: Vec<&str> = norm.split('/').filter(|s| !s.is_empty()).collect();
    let idx = parts.iter().position(|&s| s.eq_ignore_ascii_case(".system_generated"))?;
    if idx > 0 {
        Some(parts[idx - 1].to_string())
    } else {
        None
    }
}

fn entry_total_tok(e: &FileCacheEntry) -> u64 {
    e.days.values().map(|d| d.tok).sum()
}

fn tag_title(title: Option<String>, tag: &str) -> Option<String> {
    if tag.is_empty() {
        return title;
    }
    let t = title.unwrap_or_else(|| "Untitled chat".to_string());
    if t.starts_with(tag) {
        Some(t)
    } else {
        Some(format!("{} {}", tag, t))
    }
}

fn write_atomic(path: &str, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = Path::new(path).parent() {
        if !parent.as_os_str().is_empty() {
            let _ = fs::create_dir_all(parent);
        }
    }
    let tmp = format!("{}.{}.tmp", path, std::process::id());
    {
        let mut f = File::create(&tmp)?;
        f.write_all(bytes)?;
        f.flush()?;
    } // drop handle BEFORE rename on Windows!
    let mut last_err = None;
    for attempt in 0..8 {
        match fs::rename(&tmp, path) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last_err = Some(e);
                std::thread::sleep(std::time::Duration::from_millis(35 * (attempt + 1)));
            }
        }
    }
    let _ = fs::remove_file(&tmp);
    Err(last_err.unwrap_or_else(|| std::io::Error::new(std::io::ErrorKind::Other, "atomic rename failed")))
}

fn main() {
    let t0 = Instant::now();
    let args: Vec<String> = env::args().collect();
    let mut claude_root = String::new();
    let mut ag_root = String::new();
    let mut ag_meta_path = String::new();
    let mut cache_path = String::new();
    let mut out_json = String::new();
    let mut merge_cache_path = String::new();
    let mut merge_meta_path = String::new();
    let mut merge_tag = "[PEER]".to_string();
    let mut dsh_root = String::new();
    let mut deepai_root = String::new();
    let mut extra_root = String::new();
    let mut model_reg_path = String::new();

    let mut i = 1;
    while i + 1 < args.len() {
        match args[i].as_str() {
            "--claude-root" => claude_root = args[i + 1].clone(),
            "--ag-root" => ag_root = args[i + 1].clone(),
            "--dsh-root" => dsh_root = args[i + 1].clone(),
            "--deepai-root" => deepai_root = args[i + 1].clone(),
            "--extra-root" => extra_root = args[i + 1].clone(),
            "--ag-meta" => ag_meta_path = args[i + 1].clone(),
            "--cache" => cache_path = args[i + 1].clone(),
            "--out-json" => out_json = args[i + 1].clone(),
            "--merge-cache" => merge_cache_path = args[i + 1].clone(),
            "--merge-meta" => merge_meta_path = args[i + 1].clone(),
            "--merge-tag" => merge_tag = args[i + 1].clone(),
            "--model-registry" => model_reg_path = args[i + 1].clone(),
            _ => {}
        }
        i += 2;
    }

    let ag_meta: HashMap<String, AgMetaItem> = if !ag_meta_path.is_empty() {
        fs::read_to_string(&ag_meta_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    } else {
        HashMap::new()
    };

    let old_cache: DiskCache = if !cache_path.is_empty() {
        match fs::read_to_string(&cache_path) {
            Ok(txt) => match serde_json::from_str::<DiskCache>(&txt) {
                Ok(c) if c.version == CACHE_VERSION => c,
                Ok(c) => {
                    eprintln!("WARN: cache version mismatch ({} != {}) in {}", c.version, CACHE_VERSION, cache_path);
                    DiskCache::default()
                }
                Err(e) => {
                    eprintln!("WARN: corrupt cache {}: {}", cache_path, e);
                    DiskCache::default()
                }
            },
            Err(_) => DiskCache::default(),
        }
    } else {
        DiskCache::default()
    };

    let mut work: Vec<WorkItem> = Vec::with_capacity(2048);
    if !claude_root.is_empty() {
        collect_claude_files(Path::new(&claude_root), &mut work);
    }
    if !ag_root.is_empty() {
        collect_ag_files(Path::new(&ag_root), &ag_meta, &mut work);
    }
    if !dsh_root.is_empty() {
        collect_dsh_files(Path::new(&dsh_root), &mut work);
    }
    if !deepai_root.is_empty() {
        collect_deepai_files(Path::new(&deepai_root), &mut work);
    }
    if !extra_root.is_empty() {
        collect_extra_files(Path::new(&extra_root), &mut work);
    }

    let mut ag_running_paths: HashSet<String> = HashSet::new();
    for w in &work {
        if w.src == "ag" && w.running && !w.sub {
            ag_running_paths.insert(w.path_str.clone());
        }
    }

    // Parallel scan across CPU cores via rayon!
    let results: Vec<(String, FileCacheEntry, bool, bool)> = work
        .par_iter()
        .map(|w| {
            let prev = old_cache.files.get(&w.path_str);
            if let Some(p) = prev {
                let sig_match = p.sig == w.sig
                    && (matches!(w.src, "dsh" | "deepai_pi" | "deepai_dsh" | "extra")
                        || p.sub == w.sub);
                if sig_match {
                    let mut keep = p.clone();
                    if w.src == "ag" && w.title.is_some() {
                        keep.title = w.title.clone();
                    }
                    return (w.path_str.clone(), keep, false, false);
                }
            }
            match w.src {
                "claude" => (w.path_str.clone(), scan_claude(&w.path, w.sub, w.sig), true, false),
                "dsh" => {
                    let (e, live) = scan_dsh(&w.path, w.sig);
                    (w.path_str.clone(), e, true, live)
                }
                "deepai_pi" => {
                    let (e, live) = scan_deepai_pi(&w.path, w.sig);
                    (w.path_str.clone(), e, true, live)
                }
                "deepai_dsh" => {
                    let (e, live) = scan_dsh_as(&w.path, w.sig, "deepai");
                    (w.path_str.clone(), e, true, live)
                }
                "extra" => {
                    let (e, live) = scan_extra(&w.path, w.sig);
                    (w.path_str.clone(), e, true, live)
                }
                _ => (w.path_str.clone(), scan_ag(&w.path, w.sub, w.title.clone(), w.sig, prev), true, false),
            }
        })
        .collect();

    let mut rescanned = 0usize;
    let mut fresh_files: HashMap<String, FileCacheEntry> = HashMap::with_capacity(results.len());
    for (k, v, did_scan, dsh_live) in results {
        if did_scan {
            rescanned += 1;
        }
        if dsh_live && !v.sub {
            ag_running_paths.insert(k.clone());
        }
        fresh_files.insert(k, v);
    }
    let changed = rescanned > 0 || fresh_files.len() != old_cache.files.len();

    // Persist cache atomically only if changed (saves laptop SSD writes!)
    if changed && !cache_path.is_empty() {
        let disk = DiskCache {
            version: CACHE_VERSION,
            files: fresh_files.clone(),
        };
        match serde_json::to_vec(&disk) {
            Ok(bytes) => {
                if let Err(e) = write_atomic(&cache_path, &bytes) {
                    eprintln!("WARN: failed to write cache {}: {}", cache_path, e);
                }
            }
            Err(e) => eprintln!("WARN: failed to serialize cache: {}", e),
        }
    }

    // Build deduplicated multi-machine file view (local fresh_files + optional remote --merge-cache)
    let mut merged_files: HashMap<String, FileCacheEntry> = HashMap::with_capacity(fresh_files.len() + 64);
    let mut key_to_path: HashMap<String, String> = HashMap::with_capacity(fresh_files.len() + 64);
    for (p, r) in &fresh_files {
        let dk = dedup_key(&r.src, p);
        if let Some(existing_path) = key_to_path.get(&dk).cloned() {
            let take_new = merged_files
                .get(&existing_path)
                .map(|old| {
                    entry_total_tok(r) > entry_total_tok(old)
                        || (entry_total_tok(r) == entry_total_tok(old) && r.sig.1 > old.sig.1)
                })
                .unwrap_or(true);
            if take_new {
                merged_files.remove(&existing_path);
                key_to_path.insert(dk, p.clone());
                merged_files.insert(p.clone(), r.clone());
            }
        } else {
            key_to_path.insert(dk, p.clone());
            merged_files.insert(p.clone(), r.clone());
        }
    }

    if !merge_cache_path.is_empty() {
        let merge_meta: HashMap<String, AgMetaItem> = if !merge_meta_path.is_empty() {
            fs::read_to_string(&merge_meta_path)
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default()
        } else {
            HashMap::new()
        };
        let parsed_rcache = match fs::read_to_string(&merge_cache_path) {
            Ok(txt) => match serde_json::from_str::<DiskCache>(&txt) {
                Ok(c) if c.version == CACHE_VERSION => Some(c),
                Ok(c) => {
                    eprintln!("WARN: merge_cache version mismatch ({} != {})", c.version, CACHE_VERSION);
                    None
                }
                Err(e) => {
                    eprintln!("WARN: corrupt merge_cache {}: {}", merge_cache_path, e);
                    None
                }
            },
            Err(e) => {
                eprintln!("WARN: unreadable merge_cache {}: {}", merge_cache_path, e);
                None
            }
        };
        if let Some(rcache) = parsed_rcache {
            for (rpath, mut rentry) in rcache.files {
                let mut is_running = false;
                if rentry.src == "ag" {
                    if let Some(cid) = ag_cid_from_path(&rpath) {
                        if let Some(m) = merge_meta.get(&cid) {
                            if let Some(sub_flag) = m.sub {
                                rentry.sub = sub_flag;
                            }
                            if let Some(ref mt) = m.title {
                                if !mt.trim().is_empty() {
                                    rentry.title = Some(mt.clone());
                                }
                            }
                            if m.running.unwrap_or(false) && !rentry.sub {
                                is_running = true;
                            }
                        }
                    }
                }
                let dk = dedup_key(&rentry.src, &rpath);
                let rkey = format!("remote::{}", rpath);
                if let Some(existing_path) = key_to_path.get(&dk).cloned() {
                    let take_remote = merged_files
                        .get(&existing_path)
                        .map(|loc| {
                            let rt = entry_total_tok(&rentry);
                            let lt = entry_total_tok(loc);
                            rt > lt || (rt == lt && rentry.sig.1 > loc.sig.1)
                        })
                        .unwrap_or(true);
                    if take_remote {
                        merged_files.remove(&existing_path);
                        ag_running_paths.remove(&existing_path);
                        rentry.title = tag_title(rentry.title, &merge_tag);
                        if is_running {
                            ag_running_paths.insert(rkey.clone());
                        }
                        key_to_path.insert(dk, rkey.clone());
                        merged_files.insert(rkey, rentry);
                    } else if is_running {
                        ag_running_paths.insert(existing_path);
                    }
                } else {
                    rentry.title = tag_title(rentry.title, &merge_tag);
                    if is_running {
                        ag_running_paths.insert(rkey.clone());
                    }
                    key_to_path.insert(dk, rkey.clone());
                    merged_files.insert(rkey, rentry);
                }
            }
        }
    }

    let now_utc = Utc::now();
    let now = now_utc.with_timezone(&hk_offset());
    let today = now.format("%Y-%m-%d").to_string();
    let t_start_dt = parse_ts(&format!("{}T00:00:00+08:00", today)).unwrap();
    let t_start = t_start_dt.timestamp().div_euclid(600);
    let nowslot = now.timestamp().div_euclid(600);

    let mut days_map: BTreeMap<String, (DayRec, HashMap<String, u64>)> = BTreeMap::new();
    let mut todayh: Vec<HourRec> = (0..24).map(|_| HourRec::default()).collect();
    let mut slot_sess: HashMap<i64, u64> = HashMap::new();
    let mut lanes: Vec<OutLane> = Vec::new();
    let mut top_chats: Vec<OutTopChat> = Vec::new();
    let mut longest: f64 = 0.0;
    let mut agents: u64 = 0;
    let mut running: u64 = 0;
    let mut src_tok: HashMap<String, u64> = HashMap::new();
    let mut src_today_tok: HashMap<String, u64> = HashMap::new();
    for s in ["ag", "dsh", "deepai", "claude", "cursor", "manus", "grok"] {
        src_tok.insert(s.to_string(), 0);
        src_today_tok.insert(s.to_string(), 0);
    }

    // Load persistent auto-model registry (detects any brand-new model & auto-improves pricing/colors/names!)
    let mut reg: ModelRegistry = if !model_reg_path.is_empty() {
        fs::read_to_string(&model_reg_path)
            .ok()
            .and_then(|txt| serde_json::from_str::<ModelRegistry>(&txt).ok())
            .unwrap_or_else(|| ModelRegistry { version: 1, models: BTreeMap::new() })
    } else {
        ModelRegistry { version: 1, models: BTreeMap::new() }
    };
    if reg.version == 0 {
        reg.version = 1;
    }
    let mut reg_dirty = false;
    let mut newly_detected_now: Vec<String> = Vec::new();
    let mut model_totals: HashMap<String, (u64, String)> = HashMap::new();

    // First quick pass: discover ALL models across local + merged Peer & compute dual-machine HealthCheck
    let mut health = HealthCheck::default();
    for (p, r) in &merged_files {
        let is_remote = p.starts_with("remote::");
        if is_remote {
            health.peer_merged = true;
        }
        let file_tok: u64 = r.days.values().map(|x| x.tok).sum();
        match (is_remote, r.src.as_str()) {
            (false, "ag") => { health.local_ag += 1; health.local_ag_tok += file_tok; }
            (true, "ag") => { health.peer_ag += 1; health.peer_ag_tok += file_tok; }
            (false, "dsh") => { health.local_dsh += 1; health.local_dsh_tok += file_tok; }
            (true, "dsh") => { health.peer_dsh += 1; health.peer_dsh_tok += file_tok; }
            (false, "deepai") => { health.local_deepai += 1; health.local_deepai_tok += file_tok; }
            (true, "deepai") => { health.peer_deepai += 1; health.peer_deepai_tok += file_tok; }
            (false, "claude") => { health.local_claude += 1; }
            (true, "claude") => { health.peer_claude += 1; }
            (false, "cursor") => { health.local_cursor += 1; health.local_cursor_tok += file_tok; }
            (true, "cursor") => { health.peer_cursor += 1; health.peer_cursor_tok += file_tok; }
            (false, "manus") => { health.local_manus += 1; health.local_manus_tok += file_tok; }
            (true, "manus") => { health.peer_manus += 1; health.peer_manus_tok += file_tok; }
            (false, "grok") => { health.local_grok += 1; health.local_grok_tok += file_tok; }
            (true, "grok") => { health.peer_grok += 1; health.peer_grok_tok += file_tok; }
            _ => {}
        }
        for x in r.days.values() {
            for (m, &tok) in &x.bm {
                if tok == 0 { continue; }
                let e = model_totals.entry(m.clone()).or_insert((0, r.src.clone()));
                e.0 += tok;
            }
        }
    }

    for (m, (mtok, fsrc)) in &model_totals {
        let src = infer_model_source(m, fsrc);
        let pr = get_price(m).unwrap_or([0.0, 0.0, 0.0, 0.0]);
        if let Some(existing) = reg.models.get_mut(m) {
            let pretty = auto_pretty_name(m, &src);
            if existing.name != pretty {
                existing.name = pretty;
                reg_dirty = true;
            }
            if existing.total_tok != *mtok {
                existing.total_tok = *mtok;
                reg_dirty = true;
            }
            if existing.price == [0.0, 0.0, 0.0, 0.0] && pr != [0.0, 0.0, 0.0, 0.0] {
                existing.price = pr;
                reg_dirty = true;
            }
        } else {
            let auto_flag = !is_builtin_known_model(m);
            let meta = ModelMeta {
                id: m.clone(),
                name: auto_pretty_name(m, &src),
                source: src.clone(),
                price: pr,
                hsl: infer_hsl(m, &src),
                first_seen: today.clone(),
                auto_detected: auto_flag,
                total_tok: *mtok,
            };
            if auto_flag {
                eprintln!("NEW_MODEL_DETECTED: {} -> {} ({})", meta.id, meta.name, meta.source);
                newly_detected_now.push(meta.name.clone());
            }
            reg.models.insert(m.clone(), meta);
            reg_dirty = true;
        }
    }

    if reg_dirty && !model_reg_path.is_empty() {
        if let Ok(bytes) = serde_json::to_vec_pretty(&reg) {
            let _ = write_atomic(&model_reg_path, &bytes);
        }
    }

    let recent_cutoff = (now - chrono::Duration::days(3)).format("%Y-%m-%d").to_string();
    let mut new_models_list: Vec<String> = reg
        .models
        .values()
        .filter(|m| m.auto_detected && m.first_seen >= recent_cutoff && m.total_tok > 0)
        .map(|m| m.name.clone())
        .collect();
    for nm in newly_detected_now {
        if !new_models_list.contains(&nm) {
            new_models_list.push(nm);
        }
    }
    health.total_models = reg.models.len();
    health.auto_models = reg.models.values().filter(|m| m.auto_detected).count();

    for (p, r) in &merged_files {
        if r.sub {
            agents += 1;
        }
        let mut chat_all_tok = 0u64;
        let mut chat_today_tok = 0u64;
        for (d, x) in &r.days {
            chat_all_tok += x.tok;
            if d == &today {
                chat_today_tok += x.tok;
            }
            let (dr, dsrc) = days_map
                .entry(d.clone())
                .or_insert_with(|| (DayRec::default(), HashMap::new()));
            dr.s += x.s;
            dr.m += x.m;
            dr.t += x.t;
            dr.tok += x.tok;
            let mut extra_c = 0.0f64;
            let mut extra_sv = 0.0f64;
            for (m, v) in &x.u {
                let eu = dr.u.entry(m.clone()).or_insert([0; 4]);
                for k in 0..4 {
                    eu[k] += v[k];
                }
                let already_priced = x.cm.get(m).copied().unwrap_or(0.0) > 0.0;
                if !already_priced && !m.starts_with("local:") {
                    if let Some(meta) = reg.models.get(m) {
                        let pr = meta.price;
                        if pr[0] > 0.0 || pr[1] > 0.0 {
                            let c = (v[0] as f64 * pr[0]
                                + v[1] as f64 * pr[1]
                                + v[2] as f64 * pr[2]
                                + v[3] as f64 * pr[3])
                                / 1e6;
                            let sv = (v[2] as f64 * (pr[0] - pr[2])).max(0.0) / 1e6;
                            extra_c += c;
                            extra_sv += sv;
                            *dr.cm.entry(m.clone()).or_insert(0.0) += c;
                        }
                    }
                }
            }
            dr.c += x.c + extra_c;
            dr.sv += x.sv + extra_sv;
            *dsrc.entry(r.src.clone()).or_insert(0) += x.tok;
            *src_tok.entry(r.src.clone()).or_insert(0) += x.tok;
            if d == &today {
                *src_today_tok.entry(r.src.clone()).or_insert(0) += x.tok;
            }
            for (m, v) in &x.cm {
                *dr.cm.entry(m.clone()).or_insert(0.0) += v;
            }
            for (m, v) in &x.bm {
                *dr.bm.entry(m.clone()).or_insert(0) += v;
            }
            for k in 0..24 {
                dr.h[k] += x.h[k];
            }
        }

        for (hk, x) in &r.hours {
            if hk.len() >= 13 && &hk[..10] == today.as_str() {
                if let Ok(hr) = hk[11..13].parse::<usize>() {
                    if hr < 24 {
                        todayh[hr].m += x.m;
                        for (m, v) in &x.bm {
                            *todayh[hr].bm.entry(m.clone()).or_insert(0) += v;
                        }
                        for (m, v) in &x.cm {
                            *todayh[hr].cm.entry(m.clone()).or_insert(0.0) += v;
                        }
                    }
                }
            }
        }

        if !r.sub && r.first.is_some() {
            let mut is_live = ag_running_paths.contains(p);
            let mut act: Vec<i64> = Vec::new();
            for &k in r.slots.keys() {
                *slot_sess.entry(k).or_insert(0) += 1;
                if k >= t_start && k < t_start + 144 {
                    act.push(k - t_start);
                }
                if k >= nowslot - 1 {
                    is_live = true;
                }
            }
            if let (Some(f), Some(l)) = (r.first, r.last) {
                let dur = (l - f) as f64;
                if dur > longest {
                    longest = dur;
                }
            }
            if !act.is_empty() {
                act.sort_unstable();
                lanes.push(OutLane {
                    t: r.title.clone().unwrap_or_else(|| "Untitled chat".to_string()),
                    s: act,
                    src: r.src.clone(),
                });
            }
            if is_live {
                running += 1;
            }
            if chat_today_tok > 0
                || ((r.src == "ag" || r.src == "dsh" || r.src == "deepai" || r.src == "cursor" || r.src == "manus" || r.src == "grok")
                    && chat_all_tok > 1_000_000)
            {
                top_chats.push(OutTopChat {
                    t: r.title.clone().unwrap_or_else(|| "Untitled chat".to_string()),
                    src: r.src.clone(),
                    tok: chat_all_tok,
                    todayTok: chat_today_tok,
                    m: r.last_model.clone().unwrap_or_default(),
                    live: is_live,
                });
            }
        }
    }

    lanes.sort_by_key(|l| l.s.first().copied().unwrap_or(0));
    top_chats.sort_by(|a, b| b.todayTok.cmp(&a.todayTok).then(b.tok.cmp(&a.tok)));
    top_chats.truncate(30);

    let mut maxpar: HashMap<String, u64> = HashMap::new();
    let mut best_slot = nowslot;
    let mut best_n = 0u64;
    for (&k, &n) in &slot_sess {
        if n > best_n {
            best_n = n;
            best_slot = k;
        }
        if let Some(dt) = DateTime::from_timestamp(k * 600, 0) {
            let d = dt.with_timezone(&hk_offset()).format("%Y-%m-%d").to_string();
            let e = maxpar.entry(d).or_insert(0);
            if n > *e {
                *e = n;
            }
        }
    }

    let best_at = DateTime::from_timestamp(best_slot * 600, 0)
        .map(|dt| {
            dt.with_timezone(&hk_offset())
                .format("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_else(|| now.format("%Y-%m-%d %H:%M").to_string());

    let out_days: Vec<OutDay> = days_map
        .into_iter()
        .map(|(d, (dr, dsrc))| {
            let p = *maxpar.get(&d).unwrap_or(&0);
            OutDay {
                d,
                s: dr.s,
                m: dr.m,
                t: dr.t,
                tok: dr.tok,
                c: dr.c,
                sv: dr.sv,
                cm: dr.cm,
                bm: dr.bm,
                u: dr.u,
                h: dr.h,
                p,
                src: dsrc,
            }
        })
        .collect();

    let today_conc: Vec<u64> = (0..144)
        .map(|idx| *slot_sess.get(&(t_start + idx)).unwrap_or(&0))
        .collect();

    let payload = OutPayload {
        today,
        computed: now.format("%Y-%m-%d %H:%M:%S").to_string(),
        ts: now_utc.timestamp(),
        engine: "rust+py".to_string(),
        rustMs: t0.elapsed().as_millis(),
        rescanned,
        files: merged_files.len(),
        changed,
        days: out_days,
        todayh,
        lanes,
        todayConc: today_conc,
        nowIdx: nowslot - t_start,
        running,
        record: OutRecord {
            n: best_n,
            at: best_at,
        },
        longestH: (longest / 360.0).round() / 10.0,
        activeH: ((slot_sess.len() as f64) / 0.6).round() / 10.0,
        agents,
        srcTok: src_tok,
        srcTodayTok: src_today_tok,
        topChats: top_chats,
        modelCatalog: reg.models,
        newModels: new_models_list,
        health,
    };

    let json_bytes = serde_json::to_vec(&payload).expect("serialize payload");
    if !out_json.is_empty() {
        write_atomic(&out_json, &json_bytes).expect("write out_json atomically");
    } else {
        let _ = std::io::stdout().write_all(&json_bytes);
    }
}
