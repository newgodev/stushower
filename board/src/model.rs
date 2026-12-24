use chrono::{Datelike, Local, NaiveDate};
use egui::Color32;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

pub fn local_now() -> chrono::DateTime<Local> {
    Local::now()
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DayEntry {
    pub d: String,
    pub s: u64,
    pub m: u64,
    pub t: u64,
    pub tok: u64,
    pub c: f64,
    pub sv: f64,
    pub cm: HashMap<String, f64>,
    pub bm: HashMap<String, u64>,
    pub u: HashMap<String, [u64; 4]>,
    pub h: Vec<u64>,
    pub p: u64,
    pub src: HashMap<String, u64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HourEntry {
    pub m: u64,
    pub bm: HashMap<String, u64>,
    pub cm: HashMap<String, f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LaneEntry {
    pub t: String,
    pub s: Vec<i64>,
    pub src: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TopChat {
    pub t: String,
    pub src: String,
    pub tok: u64,
    #[serde(rename = "todayTok")]
    pub today_tok: u64,
    pub m: String,
    pub live: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RecordEntry {
    pub n: u64,
    pub at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ModelMeta {
    pub id: String,
    pub name: String,
    pub source: String,
    pub price: [f64; 4],
    pub hsl: [f32; 3],
    pub first_seen: String,
    pub auto_detected: bool,
    pub total_tok: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HealthCheck {
    pub local_ag: usize,
    pub peer_ag: usize,
    pub local_dsh: usize,
    pub peer_dsh: usize,
    pub local_deepai: usize,
    pub peer_deepai: usize,
    pub local_claude: usize,
    pub peer_claude: usize,
    pub local_cursor: usize,
    pub peer_cursor: usize,
    pub local_manus: usize,
    pub peer_manus: usize,
    pub local_grok: usize,
    pub peer_grok: usize,
    pub local_ag_tok: u64,
    pub peer_ag_tok: u64,
    pub local_dsh_tok: u64,
    pub peer_dsh_tok: u64,
    pub local_deepai_tok: u64,
    pub peer_deepai_tok: u64,
    pub local_cursor_tok: u64,
    pub peer_cursor_tok: u64,
    pub local_manus_tok: u64,
    pub peer_manus_tok: u64,
    pub local_grok_tok: u64,
    pub peer_grok_tok: u64,
    pub peer_merged: bool,
    pub total_models: usize,
    pub auto_models: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GrokLiveInfo {
    pub ts: i64,
    pub updated: String,
    pub plan: String,
    pub status: String,
    pub synced_convs: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BaseData {
    pub today: String,
    pub computed: String,
    pub ts: i64,
    pub engine: String,
    #[serde(rename = "rustMs")]
    pub rust_ms: u64,
    pub rescanned: usize,
    pub files: usize,
    pub changed: bool,
    pub days: Vec<DayEntry>,
    pub todayh: Vec<HourEntry>,
    pub lanes: Vec<LaneEntry>,
    #[serde(rename = "todayConc")]
    pub today_conc: Vec<u64>,
    #[serde(rename = "nowIdx")]
    pub now_idx: i64,
    pub running: u64,
    pub record: RecordEntry,
    #[serde(rename = "longestH")]
    pub longest_h: f64,
    #[serde(rename = "activeH")]
    pub active_h: f64,
    pub agents: u64,
    #[serde(rename = "srcTok")]
    pub src_tok: HashMap<String, u64>,
    #[serde(rename = "srcTodayTok")]
    pub src_today_tok: HashMap<String, u64>,
    #[serde(rename = "topChats")]
    pub top_chats: Vec<TopChat>,
    #[serde(rename = "modelCatalog")]
    pub model_catalog: BTreeMap<String, ModelMeta>,
    #[serde(rename = "newModels")]
    pub new_models: Vec<String>,
    pub health: HealthCheck,
    #[serde(rename = "grokLive")]
    pub grok_live: Option<GrokLiveInfo>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LocalModelInfo {
    pub id: String,
    pub name: String,
    pub online: bool,
    pub studio_alive: bool,
    pub active_slots: u64,
    pub total_slots: u64,
    pub running_chats: u64,
    pub running_agents: u64,
    pub live_tok_s: f64,
    pub autopilot: bool,
    pub pr_shipped: u64,
    pub est_cu_hr: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LocalLive {
    pub ts: i64,
    pub computed: String,
    pub clock: String,
    pub today: String,
    #[serde(rename = "nowIdx")]
    pub now_idx: i64,
    pub models: Vec<LocalModelInfo>,
    pub running_chats: u64,
    pub running_agents: u64,
    pub active_slots: u64,
    pub total_slots: u64,
    pub live_tok_s: f64,
    pub total_runs: u64,
    pub total_chats: u64,
    pub total_sessions: u64,
    pub infinite_runs: u64,
    pub total_agents_ever: u64,
    pub peak_agents: u64,
    pub total_tok: u64,
    pub today_tok: u64,
    pub days: Vec<DayEntry>,
    pub todayh: Vec<HourEntry>,
    #[serde(rename = "todayConc")]
    pub today_conc: Vec<u64>,
    pub lanes: Vec<LaneEntry>,
    #[serde(rename = "topChats")]
    pub top_chats: Vec<TopChat>,
}

#[derive(Debug, Clone, Default)]
pub struct MergedData {
    pub base: BaseData,
    pub local: Option<LocalLive>,
    pub day_map: HashMap<String, DayEntry>,
    pub today_tok: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Overview,
    Models,
    Parallel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeRange {
    All,
    Days30,
    Days7,
    Today,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SrcFilter {
    All,
    Ag,
    Dsh,
    DeepAi,
    Claude,
    Cursor,
    Manus,
    Grok,
    Local,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitMode {
    Tokens,
    Money,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Currency {
    Usd,
    Hkd,
}

pub fn is_local_model(m: &str) -> bool {
    m.starts_with("local:")
}

pub fn is_deepai_model(m: &str) -> bool {
    let low = m.to_ascii_lowercase();
    low.starts_with("deepai:") || low.starts_with("deepai-")
}

pub fn is_cursor_model(m: &str) -> bool {
    m.to_ascii_lowercase().starts_with("cursor:")
}

pub fn is_manus_model(m: &str) -> bool {
    let low = m.to_ascii_lowercase();
    low.starts_with("manus-") || low == "manus"
}

pub fn is_grok_model(m: &str) -> bool {
    let low = m.to_ascii_lowercase();
    low.starts_with("grok-") || low == "grok"
}

pub fn is_dsh_model(m: &str) -> bool {
    let low = m.to_ascii_lowercase();
    !is_deepai_model(m) && (low.starts_with("deepseek") || low.starts_with("dsh:"))
}

pub fn is_ag_model(m: &str) -> bool {
    !is_local_model(m)
        && !is_deepai_model(m)
        && !is_cursor_model(m)
        && !is_manus_model(m)
        && !is_grok_model(m)
        && !is_dsh_model(m)
        && (m.starts_with("gemini-")
            || m.starts_with("MODEL_PLACEHOLDER")
            || m.ends_with("-high")
            || m.ends_with("-xhigh")
            || m.ends_with("-medium")
            || m.ends_with("-low"))
}

pub const DEFAULT_SOURCES: [&str; 8] = [
    "ag", "dsh", "deepai", "claude", "cursor", "manus", "grok", "local",
];

pub fn source_label(src: &str) -> String {
    match src {
        "all" => "All".to_string(),
        "ag" => "AG".to_string(),
        "dsh" => "DSH".to_string(),
        "deepai" => "DeepAI".to_string(),
        "claude" => "Claude".to_string(),
        "cursor" => "Cursor".to_string(),
        "manus" => "Manus".to_string(),
        "grok" => "Grok".to_string(),
        "local" => "Local".to_string(),
        other => {
            let mut ch = other.chars();
            match ch.next() {
                Some(c) => c.to_uppercase().to_string() + ch.as_str(),
                None => "Other".to_string(),
            }
        }
    }
}

pub fn source_hue_sat(src: &str) -> (f32, f32) {
    match src {
        "local" => (145.0, 82.0),
        "deepai" => (172.0, 82.0),
        "dsh" => (217.0, 91.0),
        "cursor" => (252.0, 84.0),
        "manus" => (336.0, 82.0),
        "grok" => (40.0, 94.0),
        "ag" => (199.0, 85.0),
        "claude" => (15.0, 63.0),
        other => {
            let mut h: u32 = 0;
            for b in other.bytes() {
                h = h.wrapping_mul(31).wrapping_add(b as u32);
            }
            (((h % 360) as f32 * 137.508) % 360.0, 78.0)
        }
    }
}

pub fn discover_sources(data: &MergedData) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(12);
    out.push("all".to_string());
    for &s in &DEFAULT_SOURCES {
        out.push(s.to_string());
    }
    let mut extras: Vec<String> = Vec::new();
    for k in data
        .base
        .src_tok
        .keys()
        .chain(data.base.src_today_tok.keys())
    {
        if !k.is_empty()
            && k != "all"
            && !DEFAULT_SOURCES.contains(&k.as_str())
            && !extras.contains(k)
        {
            extras.push(k.clone());
        }
    }
    for meta in data.base.model_catalog.values() {
        let s = meta.source.as_str();
        if !s.is_empty()
            && s != "all"
            && !DEFAULT_SOURCES.contains(&s)
            && !extras.iter().any(|x| x == s)
        {
            extras.push(s.to_string());
        }
    }
    extras.sort();
    out.extend(extras);
    out
}

pub fn match_src_with_catalog(
    m: &str,
    filter: &str,
    catalog: &BTreeMap<String, ModelMeta>,
) -> bool {
    if filter == "all" {
        return true;
    }
    if let Some(meta) = catalog.get(m) {
        return meta.source == filter;
    }
    match filter {
        "local" => is_local_model(m),
        "deepai" => is_deepai_model(m),
        "cursor" => is_cursor_model(m),
        "manus" => is_manus_model(m),
        "grok" => is_grok_model(m),
        "dsh" => is_dsh_model(m),
        "ag" => is_ag_model(m),
        "claude" => {
            !is_ag_model(m)
                && !is_dsh_model(m)
                && !is_deepai_model(m)
                && !is_cursor_model(m)
                && !is_manus_model(m)
                && !is_grok_model(m)
                && !is_local_model(m)
        }
        other => m.to_ascii_lowercase().starts_with(&format!("{}:", other)),
    }
}

pub fn display_model_name(m: &str, catalog: &BTreeMap<String, ModelMeta>) -> String {
    if let Some(meta) = catalog.get(m) {
        if !meta.name.trim().is_empty() {
            return meta.name.clone();
        }
    }
    pretty_model_name(m)
}

pub fn display_model_color(
    k: &str,
    idx: usize,
    catalog: &BTreeMap<String, ModelMeta>,
) -> Color32 {
    if let Some(meta) = catalog.get(k) {
        if meta.hsl[1] > 0.0 || meta.hsl[2] > 0.0 {
            return hsl_to_color32(meta.hsl[0], meta.hsl[1], meta.hsl[2]);
        }
    }
    model_color(k, idx)
}

pub fn pretty_model_name(m: &str) -> String {
    match m {
        "gemini-4-neon-xhigh" => "Gemini 4 Neon (XHigh)".to_string(),
        "gemini-4-neon-high" => "Gemini 4 Neon (High)".to_string(),
        "gemini-4-neon-medium" => "Gemini 4 Neon (Med)".to_string(),
        "gemini-4-neon-low" => "Gemini 4 Neon (Low)".to_string(),
        "gemini-4-carbon-high" => "Gemini 4 Carbon (High)".to_string(),
        "gemini-4-carbon-medium" => "Gemini 4 Carbon (Med)".to_string(),
        "gemini-4-carbon-low" => "Gemini 4 Carbon (Low)".to_string(),
        "gemini-4-hydrogen-xhigh" => "Gemini 4 Hydrogen (XH)".to_string(),
        "gemini-4-hydrogen-medium" => "Gemini 4 Hydrogen (Med)".to_string(),
        "gemini-4-hydrogen-tiered-high" => "Gemini 4 Hydrogen Tiered".to_string(),
        "gemini-4-hydrogen-tiered-xhigh" => "Gemini 4 Hydrogen Tiered+".to_string(),
        "gemini-helium-xhigh" => "Gemini Helium (XH)".to_string(),
        "gemini-pro-orchestrator" => "Gemini Pro Orchestrator".to_string(),
        "deepseek-flash" => "DeepSeek Flash (DSH)".to_string(),
        "deepseek-v4-pro" => "DeepSeek V4 Pro (DSH)".to_string(),
        "claude-opus-5-5-high" => "Opus 5.5 (AG)".to_string(),
        "claude-sonnet-5-5-high" => "Sonnet 5.5 (AG)".to_string(),
        _ => {
            if let Some(raw) = m.strip_prefix("local:") {
                let parts: Vec<String> = raw
                    .split(|c| c == '-' || c == '_')
                    .filter(|s| !s.is_empty())
                    .map(|s| {
                        let mut ch = s.chars();
                        match ch.next() {
                            Some(c) => c.to_uppercase().to_string() + ch.as_str(),
                            None => String::new(),
                        }
                    })
                    .collect();
                return format!("{} (Local)", parts.join(" "));
            }
            if m.starts_with("gemini-") {
                let parts: Vec<String> = m
                    .split('-')
                    .map(|s| match s {
                        "xhigh" => "(XH)".to_string(),
                        "high" => "(H)".to_string(),
                        _ => {
                            let mut ch = s.chars();
                            match ch.next() {
                                Some(c) => c.to_uppercase().to_string() + ch.as_str(),
                                None => String::new(),
                            }
                        }
                    })
                    .collect();
                return parts.join(" ");
            }
            let stripped = m.strip_prefix("claude-").unwrap_or(m);
            let parts: Vec<&str> = stripped.split('-').collect();
            let fam = parts.first().copied().unwrap_or(stripped);
            let fam_cap = {
                let mut ch = fam.chars();
                match ch.next() {
                    Some(c) => c.to_uppercase().to_string() + ch.as_str(),
                    None => String::new(),
                }
            };
            let ver: Vec<&str> = parts
                .iter()
                .skip(1)
                .copied()
                .filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()))
                .collect();
            if ver.is_empty() {
                fam_cap
            } else {
                format!("{} {}", fam_cap, ver.join("."))
            }
        }
    }
}

pub fn hsl_to_color32(h: f32, s_pct: f32, l_pct: f32) -> Color32 {
    let s = (s_pct / 100.0).clamp(0.0, 1.0);
    let l = (l_pct / 100.0).clamp(0.0, 1.0);
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - (((h / 60.0) % 2.0) - 1.0).abs());
    let m = l - c / 2.0;
    let (r1, g1, b1) = match (h as i32).rem_euclid(360) {
        0..=59 => (c, x, 0.0),
        60..=119 => (x, c, 0.0),
        120..=179 => (0.0, c, x),
        180..=239 => (0.0, x, c),
        240..=299 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    Color32::from_rgb(
        ((r1 + m) * 255.0).round() as u8,
        ((g1 + m) * 255.0).round() as u8,
        ((b1 + m) * 255.0).round() as u8,
    )
}

pub fn model_color(k: &str, idx: usize) -> Color32 {
    let low = k.to_ascii_lowercase();
    if low.starts_with("local:") {
        if idx % 2 == 0 {
            hsl_to_color32(145.0, 82.0, 52.0)
        } else {
            hsl_to_color32(42.0, 95.0, 58.0)
        }
    } else if low.starts_with("deepai:") || low.starts_with("deepai-") {
        hsl_to_color32(172.0, 82.0, 52.0)
    } else if low.starts_with("cursor:") {
        hsl_to_color32(252.0, 84.0, 68.0)
    } else if low.starts_with("manus") {
        hsl_to_color32(336.0, 82.0, 64.0)
    } else if low.starts_with("grok") {
        if low.contains("heavy") {
            hsl_to_color32(32.0, 95.0, 56.0)
        } else {
            hsl_to_color32(40.0, 94.0, 58.0)
        }
    } else if low.starts_with("deepseek") || low.starts_with("dsh:") {
        if low.contains("pro") || low.contains("r1") {
            hsl_to_color32(238.0, 84.0, 68.0)
        } else {
            hsl_to_color32(217.0, 91.0, 62.0)
        }
    } else if low.contains("helium") {
        hsl_to_color32(328.0, 82.0, 65.0)
    } else if low.contains("orchestrator") {
        hsl_to_color32(186.0, 82.0, 56.0)
    } else if low.contains("neon") {
        if low.contains("xhigh") {
            hsl_to_color32(199.0, 89.0, 58.0)
        } else {
            hsl_to_color32(199.0, 85.0, 74.0)
        }
    } else if low.contains("carbon") {
        hsl_to_color32(268.0, 83.0, 68.0)
    } else if low.contains("hydrogen") {
        if low.contains("tiered") {
            hsl_to_color32(162.0, 72.0, 48.0)
        } else {
            hsl_to_color32(174.0, 72.0, 52.0)
        }
    } else if low.ends_with("-high") {
        hsl_to_color32(35.0, 90.0, 60.0)
    } else {
        let l = (58.0 + 7.0 * (idx as f32)).min(86.0);
        hsl_to_color32(15.0, 63.0, l)
    }
}

pub fn fmt_num(n: u64) -> String {
    let s = n.to_string();
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, &b) in bytes.iter().enumerate() {
        if i > 0 && (bytes.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(b as char);
    }
    out
}

pub fn fmt_sr(n: u64) -> String {
    if n >= 999_950_000 {
        format!("{:.2}B", (n as f64) / 1e9)
    } else if n >= 1_000_000 {
        format!("{:.1}M", (n as f64) / 1e6)
    } else if n >= 1_000 {
        format!("{}k", ((n as f64) / 1e3).round() as u64)
    } else {
        n.to_string()
    }
}

pub fn fmt_sr_f64(n: f64) -> String {
    if n >= 999_950_000.0 {
        format!("{:.2}B", n / 1e9)
    } else if n >= 1_000_000.0 {
        format!("{:.1}M", n / 1e6)
    } else if n >= 1_000.0 {
        format!("{}k", (n / 1e3).round() as u64)
    } else {
        format!("{}", n.round() as u64)
    }
}

const HKD_RATE: f64 = 7.8;

fn fmt_hk(h: f64) -> String {
    if h >= 10_000.0 {
        format!("{:.1}萬", h / 10_000.0)
    } else if h >= 10.0 {
        fmt_num(h.round() as u64)
    } else {
        format!("{:.2}", h)
    }
}

pub fn fmt_money_axis(c: f64, cur: Currency) -> String {
    match cur {
        Currency::Hkd => {
            let h = c * HKD_RATE;
            if h == 0.0 {
                "0".to_string()
            } else if h >= 10_000.0 {
                fmt_hk(h)
            } else {
                format!("HK${}", fmt_hk(h))
            }
        }
        Currency::Usd => {
            if c == 0.0 {
                "$0".to_string()
            } else if c >= 1000.0 {
                format!("${:.1}k", c / 1000.0)
            } else if c >= 10.0 {
                format!("${}", c.round() as u64)
            } else {
                format!("${:.2}", c)
            }
        }
    }
}

pub fn fmt_usd_card(c: f64, cur: Currency) -> String {
    match cur {
        Currency::Hkd => format!("{} HKD", fmt_hk(c * HKD_RATE)),
        Currency::Usd => {
            if c >= 1000.0 {
                format!("${:.1}k USD", c / 1000.0)
            } else {
                format!("${:.2} USD", c)
            }
        }
    }
}

pub fn merge_data(base_opt: Option<&BaseData>, local_opt: Option<&LocalLive>) -> MergedData {
    let mut b = base_opt.cloned().unwrap_or_default();
    if b.today.is_empty() {
        b.today = local_now().format("%Y-%m-%d").to_string();
    }
    if b.todayh.len() < 24 {
        b.todayh.resize(24, HourEntry::default());
    }
    if b.today_conc.len() < 144 {
        b.today_conc.resize(144, 0);
    }

    if let Some(l) = local_opt {
        let mut dmap: BTreeMap<String, DayEntry> = BTreeMap::new();
        for x in &b.days {
            let mut copy = x.clone();
            if copy.h.len() < 24 {
                copy.h.resize(24, 0);
            }
            dmap.insert(copy.d.clone(), copy);
        }
        for lx in &l.days {
            let entry = dmap.entry(lx.d.clone()).or_insert_with(|| DayEntry {
                d: lx.d.clone(),
                h: vec![0; 24],
                ..Default::default()
            });
            if entry.h.len() < 24 {
                entry.h.resize(24, 0);
            }
            entry.s += lx.s;
            entry.m += lx.m;
            entry.t += lx.t;
            entry.tok += lx.tok;
            entry.c += lx.c;
            entry.sv += lx.sv;
            for (k, &v) in &lx.bm {
                *entry.bm.entry(k.clone()).or_insert(0) += v;
            }
            for (k, &v) in &lx.cm {
                *entry.cm.entry(k.clone()).or_insert(0.0) += v;
            }
            for (k, &v) in &lx.u {
                let arr = entry.u.entry(k.clone()).or_insert([0; 4]);
                for i in 0..4 {
                    arr[i] += v[i];
                }
            }
            for (i, &v) in lx.h.iter().take(24).enumerate() {
                entry.h[i] += v;
            }
            entry.p = entry.p.max(lx.p);
            let loc_tok = lx.src.get("local").copied().unwrap_or(lx.tok);
            *entry.src.entry("local".to_string()).or_insert(0) += loc_tok;
        }
        b.days = dmap.into_values().collect();

        for i in 0..24 {
            if let Some(lh) = l.todayh.get(i) {
                b.todayh[i].m += lh.m;
                for (k, &v) in &lh.bm {
                    *b.todayh[i].bm.entry(k.clone()).or_insert(0) += v;
                }
                for (k, &v) in &lh.cm {
                    *b.todayh[i].cm.entry(k.clone()).or_insert(0.0) += v;
                }
            }
        }

        for i in 0..144 {
            if let Some(&v) = l.today_conc.get(i) {
                b.today_conc[i] += v;
            }
        }

        let mut lanes = l.lanes.clone();
        lanes.extend(b.lanes.clone());
        lanes.truncate(12);
        b.lanes = lanes;

        let mut tc = l.top_chats.clone();
        tc.extend(b.top_chats.clone());
        tc.sort_by(|a, c| {
            c.live
                .cmp(&a.live)
                .then_with(|| c.today_tok.cmp(&a.today_tok))
                .then_with(|| c.tok.cmp(&a.tok))
        });
        tc.truncate(30);
        b.top_chats = tc;

        let loc_run = if l.running_agents > 0 {
            l.running_agents
        } else {
            l.running_chats
        };
        let conc_max = b.today_conc.iter().copied().max().unwrap_or(0);
        let rec_n = b.record.n.max(l.peak_agents).max(conc_max);
        if rec_n > b.record.n {
            b.record.n = rec_n;
            if !l.computed.is_empty() {
                b.record.at = l.computed.clone();
            }
        }
        if !l.today.is_empty() {
            b.today = l.today.clone();
        }
        b.now_idx = l.now_idx;
        b.running += loc_run;
        b.src_tok.insert("local".to_string(), l.total_tok);
        b.src_today_tok.insert("local".to_string(), l.today_tok);
    }

    let mut day_map = HashMap::with_capacity(b.days.len());
    for d in &b.days {
        day_map.insert(d.d.clone(), d.clone());
    }
    let today_tok: u64 = b
        .todayh
        .iter()
        .map(|h| h.bm.values().copied().sum::<u64>())
        .sum();

    MergedData {
        base: b,
        local: local_opt.cloned(),
        day_map,
        today_tok,
    }
}

#[derive(Debug, Clone)]
pub struct ModelRow {
    pub key: String,
    pub tok: u64,
    pub u: [u64; 4],
    #[allow(dead_code)]
    pub cost: f64,
}

#[derive(Debug, Clone)]
pub struct RangedStats {
    pub ds: Vec<DayEntry>,
    pub s: u64,
    pub m: u64,
    pub t: u64,
    pub tok: u64,
    pub tin: u64,
    pub tout: u64,
    pub tca: u64,
    pub cost: f64,
    pub saved: f64,
    pub models: Vec<ModelRow>,
}

pub fn parse_ymd(s: &str) -> NaiveDate {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap_or_else(|_| local_now().date_naive())
}

pub fn format_short_date(d: NaiveDate) -> String {
    let mon = match d.month() {
        1 => "Jan",
        2 => "Feb",
        3 => "Mar",
        4 => "Apr",
        5 => "May",
        6 => "Jun",
        7 => "Jul",
        8 => "Aug",
        9 => "Sep",
        10 => "Oct",
        11 => "Nov",
        _ => "Dec",
    };
    format!("{} {}", mon, d.day())
}

pub fn format_record_date(at: &str) -> String {
    if at.len() >= 10 {
        let d = parse_ymd(&at[..10]);
        format_short_date(d)
    } else {
        "—".to_string()
    }
}

pub fn format_record_datetime(at: &str) -> String {
    if at.len() >= 16 {
        let d = format_short_date(parse_ymd(&at[..10]));
        let hr: u32 = at[11..13].parse().unwrap_or(0);
        let mn = &at[14..16];
        let (h12, ap) = if hr == 0 {
            (12, "AM")
        } else if hr < 12 {
            (hr, "AM")
        } else if hr == 12 {
            (12, "PM")
        } else {
            (hr - 12, "PM")
        };
        format!("{}, {}:{} {}", d, h12, mn, ap)
    } else {
        at.to_string()
    }
}

pub fn compute_ranged(data: &MergedData, range: TimeRange, filter: &str) -> RangedStats {
    let today = parse_ymd(&data.base.today);
    let from_key = match range {
        TimeRange::All => None,
        TimeRange::Days30 => Some((today - chrono::Duration::days(29)).format("%Y-%m-%d").to_string()),
        TimeRange::Days7 => Some((today - chrono::Duration::days(6)).format("%Y-%m-%d").to_string()),
        TimeRange::Today => Some(today.format("%Y-%m-%d").to_string()),
    };

    let ds: Vec<DayEntry> = data
        .base
        .days
        .iter()
        .filter(|x| match &from_key {
            Some(f) => x.d.as_str() >= f.as_str(),
            None => true,
        })
        .cloned()
        .collect();

    let mut s = 0u64;
    let mut m = 0u64;
    let mut t = 0u64;
    let mut tok = 0u64;
    let mut tin = 0u64;
    let mut tout = 0u64;
    let mut tca = 0u64;
    let mut cost = 0.0f64;
    let mut saved = 0.0f64;

    let mut bm: HashMap<String, u64> = HashMap::new();
    let mut u_map: HashMap<String, [u64; 4]> = HashMap::new();
    let mut cm: HashMap<String, f64> = HashMap::new();

    let catalog = &data.base.model_catalog;
    for x in &ds {
        let mut day_tok = 0u64;
        for (k, &v) in &x.bm {
            if !match_src_with_catalog(k, filter, catalog) {
                continue;
            }
            day_tok += v;
            *bm.entry(k.clone()).or_insert(0) += v;
        }
        let ratio = if x.tok > 0 {
            (day_tok as f64) / (x.tok as f64)
        } else if filter == "all" {
            1.0
        } else {
            0.0
        };
        if filter == "all" || day_tok > 0 {
            s += ((x.s as f64) * ratio).round() as u64;
            m += ((x.m as f64) * ratio).round() as u64;
            t += ((x.t as f64) * ratio).round() as u64;
            saved += x.sv * ratio;
        }
        for (k, &v) in &x.u {
            if !match_src_with_catalog(k, filter, catalog) {
                continue;
            }
            let arr = u_map.entry(k.clone()).or_insert([0; 4]);
            for i in 0..4 {
                arr[i] += v[i];
            }
            tin += v[0];
            tout += v[1];
            tca += v[2];
        }
        for (k, &v) in &x.cm {
            if !match_src_with_catalog(k, filter, catalog) {
                continue;
            }
            cost += v;
            *cm.entry(k.clone()).or_insert(0.0) += v;
        }
        tok += day_tok;
    }

    let min_tok = (tok as f64) * 1e-4;
    let mut models: Vec<ModelRow> = bm
        .into_iter()
        .filter(|(_, v)| *v > 0 && (*v as f64) >= min_tok)
        .map(|(k, v)| ModelRow {
            u: u_map.get(&k).copied().unwrap_or([0; 4]),
            cost: cm.get(&k).copied().unwrap_or(0.0),
            key: k,
            tok: v,
        })
        .collect();
    models.sort_by(|a, b| b.tok.cmp(&a.tok));

    RangedStats {
        ds,
        s,
        m,
        t,
        tok,
        tin,
        tout,
        tca,
        cost,
        saved,
        models,
    }
}

pub fn nice_ticks(mx: f64) -> Vec<f64> {
    if mx <= 0.0 {
        return vec![0.0];
    }
    let exp = (mx / 6.0).log10().floor();
    let t = 10f64.powf(exp);
    let mut best: Option<(f64, usize, f64)> = None;
    for n in [1.0, 2.0, 5.0, 10.0, 20.0, 50.0] {
        let st = (n * t).max(1.0);
        let k = (mx / st).ceil() as usize;
        if k > 6 {
            continue;
        }
        let top = st * (k as f64);
        let replace = match best {
            None => true,
            Some((_, bk, btop)) => {
                top < btop
                    || ((top - btop).abs() < 1e-9
                        && (k as isize - 4).abs() < (bk as isize - 4).abs())
            }
        };
        if replace {
            best = Some((st, k, top));
        }
    }
    let (st, k, _) = best.unwrap_or((mx, 1, mx));
    (0..=k).map(|i| (i as f64) * st).collect()
}

pub fn fun_lines(data: &MergedData, r: &RangedStats) -> Vec<String> {
    const BOOKS: [(&str, f64); 10] = [
        ("The Little Prince", 22_000.0),
        ("Animal Farm", 39_000.0),
        ("The Great Gatsby", 62_000.0),
        ("Harry Potter and the Philosopher's Stone", 103_000.0),
        ("The Hobbit", 123_000.0),
        ("Pride and Prejudice", 156_000.0),
        ("Dune", 244_000.0),
        ("Moby-Dick", 268_000.0),
        ("The Lord of the Rings", 576_000.0),
        ("War and Peace", 730_000.0),
    ];
    const ACTS: [(&str, f64); 8] = [
        ("a TED talk", 18.0),
        ("listening to Abbey Road", 47.0),
        ("a yoga class", 60.0),
        ("a World Cup soccer match", 90.0),
        ("a half marathon", 120.0),
        ("watching Inception", 148.0),
        ("watching Titanic", 195.0),
        ("a transatlantic flight", 420.0),
    ];
    let mut out = Vec::new();
    for (name, toks) in BOOKS {
        let x = ((r.tok as f64) / toks).floor() as u64;
        if x >= 2 {
            out.push(format!("~{}x more tokens than {}.", fmt_num(x), name));
        }
    }
    for (name, mins) in ACTS {
        let x = ((data.base.longest_h * 60.0) / mins).floor() as u64;
        if x >= 2 {
            out.push(format!("Longest chat ran ~{}x longer than {}.", fmt_num(x), name));
        }
    }
    let x = ((data.today_tok as f64) / 22_000.0).floor() as u64;
    if x >= 2 {
        out.push(format!("Today alone: ~{}x The Little Prince.", fmt_num(x)));
    }
    if out.is_empty() {
        out.push("Pure Rust Native · Zero WebView2".to_string());
    }
    out
}
