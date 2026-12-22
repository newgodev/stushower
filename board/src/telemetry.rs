use crate::model::{local_now, BaseData, LocalLive};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

pub struct TelemetryEngine {
    base_dir: PathBuf,
    last_data_sig: Option<(u64, u64)>,
    cached_base: Option<BaseData>,
}

fn file_sig(p: &Path) -> Option<(u64, u64)> {
    let md = fs::metadata(p).ok()?;
    let mt = md
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_nanos() as u64;
    Some((mt, md.len()))
}

impl TelemetryEngine {
    pub fn new(base_dir: PathBuf) -> Self {
        Self {
            base_dir,
            last_data_sig: None,
            cached_base: None,
        }
    }

    fn find_data_js(&self) -> Option<PathBuf> {
        let mut cands = vec![self.base_dir.join("stats-data.js")];
        if let Some(parent) = self.base_dir.parent() {
            cands.push(parent.join("stats-data.js"));
            if let Some(gp) = parent.parent() {
                cands.push(gp.join("stats-data.js"));
            }
        }
        cands.into_iter().find(|p| p.is_file())
    }

    pub fn load_base_data(&mut self) -> Option<BaseData> {
        let data_js = self.find_data_js()?;
        let sig = file_sig(&data_js)?;
        if self.last_data_sig == Some(sig) && self.cached_base.is_some() {
            return self.cached_base.clone();
        }
        let raw = fs::read_to_string(&data_js).ok()?;
        let start = raw.find('{')?;
        let end = raw.rfind('}')?;
        if end <= start {
            return self.cached_base.clone();
        }
        let parsed: BaseData = serde_json::from_str(&raw[start..=end]).ok()?;
        self.last_data_sig = Some(sig);
        self.cached_base = Some(parsed.clone());
        Some(parsed)
    }

    pub fn collect_local(&mut self, _write_files: bool) -> LocalLive {
        let now = local_now();
        let clock = now.format("%H:%M:%S").to_string();
        let live_path = self.base_dir.join("local_live.json");
        if let Ok(txt) = fs::read_to_string(&live_path) {
            if let Ok(mut live) = serde_json::from_str::<LocalLive>(&txt) {
                if live.clock.is_empty() {
                    live.clock = clock;
                }
                return live;
            }
        }
        LocalLive {
            clock,
            ..Default::default()
        }
    }
}
