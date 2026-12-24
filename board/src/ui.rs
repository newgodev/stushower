use crate::model::{
    compute_ranged, display_model_color, display_model_name, fmt_money_axis, fmt_num, fmt_sr,
    fmt_sr_f64, fmt_usd_card, format_record_date, format_record_datetime, format_short_date,
    fun_lines, hsl_to_color32, nice_ticks, parse_ymd, Currency, MergedData, RangedStats,
    SrcFilter, Tab, TimeRange, UnitMode,
};
use crate::win_util::{is_pid_alive, save_pos, screen_size, write_atomic};
use chrono::Datelike;
use egui::{
    pos2, vec2, Align, Color32, CornerRadius, FontId, Frame, Layout, Margin, Rect, RichText,
    Sense, Stroke, Vec2, ViewportCommand,
};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const WIN_W: f32 = 520.0;
pub const BAR_H: f32 = 30.0;

const PAGE_BG: Color32 = Color32::from_rgb(0x26, 0x26, 0x24);
const BAR_BG: Color32 = Color32::from_rgb(0x1f, 0x1e, 0x1c);
const CARD_BG: Color32 = Color32::from_rgb(0x2b, 0x2a, 0x27);
const LINE: Color32 = Color32::from_rgba_premultiplied(26, 26, 26, 26);
const TILE_BG: Color32 = Color32::from_rgb(0x35, 0x34, 0x31);
const TILE_HOVER: Color32 = Color32::from_rgb(0x3d, 0x3c, 0x38);
const GHOST_BG: Color32 = Color32::from_rgb(0x3f, 0x3e, 0x3a);
const TXT: Color32 = Color32::from_rgb(0xf5, 0xf4, 0xef);
const MUTED: Color32 = Color32::from_rgb(0xa3, 0xa2, 0x9b);
const FAINT: Color32 = Color32::from_rgb(0x7c, 0x7b, 0x75);
const GREEN: Color32 = Color32::from_rgb(0x22, 0xc5, 0x5e);
const GREEN_TXT: Color32 = Color32::from_rgb(0x86, 0xef, 0xac);
const AMBER: Color32 = Color32::from_rgb(0xf5, 0x9e, 0x0b);
const OFF_DOT: Color32 = Color32::from_rgb(0x71, 0x71, 0x7a);
const LOC_BG: Color32 = Color32::from_rgb(0x29, 0x38, 0x2d);
const LOC_BORDER: Color32 = Color32::from_rgb(0x30, 0x62, 0x40);
const LOC_TILE: Color32 = Color32::from_rgb(0x21, 0x2b, 0x23);

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Prefs {
    currency: Currency,
}

pub struct StatsApp {
    base_dir: PathBuf,
    shared: Arc<Mutex<MergedData>>,
    parent_pid: Option<u32>,
    tab: Tab,
    range: TimeRange,
    src_filter: SrcFilter,
    unit: UnitMode,
    currency: Currency,
    show_all_models: bool,
    collapsed: bool,
    fun_idx: usize,
    last_height: f32,
    last_saved_pos: Option<(i32, i32)>,
    last_pos_check: Instant,
    last_parent_check: Instant,
}

impl StatsApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        base_dir: PathBuf,
        shared: Arc<Mutex<MergedData>>,
        parent_pid: Option<u32>,
    ) -> Self {
        install_fonts(&cc.egui_ctx);
        apply_visuals(&cc.egui_ctx);
        cc.egui_ctx.tessellation_options_mut(|o| {
            o.feathering = true;
            o.feathering_size_in_pixels = 1.5;
            o.bezier_tolerance = 0.02;
            o.round_text_to_pixels = true;
        });

        let currency = fs::read_to_string(base_dir.join("board_prefs.json"))
            .ok()
            .and_then(|s| serde_json::from_str::<Prefs>(&s).ok())
            .map(|p| p.currency)
            .unwrap_or(Currency::Usd);

        Self {
            base_dir,
            shared,
            parent_pid,
            tab: Tab::Overview,
            range: TimeRange::All,
            src_filter: SrcFilter::All,
            unit: UnitMode::Tokens,
            currency,
            show_all_models: false,
            collapsed: false,
            fun_idx: 0,
            last_height: 620.0,
            last_saved_pos: None,
            last_pos_check: Instant::now(),
            last_parent_check: Instant::now(),
        }
    }

    fn save_currency(&self) {
        if let Ok(b) = serde_json::to_vec(&Prefs {
            currency: self.currency,
        }) {
            let _ = write_atomic(&self.base_dir.join("board_prefs.json"), &b);
        }
    }

    fn seg_button(ui: &mut egui::Ui, label: &str, active: bool, compact: bool) -> bool {
        let h = if compact { 22.0 } else { 26.0 };
        let font_sz = if compact { 11.5 } else { 12.5 };
        let pad_x = if compact { 7.0 } else { 9.0 };
        let fill = if active { GHOST_BG } else { Color32::TRANSPARENT };
        let txt_col = if active { TXT } else { MUTED };
        let btn = egui::Button::new(RichText::new(label).size(font_sz).color(txt_col))
            .fill(fill)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(8))
            .min_size(vec2(0.0, h));
        let mut resp = ui.scope(|ui| {
            ui.spacing_mut().button_padding = vec2(pad_x, 2.0);
            ui.add(btn)
        }).inner;
        if resp.hovered() && !active {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() {
            resp.mark_changed();
            return true;
        }
        false
    }

    fn draw_title_bar(&mut self, ctx: &egui::Context, ui: &mut egui::Ui, data: &MergedData, clock: &str) {
        let (bar_rect, bar_resp) =
            ui.allocate_exact_size(vec2(ui.available_width(), BAR_H), Sense::click_and_drag());
        let painter = ui.painter();
        let bar_r = CornerRadius {
            nw: 16,
            ne: 16,
            sw: if self.collapsed { 16 } else { 0 },
            se: if self.collapsed { 16 } else { 0 },
        };
        painter.rect_filled(bar_rect, bar_r, BAR_BG);
        if !self.collapsed {
            painter.line_segment(
                [
                    pos2(bar_rect.left() + 1.0, bar_rect.bottom() - 0.5),
                    pos2(bar_rect.right() - 1.0, bar_rect.bottom() - 0.5),
                ],
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 22)),
            );
        }

        // Button rects on right
        let close_rect = Rect::from_min_size(
            pos2(bar_rect.right() - 32.0, bar_rect.top() + 4.0),
            vec2(26.0, 22.0),
        );
        let min_rect = Rect::from_min_size(
            pos2(close_rect.left() - 30.0, bar_rect.top() + 4.0),
            vec2(26.0, 22.0),
        );

        // Dual-machine Health Check pill (L+R AG + DSH + Auto Models)
        let h = &data.base.health;
        let all_ok = h.peer_merged && h.local_ag > 0 && h.peer_ag > 0;
        let pill_txt = if !data.base.new_models.is_empty() {
            format!("SYNC · +{} NEW", data.base.new_models.len())
        } else if all_ok {
            format!("SYNC · {}M", h.total_models.max(data.base.model_catalog.len()))
        } else if h.peer_merged {
            "SYNC".to_string()
        } else {
            "LOCAL".to_string()
        };
        let pill_w = if !data.base.new_models.is_empty() { 84.0 } else { 64.0 };
        let pill_rect = Rect::from_min_size(
            pos2(bar_rect.left() + 108.0, bar_rect.top() + 6.0),
            vec2(pill_w, 18.0),
        );
        let pill_resp = ui.interact(pill_rect, ui.id().with("nghealth"), Sense::hover());

        let min_resp = ui.interact(min_rect, ui.id().with("ngmin"), Sense::click());
        let close_resp = ui.interact(close_rect, ui.id().with("ngx"), Sense::click());

        // Drag window anywhere on title bar except buttons
        if bar_resp.drag_started() && !min_resp.hovered() && !close_resp.hovered() {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }

        // Left title
        painter.text(
            pos2(bar_rect.left() + 12.0, bar_rect.center().y),
            egui::Align2::LEFT_CENTER,
            "stushower",
            FontId::proportional(11.0),
            MUTED,
        );

        // Health & Auto-Model pill
        let pill_bg = if !data.base.new_models.is_empty() {
            Color32::from_rgba_unmultiplied(56, 189, 248, 36)
        } else if all_ok {
            Color32::from_rgba_unmultiplied(34, 197, 94, 28)
        } else {
            Color32::from_rgba_unmultiplied(245, 158, 11, 36)
        };
        let pill_fg = if !data.base.new_models.is_empty() {
            Color32::from_rgb(0x7d, 0xd3, 0xfc)
        } else if all_ok {
            GREEN_TXT
        } else {
            AMBER
        };
        painter.rect_filled(pill_rect, CornerRadius::same(9), pill_bg);
        painter.circle_filled(
            pos2(pill_rect.left() + 8.0, pill_rect.center().y),
            2.6,
            if all_ok { GREEN } else { AMBER },
        );
        painter.text(
            pos2(pill_rect.left() + 15.0, pill_rect.center().y),
            egui::Align2::LEFT_CENTER,
            &pill_txt,
            FontId::proportional(9.5),
            pill_fg,
        );
        pill_resp.on_hover_ui_at_pointer(|ui| {
            ui.strong("Sync & Auto-Model Check");
            ui.label(format!(
                "Antigravity: Local {} ({}) | Peer {} ({})",
                h.local_ag,
                fmt_sr(h.local_ag_tok),
                h.peer_ag,
                fmt_sr(h.peer_ag_tok)
            ));
            ui.label(format!(
                "DSH (.dsh):  Local {} ({}) | Peer {} ({})",
                h.local_dsh,
                fmt_sr(h.local_dsh_tok),
                h.peer_dsh,
                fmt_sr(h.peer_dsh_tok)
            ));
            ui.label(format!(
                "DeepAI:      Local {} ({}) | Peer {} ({})",
                h.local_deepai,
                fmt_sr(h.local_deepai_tok),
                h.peer_deepai,
                fmt_sr(h.peer_deepai_tok)
            ));
            ui.label(format!(
                "Cursor:      Local {} ({}) | Peer {} ({})",
                h.local_cursor,
                fmt_sr(h.local_cursor_tok),
                h.peer_cursor,
                fmt_sr(h.peer_cursor_tok)
            ));
            ui.label(format!(
                "Manus:       Local {} ({}) | Peer {} ({})",
                h.local_manus,
                fmt_sr(h.local_manus_tok),
                h.peer_manus,
                fmt_sr(h.peer_manus_tok)
            ));
            ui.label(format!(
                "Grok:        Local {} ({}) | Peer {} ({})",
                h.local_grok,
                fmt_sr(h.local_grok_tok),
                h.peer_grok,
                fmt_sr(h.peer_grok_tok)
            ));
            ui.label(format!(
                "Claude:      Local {} | Peer {}",
                h.local_claude, h.peer_claude
            ));
            ui.label(format!(
                "Models catalog: {} total ({} auto-detected)",
                h.total_models.max(data.base.model_catalog.len()),
                h.auto_models
            ));
            if !data.base.new_models.is_empty() {
                ui.colored_label(
                    Color32::from_rgb(0x7d, 0xd3, 0xfc),
                    format!("Auto-detected: {}", data.base.new_models.join(", ")),
                );
            }
        });

        // Clock to the left of minimize button
        if !clock.is_empty() {
            painter.text(
                pos2(min_rect.left() - 8.0, bar_rect.center().y),
                egui::Align2::RIGHT_CENTER,
                clock,
                FontId::monospace(11.0),
                FAINT,
            );
        }

        // Collapse button
        if min_resp.hovered() {
            painter.rect_filled(
                min_rect,
                CornerRadius::same(7),
                Color32::from_rgba_unmultiplied(255, 255, 255, 22),
            );
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        painter.text(
            min_rect.center(),
            egui::Align2::CENTER_CENTER,
            if self.collapsed { "+" } else { "–" },
            FontId::proportional(14.0),
            if min_resp.hovered() { TXT } else { MUTED },
        );
        if min_resp.clicked() {
            self.collapsed = !self.collapsed;
        }

        // Close button
        if close_resp.hovered() {
            painter.rect_filled(
                close_rect,
                CornerRadius::same(7),
                Color32::from_rgb(0xc0, 0x39, 0x2b),
            );
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        painter.text(
            close_rect.center(),
            egui::Align2::CENTER_CENTER,
            "×",
            FontId::proportional(14.0),
            if close_resp.hovered() { Color32::WHITE } else { MUTED },
        );
        if close_resp.clicked() {
            if let Some((x, y)) = self.last_saved_pos {
                save_pos(&self.base_dir, x as f32, y as f32);
            }
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }

    fn draw_kpi_tiles(&mut self, ui: &mut egui::Ui, data: &MergedData, r: &RangedStats) {
        let fav = r
            .models
            .first()
            .map(|m| display_model_name(&m.key, &data.base.model_catalog))
            .unwrap_or_else(|| "—".to_string());
        let io_sub = format!(
            "{} in · {} ca · {} out",
            fmt_sr(r.tin),
            fmt_sr(r.tca),
            fmt_sr(r.tout)
        );
        let live_sub = if data.base.running > 0 {
            format!("{} live now", data.base.running)
        } else {
            String::new()
        };
        let tiles_data: [(&str, String, String, bool, bool); 6] = [
            ("Sessions", fmt_num(r.s), live_sub, false, false),
            (
                "Messages",
                fmt_num(r.m),
                format!("{} tool calls", fmt_num(r.t)),
                false,
                false,
            ),
            ("Total tokens", fmt_sr(r.tok), io_sub, false, false),
            (
                "Cache saved",
                fmt_usd_card(r.saved, self.currency),
                String::new(),
                true,
                false,
            ),
            (
                "API value",
                fmt_usd_card(r.cost, self.currency),
                String::new(),
                true,
                false,
            ),
            (
                "Favorite model",
                fav.clone(),
                String::new(),
                false,
                fav.len() > 13,
            ),
        ];

        let gap = 5.0;
        let total_w = ui.available_width();
        let col_w = ((total_w - gap * 2.0) / 3.0).floor().max(80.0);

        for row in 0..2 {
            let tile_h = if row == 0 { 58.0 } else { 46.0 };
            let (row_rect, _) = ui.allocate_exact_size(vec2(total_w, tile_h), Sense::hover());
            for col in 0..3 {
                let idx = row * 3 + col;
                let (k, ref v, ref sub, clickable, small_v) = tiles_data[idx];
                let x0 = row_rect.left() + (col as f32) * (col_w + gap);
                let w = if col == 2 {
                    (row_rect.right() - x0).max(col_w)
                } else {
                    col_w
                };
                let rect = Rect::from_min_size(pos2(x0, row_rect.top()), vec2(w, tile_h));
                let resp = ui.interact(
                    rect,
                    ui.id().with(("kpi_tile", idx)),
                    if clickable { Sense::click() } else { Sense::hover() },
                );
                let bg = if clickable && resp.hovered() {
                    TILE_HOVER
                } else {
                    TILE_BG
                };
                ui.painter().rect_filled(rect, CornerRadius::same(10), bg);
                if clickable && resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if clickable && resp.clicked() {
                    self.currency = match self.currency {
                        Currency::Usd => Currency::Hkd,
                        Currency::Hkd => Currency::Usd,
                    };
                    self.save_currency();
                }

                let inner = rect.shrink2(vec2(9.0, 6.0));
                let mut child = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(inner)
                        .layout(Layout::top_down(Align::LEFT)),
                );
                child.spacing_mut().item_spacing.y = 1.5;
                child.add(egui::Label::new(RichText::new(k).size(11.0).color(MUTED)).truncate());
                child.add(
                    egui::Label::new(
                        RichText::new(v)
                            .size(if small_v { 11.5 } else { 15.0 })
                            .strong()
                            .color(TXT),
                    )
                    .truncate(),
                );
                if !sub.is_empty() {
                    child.add(
                        egui::Label::new(RichText::new(sub).size(9.8).color(MUTED)).truncate(),
                    );
                }
                if clickable {
                    resp.on_hover_text("Click to toggle USD / HKD");
                } else if !sub.is_empty() {
                    resp.on_hover_text(sub.as_str());
                }
            }
            if row == 0 {
                ui.add_space(5.0);
            }
        }
    }

    fn draw_local_live_card(&self, ui: &mut egui::Ui, data: &MergedData) {
        if self.src_filter != SrcFilter::All && self.src_filter != SrcFilter::Local {
            return;
        }
        let Some(l) = data.local.as_ref() else {
            return;
        };
        let m0 = l.models.first();
        let mname = m0
            .map(|m| m.name.as_str())
            .unwrap_or("Local LLM");
        let online = m0.map(|m| m.online).unwrap_or(false);
        let studio = m0.map(|m| m.studio_alive).unwrap_or(false);
        let dot_col = if online {
            GREEN
        } else if studio {
            AMBER
        } else {
            OFF_DOT
        };
        let st_txt = if online {
            if l.running_agents > 0 {
                "THINKING"
            } else {
                "ONLINE"
            }
        } else if studio {
            "STUDIO STANDBY"
        } else {
            "OFFLINE"
        };
        let title_str = if l.models.len() > 1 {
            format!("{} + {} more · {}", mname, l.models.len() - 1, st_txt)
        } else {
            format!("{} · {}", mname, st_txt)
        };

        Frame::new()
            .fill(LOC_BG)
            .stroke(Stroke::new(1.0_f32, LOC_BORDER))
            .corner_radius(CornerRadius::same(11))
            .inner_margin(Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (dot_r, _) = ui.allocate_exact_size(vec2(8.0, 14.0), Sense::hover());
                    ui.painter().circle_filled(dot_r.center(), 3.5, dot_col);
                    ui.add(
                        egui::Label::new(
                            RichText::new(&title_str)
                                .size(11.0)
                                .strong()
                                .color(GREEN_TXT),
                        )
                        .truncate(),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("1:1 · {}", l.clock))
                                .size(10.5)
                                .monospace()
                                .color(GREEN_TXT),
                        );
                    });
                });
                ui.add_space(5.0);

                let spd = if l.live_tok_s > 0.0 {
                    format!("{:.1} t/s", l.live_tok_s)
                } else {
                    fmt_sr(l.today_tok)
                };
                let items = [
                    (
                        "Live Slots / Chats",
                        format!("{}/{} · {}", l.active_slots, l.total_slots, l.running_chats),
                    ),
                    (
                        "Inf Runs / Peak",
                        format!("{} · x{}", l.infinite_runs, l.peak_agents),
                    ),
                    ("Total Agents", fmt_num(l.total_agents_ever)),
                    ("Speed / Today", spd),
                ];
                let gap = 4.0;
                let total_w = ui.available_width();
                let cw = ((total_w - gap * 3.0) / 4.0).floor().max(50.0);
                let (row_rect, _) = ui.allocate_exact_size(vec2(total_w, 38.0), Sense::hover());
                for (ci, (k, v)) in items.into_iter().enumerate() {
                    let x0 = row_rect.left() + (ci as f32) * (cw + gap);
                    let w = if ci == 3 {
                        (row_rect.right() - x0).max(cw)
                    } else {
                        cw
                    };
                    let rect = Rect::from_min_size(pos2(x0, row_rect.top()), vec2(w, 38.0));
                    ui.painter().rect_filled(rect, CornerRadius::same(7), LOC_TILE);
                    let inner = rect.shrink2(vec2(6.0, 4.0));
                    let mut child = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(inner)
                            .layout(Layout::top_down(Align::LEFT)),
                    );
                    child.spacing_mut().item_spacing.y = 1.0;
                    child.add(egui::Label::new(RichText::new(k).size(9.3).color(MUTED)).truncate());
                    child.add(
                        egui::Label::new(RichText::new(v).size(11.8).strong().color(TXT))
                            .truncate(),
                    );
                }
            });
    }

    fn draw_grok_live_card(&self, ui: &mut egui::Ui, data: &MergedData) {
        let Some(g) = data.base.grok_live.as_ref() else {
            return;
        };
        let g_tok = data.base.src_tok.get("grok").copied().unwrap_or(0);
        if self.src_filter != SrcFilter::Grok
            && !(self.src_filter == SrcFilter::All && g_tok > 0 && !g.plan.is_empty())
        {
            return;
        }
        let g_today = data.base.src_today_tok.get("grok").copied().unwrap_or(0);
        let st_txt = if g.status == "cli_live" || g.status == "cdp_live" || g.status == "api_synced" {
            "AUTO-SYNCED"
        } else {
            "LOCAL SYNC"
        };
        let left_lbl = if g.plan.is_empty() {
            format!("Grok · {}", st_txt)
        } else {
            format!("Grok · {} · {}", g.plan, st_txt)
        };
        let ts_short = if g.updated.len() >= 19 {
            &g.updated[11..19]
        } else {
            g.updated.as_str()
        };
        let mut right_parts = Vec::new();
        if g.synced_convs > 0 {
            right_parts.push(format!("{} chats", fmt_num(g.synced_convs)));
        }
        right_parts.push(format!("{} total", fmt_sr(g_tok)));
        if g_today > 0 {
            right_parts.push(format!("{} today", fmt_sr(g_today)));
        }
        if !ts_short.is_empty() {
            right_parts.push(ts_short.to_string());
        }
        Frame::new()
            .fill(Color32::from_rgb(0x36, 0x2f, 0x22))
            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0x6b, 0x52, 0x24)))
            .corner_radius(CornerRadius::same(9))
            .inner_margin(Margin::symmetric(9, 6))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (dot_r, _) = ui.allocate_exact_size(vec2(8.0, 14.0), Sense::hover());
                    ui.painter().circle_filled(dot_r.center(), 3.2, AMBER);
                    ui.label(
                        RichText::new(left_lbl)
                            .size(10.8)
                            .strong()
                            .color(Color32::from_rgb(0xfd, 0xe6, 0x8a)),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(right_parts.join(" · "))
                                .size(10.0)
                                .monospace()
                                .color(MUTED),
                        );
                    });
                });
            });
    }

    fn draw_heatmap(&self, ui: &mut egui::Ui, data: &MergedData) {
        let td = parse_ymd(&data.base.today);
        let wd_sun0 = td.weekday().num_days_from_sunday() as i64;
        let end = td + chrono::Duration::days(6 - wd_sun0);
        let st = end - chrono::Duration::days(181);

        let mut cells = Vec::with_capacity(182);
        let mut mx = 0u64;
        for i in 0..182i64 {
            let dt = st + chrono::Duration::days(i);
            let k = dt.format("%Y-%m-%d").to_string();
            let dx = data.day_map.get(&k);
            let val = match dx {
                Some(d) => match self.src_filter {
                    SrcFilter::All => d.tok,
                    SrcFilter::Ag => d.src.get("ag").copied().unwrap_or(0),
                    SrcFilter::Dsh => d.src.get("dsh").copied().unwrap_or(0),
                    SrcFilter::DeepAi => d.src.get("deepai").copied().unwrap_or(0),
                    SrcFilter::Claude => d.src.get("claude").copied().unwrap_or(0),
                    SrcFilter::Cursor => d.src.get("cursor").copied().unwrap_or(0),
                    SrcFilter::Manus => d.src.get("manus").copied().unwrap_or(0),
                    SrcFilter::Grok => d.src.get("grok").copied().unwrap_or(0),
                    SrcFilter::Local => d.src.get("local").copied().unwrap_or(0),
                },
                None => 0,
            };
            let dom: u8 = match self.src_filter {
                SrcFilter::Claude => 0,
                SrcFilter::Ag => 1,
                SrcFilter::Local => 2,
                SrcFilter::Dsh => 3,
                SrcFilter::DeepAi => 4,
                SrcFilter::Cursor => 5,
                SrcFilter::Manus => 6,
                SrcFilter::Grok => 7,
                SrcFilter::All => {
                    let cands: [(&str, u8); 8] = [
                        ("local", 2),
                        ("deepai", 4),
                        ("dsh", 3),
                        ("cursor", 5),
                        ("manus", 6),
                        ("grok", 7),
                        ("ag", 1),
                        ("claude", 0),
                    ];
                    let mut best_id = 0u8;
                    let mut best_v = 0u64;
                    if let Some(d) = dx {
                        for (k, id) in cands {
                            let sv = d.src.get(k).copied().unwrap_or(0);
                            if sv > best_v {
                                best_v = sv;
                                best_id = id;
                            }
                        }
                    }
                    best_id
                }
            };
            mx = mx.max(val);
            cells.push((dt, val, dom, dt > td));
        }

        let avail_w = ui.available_width();
        let gap = 3.0_f32;
        let cell_sz = ((avail_w - 25.0 * gap) / 26.0).max(8.0);
        let total_w = avail_w;
        let total_h = 7.0 * cell_sz + 6.0 * gap;
        let (rect, resp) = ui.allocate_exact_size(vec2(total_w, total_h), Sense::hover());
        let painter = ui.painter();
        let mut hovered_tip: Option<String> = None;
        let pointer = resp.hover_pos();

        for w in 0..26usize {
            for d in 0..7usize {
                let (dt, val, dom, fut) = cells[w * 7 + d];
                if fut {
                    continue;
                }
                let x = rect.left() + (w as f32) * (cell_sz + gap);
                let y = rect.top() + (d as f32) * (cell_sz + gap);
                let crect = Rect::from_min_size(pos2(x, y), vec2(cell_sz, cell_sz));
                let col = if val == 0 || mx == 0 {
                    TILE_BG
                } else {
                    let t = ((val as f64) / (mx as f64)).sqrt();
                    let lvl = (t * 4.0).ceil().clamp(1.0, 4.0) as f32;
                    let light = 80.0 - lvl * 8.0;
                    let (hue, sat) = match dom {
                        2 => (145.0, 82.0),
                        3 => (217.0, 91.0),
                        4 => (172.0, 82.0),
                        5 => (252.0, 84.0),
                        6 => (336.0, 82.0),
                        7 => (40.0, 94.0),
                        1 => (199.0, 85.0),
                        _ => (15.0, 63.0),
                    };
                    hsl_to_color32(hue, sat, light)
                };
                painter.rect_filled(crect, CornerRadius::same(3), col);
                if let Some(p) = pointer {
                    if crect.contains(p) {
                        hovered_tip = Some(format!(
                            "{} — {} tokens",
                            format_short_date(dt),
                            fmt_sr(val)
                        ));
                    }
                }
            }
        }

        if let Some(tip) = hovered_tip {
            resp.on_hover_text(tip);
        }
    }

    fn draw_top_chats(&self, ui: &mut egui::Ui, data: &MergedData) {
        let tc: Vec<_> = data
            .base
            .top_chats
            .iter()
            .filter(|c| match self.src_filter {
                SrcFilter::All => true,
                SrcFilter::Ag => c.src == "ag",
                SrcFilter::Dsh => c.src == "dsh",
                SrcFilter::DeepAi => c.src == "deepai",
                SrcFilter::Claude => c.src == "claude",
                SrcFilter::Cursor => c.src == "cursor",
                SrcFilter::Manus => c.src == "manus",
                SrcFilter::Grok => c.src == "grok",
                SrcFilter::Local => c.src == "local",
            })
            .take(5)
            .collect();
        if tc.is_empty() {
            return;
        }
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("TOP ACTIVE CHATS").size(10.0).color(FAINT));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new("TODAY / ALL").size(10.0).color(FAINT));
            });
        });
        ui.add_space(2.0);

        for c in tc {
            let dot_col = if c.live {
                GREEN
            } else {
                let m = if c.m.is_empty() {
                    "gemini-4-neon-xhigh"
                } else {
                    &c.m
                };
                display_model_color(m, 0, &data.base.model_catalog)
            };
            let right_txt = if c.today_tok > 0 {
                format!("{} today · {}", fmt_sr(c.today_tok), fmt_sr(c.tok))
            } else {
                format!("— · {}", fmt_sr(c.tok))
            };
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let (dot_r, _) = ui.allocate_exact_size(vec2(8.0, 15.0), Sense::hover());
                let sq = Rect::from_center_size(dot_r.center(), vec2(8.0, 8.0));
                ui.painter().rect_filled(sq, CornerRadius::same(3), dot_col);

                let right_w = 136.0;
                let title_w = (ui.available_width() - right_w - 6.0).max(80.0);
                let title_resp = ui
                    .allocate_ui_with_layout(
                        vec2(title_w, 16.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.add(
                                egui::Label::new(RichText::new(&c.t).size(11.3).color(TXT))
                                    .truncate(),
                            )
                        },
                    )
                    .inner;
                title_resp.on_hover_text(&c.t);

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(right_txt).size(10.3).monospace().color(MUTED));
                });
            });
        }
    }

    fn draw_models_tab(&mut self, ui: &mut egui::Ui, data: &MergedData, r: &RangedStats) {
        let st = if self.range == TimeRange::Today {
            &data.base.src_today_tok
        } else {
            &data.base.src_tok
        };
        let src_sum = [
            ("AG", "ag"),
            ("DSH", "dsh"),
            ("DA", "deepai"),
            ("Cl", "claude"),
            ("Cur", "cursor"),
            ("Man", "manus"),
            ("Grk", "grok"),
            ("Loc", "local"),
        ]
        .iter()
        .filter_map(|(lbl, k)| {
            let v = st.get(*k).copied().unwrap_or(0);
            if v > 0 || *k == "ag" || *k == "dsh" || *k == "claude" {
                Some(format!("{}:{}", lbl, fmt_sr(v)))
            } else {
                None
            }
        })
        .collect::<Vec<_>>()
        .join(" · ");
        ui.horizontal(|ui| {
            ui.add(egui::Label::new(RichText::new(&src_sum).size(10.0).color(MUTED)).truncate())
                .on_hover_text(&src_sum);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let cur_lbl = match self.currency {
                    Currency::Usd => "USD",
                    Currency::Hkd => "HKD",
                };
                if Self::seg_button(ui, cur_lbl, self.unit == UnitMode::Money, true) {
                    self.unit = UnitMode::Money;
                }
                if Self::seg_button(ui, "Tokens", self.unit == UnitMode::Tokens, true) {
                    self.unit = UnitMode::Tokens;
                }
            });
        });
        ui.add_space(4.0);

        // Prepare stacked bar columns
        struct BarCol {
            label: String,
            tip_label: String,
            segs: Vec<(String, usize, u64, f64)>,
            sum: f64,
            usd_sum: f64,
        }
        let keys: Vec<String> = r.models.iter().map(|m| m.key.clone()).collect();
        let mut cols: Vec<BarCol> = if self.range == TimeRange::Today {
            (0..24)
                .map(|i| {
                    let h = data.base.todayh.get(i);
                    let lbl = if i % 6 == 0 {
                        match i {
                            0 => "12 AM".to_string(),
                            12 => "12 PM".to_string(),
                            x if x < 12 => format!("{} AM", x),
                            x => format!("{} PM", x - 12),
                        }
                    } else {
                        String::new()
                    };
                    let mut segs = Vec::new();
                    let mut sum = 0.0;
                    let mut usd_sum = 0.0;
                    if let Some(he) = h {
                        for (mi, k) in keys.iter().enumerate() {
                            let v = he.bm.get(k).copied().unwrap_or(0);
                            if v > 0 {
                                let c = he.cm.get(k).copied().unwrap_or(0.0);
                                sum += if self.unit == UnitMode::Money {
                                    c
                                } else {
                                    v as f64
                                };
                                usd_sum += c;
                                segs.push((k.clone(), mi, v, c));
                            }
                        }
                    }
                    BarCol {
                        label: lbl,
                        tip_label: format!("{:02}:00", i),
                        segs,
                        sum,
                        usd_sum,
                    }
                })
                .collect()
        } else {
            let n = r.ds.len();
            let every = (n / 5).max(1);
            r.ds.iter()
                .enumerate()
                .map(|(idx, d)| {
                    let tip_label = format_short_date(parse_ymd(&d.d));
                    let label = if idx % every == 0 {
                        tip_label.clone()
                    } else {
                        String::new()
                    };
                    let mut segs = Vec::new();
                    let mut sum = 0.0;
                    let mut usd_sum = 0.0;
                    for (mi, k) in keys.iter().enumerate() {
                        let v = d.bm.get(k).copied().unwrap_or(0);
                        if v > 0 {
                            let c = d.cm.get(k).copied().unwrap_or(0.0);
                            sum += if self.unit == UnitMode::Money {
                                c
                            } else {
                                v as f64
                            };
                            usd_sum += c;
                            segs.push((k.clone(), mi, v, c));
                        }
                    }
                    BarCol {
                        label,
                        tip_label,
                        segs,
                        sum,
                        usd_sum,
                    }
                })
                .collect()
        };

        let mx = cols.iter().map(|c| c.sum).fold(0.0f64, f64::max);
        let tks = nice_ticks(mx);
        let top = tks.last().copied().unwrap_or(1.0).max(1e-9);

        let chart_h = 152.0;
        let xax_h = 18.0;
        let yax_w = 46.0;
        let avail_w = ui.available_width();
        let (full_rect, resp) =
            ui.allocate_exact_size(vec2(avail_w, chart_h + xax_h), Sense::hover());
        let painter = ui.painter();

        let plot_rect = Rect::from_min_max(
            pos2(full_rect.left() + yax_w, full_rect.top() + 4.0),
            pos2(full_rect.right() - 4.0, full_rect.top() + chart_h),
        );

        // Y-axis ticks & subtle grid lines
        for &tv in &tks {
            let frac = (tv / top) as f32;
            let y = plot_rect.bottom() - frac * plot_rect.height();
            let lbl = if self.unit == UnitMode::Money {
                fmt_money_axis(tv, self.currency)
            } else {
                fmt_sr_f64(tv)
            };
            painter.text(
                pos2(plot_rect.left() - 6.0, y),
                egui::Align2::RIGHT_CENTER,
                lbl,
                FontId::proportional(10.0),
                MUTED,
            );
            painter.line_segment(
                [pos2(plot_rect.left(), y), pos2(plot_rect.right(), y)],
                Stroke::new(0.5_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 12)),
            );
        }

        // Stacked bars
        let n_cols = cols.len().max(1);
        let slot_w = plot_rect.width() / (n_cols as f32);
        let bar_w = (slot_w * 0.72).max(1.5);
        let pointer = resp.hover_pos();
        let mut hovered_col: Option<usize> = None;

        for (ci, col) in cols.iter().enumerate() {
            let cx = plot_rect.left() + (ci as f32 + 0.5) * slot_w;
            let col_hit = Rect::from_min_max(
                pos2(plot_rect.left() + (ci as f32) * slot_w, plot_rect.top()),
                pos2(
                    plot_rect.left() + ((ci + 1) as f32) * slot_w,
                    plot_rect.bottom(),
                ),
            );
            let is_hov = pointer.map(|p| col_hit.contains(p)).unwrap_or(false);
            if is_hov {
                hovered_col = Some(ci);
                painter.rect_filled(
                    col_hit,
                    0.0,
                    Color32::from_rgba_unmultiplied(255, 255, 255, 10),
                );
            }

            let mut cur_y = plot_rect.bottom();
            for (si, (mk, mi, v, c)) in col.segs.iter().enumerate() {
                let sv = if self.unit == UnitMode::Money {
                    *c
                } else {
                    *v as f64
                };
                let seg_h = ((sv / top) as f32) * plot_rect.height();
                if seg_h <= 0.2 {
                    continue;
                }
                let y0 = (cur_y - seg_h).max(plot_rect.top());
                let srect = Rect::from_min_max(pos2(cx - bar_w * 0.5, y0), pos2(cx + bar_w * 0.5, cur_y));
                let cr = if si + 1 == col.segs.len() {
                    CornerRadius {
                        nw: 3,
                        ne: 3,
                        sw: 0,
                        se: 0,
                    }
                } else {
                    CornerRadius::ZERO
                };
                painter.rect_filled(srect, cr, display_model_color(mk, *mi, &data.base.model_catalog));
                cur_y = y0;
            }

            if !col.label.is_empty() {
                painter.text(
                    pos2(cx, plot_rect.bottom() + 9.0),
                    egui::Align2::CENTER_CENTER,
                    &col.label,
                    FontId::proportional(10.0),
                    MUTED,
                );
            }
        }

        if let Some(ci) = hovered_col {
            if let Some(col) = cols.get(ci) {
                resp.on_hover_ui_at_pointer(|ui| {
                    ui.strong(format!(
                        "{} — {} ({})",
                        col.tip_label,
                        fmt_sr_f64(col.sum),
                        fmt_usd_card(col.usd_sum, self.currency)
                    ));
                    for (mk, mi, v, c) in &col.segs {
                        ui.horizontal(|ui| {
                            let (dr, _) = ui.allocate_exact_size(vec2(7.0, 12.0), Sense::hover());
                            ui.painter().circle_filled(
                                dr.center(),
                                3.0,
                                display_model_color(mk, *mi, &data.base.model_catalog),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "{}: {} ({})",
                                    display_model_name(mk, &data.base.model_catalog),
                                    fmt_sr(*v),
                                    fmt_usd_card(*c, self.currency)
                                ))
                                .size(11.0),
                            );
                        });
                    }
                });
            }
        }
        cols.clear();

        ui.add_space(4.0);
        if r.models.is_empty() {
            ui.label(RichText::new("No model usage in this range").size(11.5).color(MUTED));
            return;
        }
        let limit = if self.show_all_models {
            r.models.len()
        } else {
            r.models.len().min(6)
        };
        let denom = (r.tok.max(1)) as f64;
        for (i, m) in r.models.iter().take(limit).enumerate() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let (dr, _) = ui.allocate_exact_size(vec2(8.0, 15.0), Sense::hover());
                let sq = Rect::from_center_size(dr.center(), vec2(8.0, 8.0));
                ui.painter().rect_filled(
                    sq,
                    CornerRadius::same(3),
                    display_model_color(&m.key, i, &data.base.model_catalog),
                );

                let io = format!(
                    "{} ({}in/{}ca/{}out)",
                    fmt_sr(m.tok),
                    fmt_sr(m.u[0]),
                    fmt_sr(m.u[2]),
                    fmt_sr(m.u[1])
                );
                let pc = format!("{:.1}%", (m.tok as f64) / denom * 100.0);
                let right_w = 200.0;
                let nm_w = (ui.available_width() - right_w).max(80.0);
                let nm_resp = ui
                    .allocate_ui_with_layout(
                        vec2(nm_w, 16.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(display_model_name(
                                        &m.key,
                                        &data.base.model_catalog,
                                    ))
                                    .size(11.3)
                                    .color(TXT),
                                )
                                .truncate(),
                            )
                        },
                    )
                    .inner;
                nm_resp.on_hover_text(&m.key);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_sized(
                        vec2(42.0, 16.0),
                        egui::Label::new(RichText::new(pc).size(11.2).strong().monospace().color(TXT)),
                    );
                    ui.label(RichText::new(io).size(10.0).monospace().color(MUTED));
                });
            });
        }
        if r.models.len() > 6 {
            let lbl = if self.show_all_models {
                "Show less".to_string()
            } else {
                format!("Show {} more", r.models.len() - 6)
            };
            let b = ui.add(
                egui::Button::new(RichText::new(lbl).size(11.0).color(MUTED))
                    .fill(Color32::TRANSPARENT)
                    .stroke(Stroke::NONE),
            );
            if b.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if b.clicked() {
                self.show_all_models = !self.show_all_models;
            }
        }
    }

    fn draw_parallel_tab(&self, ui: &mut egui::Ui, data: &MergedData, r: &RangedStats) {
        let is_today = self.range == TimeRange::Today;
        let most = if is_today {
            data.base.today_conc.iter().copied().max().unwrap_or(0)
        } else {
            r.ds.iter().map(|x| x.p).max().unwrap_or(0)
        };
        let rec_tile = format!(
            "{} · {}",
            data.base.record.n,
            format_record_date(&data.base.record.at)
        );
        let cards = [
            ("Running now", data.base.running.to_string(), false),
            ("Most at once", most.to_string(), false),
            ("Record", rec_tile, true),
        ];
        let gap = 5.0;
        let total_w = ui.available_width();
        let cw = ((total_w - gap * 2.0) / 3.0).floor().max(80.0);
        let (row_rect, _) = ui.allocate_exact_size(vec2(total_w, 46.0), Sense::hover());
        for (ci, (k, v, sm)) in cards.into_iter().enumerate() {
            let x0 = row_rect.left() + (ci as f32) * (cw + gap);
            let w = if ci == 2 {
                (row_rect.right() - x0).max(cw)
            } else {
                cw
            };
            let rect = Rect::from_min_size(pos2(x0, row_rect.top()), vec2(w, 46.0));
            ui.painter().rect_filled(rect, CornerRadius::same(10), TILE_BG);
            let inner = rect.shrink2(vec2(9.0, 6.0));
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(inner)
                    .layout(Layout::top_down(Align::LEFT)),
            );
            child.spacing_mut().item_spacing.y = 1.5;
            child.label(RichText::new(k).size(11.0).color(MUTED));
            child.add(
                egui::Label::new(
                    RichText::new(v)
                        .size(if sm { 12.0 } else { 15.0 })
                        .strong()
                        .color(TXT),
                )
                .truncate(),
            );
        }
        ui.add_space(6.0);

        if is_today {
            let mx = data.base.today_conc.iter().copied().max().unwrap_or(1).max(1);
            let flanes: Vec<_> = data
                .base
                .lanes
                .iter()
                .filter(|l| match self.src_filter {
                    SrcFilter::All => true,
                    SrcFilter::Ag => l.src == "ag",
                    SrcFilter::Dsh => l.src == "dsh",
                    SrcFilter::DeepAi => l.src == "deepai",
                    SrcFilter::Claude => l.src == "claude",
                    SrcFilter::Cursor => l.src == "cursor",
                    SrcFilter::Manus => l.src == "manus",
                    SrcFilter::Grok => l.src == "grok",
                    SrcFilter::Local => l.src == "local",
                })
                .collect();
            let label_w = 124.0;
            let gap_x = 8.0;
            let track_w = (ui.available_width() - label_w - gap_x).max(100.0);
            let now_frac = (data.base.now_idx.clamp(0, 143) as f32) / 144.0;

            // "At once" row
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap_x;
                ui.allocate_ui_with_layout(
                    vec2(label_w, 14.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.add(
                            egui::Label::new(RichText::new("At once").size(11.0).color(MUTED))
                                .truncate(),
                        );
                    },
                );
                let (tr, resp) = ui.allocate_exact_size(vec2(track_w, 12.0), Sense::hover());
                let p = ui.painter();
                p.rect_filled(tr, CornerRadius::same(3), TILE_BG);
                let sw = tr.width() / 144.0;
                let mut tip: Option<String> = None;
                for (i, &c) in data.base.today_conc.iter().take(144).enumerate() {
                    if c == 0 {
                        continue;
                    }
                    let lvl = ((c as f64 / mx as f64) * 4.0).ceil().clamp(1.0, 4.0) as f32;
                    let col = hsl_to_color32(199.0, 85.0, 80.0 - lvl * 8.0);
                    let sr = Rect::from_min_size(
                        pos2(tr.left() + (i as f32) * sw, tr.top()),
                        vec2(sw.max(1.5), tr.height()),
                    );
                    p.rect_filled(sr, 0.0, col);
                    if let Some(hp) = resp.hover_pos() {
                        if sr.contains(hp) {
                            tip = Some(format!(
                                "{:02}:{:02} — {} at once",
                                i / 6,
                                (i % 6) * 10,
                                c
                            ));
                        }
                    }
                }
                let nx = tr.left() + now_frac * tr.width();
                p.line_segment(
                    [pos2(nx, tr.top()), pos2(nx, tr.bottom())],
                    Stroke::new(2.0_f32, Color32::from_rgba_unmultiplied(0xf5, 0xf4, 0xef, 180)),
                );
                if let Some(t) = tip {
                    resp.on_hover_text(t);
                }
            });

            // Per-chat lanes
            for lane in &flanes {
                ui.add_space(2.0);
                let col = match lane.src.as_str() {
                    "local" => hsl_to_color32(145.0, 82.0, 52.0),
                    "deepai" => hsl_to_color32(172.0, 82.0, 52.0),
                    "dsh" => hsl_to_color32(217.0, 91.0, 62.0),
                    "cursor" => hsl_to_color32(252.0, 84.0, 68.0),
                    "manus" => hsl_to_color32(336.0, 82.0, 64.0),
                    "grok" => hsl_to_color32(40.0, 94.0, 58.0),
                    "ag" => hsl_to_color32(199.0, 85.0, 58.0),
                    _ => hsl_to_color32(15.0, 63.0, 64.0),
                };
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap_x;
                    ui.allocate_ui_with_layout(
                        vec2(label_w, 14.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.add(
                                egui::Label::new(RichText::new(&lane.t).size(11.0).color(TXT))
                                    .truncate(),
                            )
                            .on_hover_text(&lane.t);
                        },
                    );
                    let (tr, _) = ui.allocate_exact_size(vec2(track_w, 12.0), Sense::hover());
                    let p = ui.painter();
                    p.rect_filled(tr, CornerRadius::same(3), TILE_BG);
                    let sw = tr.width() / 144.0;
                    for &s in &lane.s {
                        if (0..144).contains(&s) {
                            let sr = Rect::from_min_size(
                                pos2(tr.left() + (s as f32) * sw, tr.top()),
                                vec2(sw.max(1.5), tr.height()),
                            );
                            p.rect_filled(sr, 0.0, col);
                        }
                    }
                    let nx = tr.left() + now_frac * tr.width();
                    p.line_segment(
                        [pos2(nx, tr.top()), pos2(nx, tr.bottom())],
                        Stroke::new(2.0_f32, Color32::from_rgba_unmultiplied(0xf5, 0xf4, 0xef, 180)),
                    );
                });
            }

            // Time axis
            ui.add_space(3.0);
            ui.horizontal(|ui| {
                ui.add_space(label_w + gap_x);
                let (ax, _) = ui.allocate_exact_size(vec2(track_w, 14.0), Sense::hover());
                let p = ui.painter();
                for (hr, lbl) in [(0, "12 AM"), (6, "6 AM"), (12, "12 PM"), (18, "6 PM")] {
                    let x = ax.left() + ((hr as f32) / 24.0) * ax.width();
                    p.text(
                        pos2(x, ax.center().y),
                        if hr == 0 {
                            egui::Align2::LEFT_CENTER
                        } else {
                            egui::Align2::CENTER_CENTER
                        },
                        lbl,
                        FontId::proportional(10.0),
                        MUTED,
                    );
                }
            });
            if flanes.is_empty() {
                ui.label(RichText::new("No chats yet today").size(11.5).color(MUTED));
            }
        } else {
            let tks = nice_ticks(most.max(1) as f64);
            let top = tks.last().copied().unwrap_or(1.0).max(1.0);
            let chart_h = 148.0;
            let xax_h = 18.0;
            let yax_w = 34.0;
            let (full_rect, resp) =
                ui.allocate_exact_size(vec2(ui.available_width(), chart_h + xax_h), Sense::hover());
            let painter = ui.painter();
            let plot_rect = Rect::from_min_max(
                pos2(full_rect.left() + yax_w, full_rect.top() + 4.0),
                pos2(full_rect.right() - 4.0, full_rect.top() + chart_h),
            );
            for &tv in &tks {
                let y = plot_rect.bottom() - ((tv / top) as f32) * plot_rect.height();
                painter.text(
                    pos2(plot_rect.left() - 6.0, y),
                    egui::Align2::RIGHT_CENTER,
                    format!("{}", tv.round() as u64),
                    FontId::proportional(10.0),
                    MUTED,
                );
                painter.line_segment(
                    [pos2(plot_rect.left(), y), pos2(plot_rect.right(), y)],
                    Stroke::new(0.5_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 12)),
                );
            }
            let n = r.ds.len().max(1);
            let every = (n / 5).max(1);
            let sw = plot_rect.width() / (n as f32);
            let bw = (sw * 0.72).max(1.5);
            let mut tip: Option<String> = None;
            let bar_col = hsl_to_color32(199.0, 85.0, 58.0);
            for (i, d) in r.ds.iter().enumerate() {
                let cx = plot_rect.left() + (i as f32 + 0.5) * sw;
                let bh = ((d.p as f64 / top) as f32) * plot_rect.height();
                let col_hit = Rect::from_min_max(
                    pos2(plot_rect.left() + (i as f32) * sw, plot_rect.top()),
                    pos2(plot_rect.left() + ((i + 1) as f32) * sw, plot_rect.bottom()),
                );
                if bh > 0.2 {
                    let br = Rect::from_min_max(
                        pos2(cx - bw * 0.5, plot_rect.bottom() - bh),
                        pos2(cx + bw * 0.5, plot_rect.bottom()),
                    );
                    painter.rect_filled(
                        br,
                        CornerRadius {
                            nw: 2,
                            ne: 2,
                            sw: 0,
                            se: 0,
                        },
                        bar_col,
                    );
                }
                if let Some(hp) = resp.hover_pos() {
                    if col_hit.contains(hp) {
                        tip = Some(format!(
                            "{} — {} at once",
                            format_short_date(parse_ymd(&d.d)),
                            d.p
                        ));
                    }
                }
                if i % every == 0 {
                    painter.text(
                        pos2(cx, plot_rect.bottom() + 9.0),
                        egui::Align2::CENTER_CENTER,
                        format_short_date(parse_ymd(&d.d)),
                        FontId::proportional(10.0),
                        MUTED,
                    );
                }
            }
            if let Some(t) = tip {
                resp.on_hover_text(t);
            }
        }

        ui.add_space(4.0);
        ui.label(
            RichText::new(format!(
                "Record: {} chats at once ({}).",
                data.base.record.n,
                format_record_datetime(&data.base.record.at)
            ))
            .size(11.0)
            .color(MUTED),
        );
    }

    fn draw_footer(&mut self, ui: &mut egui::Ui, data: &MergedData, r: &RangedStats) {
        ui.add_space(4.0);
        let sep_y = ui.cursor().top();
        ui.painter().line_segment(
            [
                pos2(ui.min_rect().left(), sep_y),
                pos2(ui.min_rect().left() + ui.available_width(), sep_y),
            ],
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 16)),
        );
        ui.add_space(5.0);

        let lines = fun_lines(data, r);
        let idx = self.fun_idx % lines.len();
        let left_str = lines[idx].clone();
        let ts = if data.base.computed.len() >= 19 {
            &data.base.computed[11..19]
        } else {
            ""
        };
        let right_str = format!("{} files · {}ms · {}", data.base.files, data.base.rust_ms, ts);

        ui.horizontal(|ui| {
            let right_w = 186.0;
            let left_w = (ui.available_width() - right_w - 8.0).max(80.0);
            let lresp = ui
                .allocate_ui_with_layout(
                    vec2(left_w, 16.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.add(
                            egui::Label::new(RichText::new(&left_str).size(10.8).color(MUTED))
                                .truncate()
                                .sense(Sense::click()),
                        )
                    },
                )
                .inner;
            if lresp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if lresp.clicked() {
                self.fun_idx = self.fun_idx.wrapping_add(1);
            }
            lresp.on_hover_text("Click for another");

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(right_str).size(10.5).monospace().color(FAINT));
            });
        });
    }
}

impl eframe::App for StatsApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Parent PID watchdog (close cleanly if parent process exits)
        if let Some(ppid) = self.parent_pid {
            if self.last_parent_check.elapsed() >= Duration::from_millis(300) {
                self.last_parent_check = Instant::now();
                if !is_pid_alive(ppid) {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                    return;
                }
            }
        }

        // Persist window position when dragged (debounced 0.8s)
        if self.last_pos_check.elapsed() >= Duration::from_millis(800) {
            self.last_pos_check = Instant::now();
            if let Some(outer) = ctx.input(|i| i.viewport().outer_rect) {
                let cur = (outer.min.x.round() as i32, outer.min.y.round() as i32);
                if self.last_saved_pos != Some(cur) && cur.0 >= -50 && cur.1 >= -50 {
                    self.last_saved_pos = Some(cur);
                    save_pos(&self.base_dir, outer.min.x, outer.min.y);
                }
            }
        }

        let data = self.shared.lock().map(|g| g.clone()).unwrap_or_default();
        let clock = data
            .local
            .as_ref()
            .map(|l| l.clock.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                if data.base.computed.len() >= 19 {
                    data.base.computed[11..19].to_string()
                } else {
                    String::new()
                }
            });

        let mut measured_h = BAR_H + 2.0;

        egui::CentralPanel::default()
            .frame(Frame::new().fill(Color32::TRANSPARENT).inner_margin(Margin::same(1)))
            .show(ctx, |ui| {
                let outer_r = CornerRadius::same(16);
                let shell = Frame::new()
                    .fill(PAGE_BG)
                    .corner_radius(outer_r)
                    .inner_margin(Margin::ZERO)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing = Vec2::ZERO;
                        self.draw_title_bar(ctx, ui, &data, &clock);

                        if !self.collapsed {
                            Frame::new()
                                .fill(Color32::TRANSPARENT)
                                .inner_margin(Margin::symmetric(8, 8))
                                .show(ui, |ui| {
                                    Frame::new()
                                        .fill(CARD_BG)
                                        .stroke(Stroke::new(
                                            1.0_f32,
                                            Color32::from_rgba_unmultiplied(255, 255, 255, 24),
                                        ))
                                        .corner_radius(CornerRadius::same(12))
                                        .inner_margin(Margin::symmetric(12, 10))
                                        .show(ui, |ui| {
                                            ui.spacing_mut().item_spacing.y = 8.0;

                                            // Row 1: Tabs + Time ranges
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = 2.0;
                                                if Self::seg_button(
                                                    ui,
                                                    "Overview",
                                                    self.tab == Tab::Overview,
                                                    false,
                                                ) {
                                                    self.tab = Tab::Overview;
                                                }
                                                if Self::seg_button(
                                                    ui,
                                                    "Models",
                                                    self.tab == Tab::Models,
                                                    false,
                                                ) {
                                                    self.tab = Tab::Models;
                                                }
                                                if Self::seg_button(
                                                    ui,
                                                    "Parallel",
                                                    self.tab == Tab::Parallel,
                                                    false,
                                                ) {
                                                    self.tab = Tab::Parallel;
                                                }

                                                ui.with_layout(
                                                    Layout::right_to_left(Align::Center),
                                                    |ui| {
                                                        ui.spacing_mut().item_spacing.x = 2.0;
                                                        if Self::seg_button(
                                                            ui,
                                                            "Today",
                                                            self.range == TimeRange::Today,
                                                            false,
                                                        ) {
                                                            self.range = TimeRange::Today;
                                                        }
                                                        if Self::seg_button(
                                                            ui,
                                                            "7d",
                                                            self.range == TimeRange::Days7,
                                                            false,
                                                        ) {
                                                            self.range = TimeRange::Days7;
                                                        }
                                                        if Self::seg_button(
                                                            ui,
                                                            "30d",
                                                            self.range == TimeRange::Days30,
                                                            false,
                                                        ) {
                                                            self.range = TimeRange::Days30;
                                                        }
                                                        if Self::seg_button(
                                                            ui,
                                                            "All",
                                                            self.range == TimeRange::All,
                                                            false,
                                                        ) {
                                                            self.range = TimeRange::All;
                                                        }
                                                    },
                                                );
                                            });

                                            // Row 2: Source filters (compact wrapped) + 1:1 Live clock
                                            ui.horizontal_wrapped(|ui| {
                                                ui.spacing_mut().item_spacing = vec2(2.0, 3.0);
                                                let pills: [(&str, SrcFilter); 9] = [
                                                    ("All", SrcFilter::All),
                                                    ("AG", SrcFilter::Ag),
                                                    ("DSH", SrcFilter::Dsh),
                                                    ("DeepAI", SrcFilter::DeepAi),
                                                    ("Claude", SrcFilter::Claude),
                                                    ("Cursor", SrcFilter::Cursor),
                                                    ("Manus", SrcFilter::Manus),
                                                    ("Grok", SrcFilter::Grok),
                                                    ("Local", SrcFilter::Local),
                                                ];
                                                for (lbl, flt) in pills {
                                                    if Self::seg_button(ui, lbl, self.src_filter == flt, true) {
                                                        self.src_filter = flt;
                                                    }
                                                }
                                                let (dr, _) = ui.allocate_exact_size(
                                                    vec2(8.0, 14.0),
                                                    Sense::hover(),
                                                );
                                                ui.painter().circle_filled(dr.center(), 3.2, GREEN);
                                                ui.label(
                                                    RichText::new(format!("1:1 · {}", clock))
                                                        .size(10.2)
                                                        .monospace()
                                                        .color(MUTED),
                                                );
                                            });

                                            let ranged =
                                                compute_ranged(&data, self.range, self.src_filter);
                                            match self.tab {
                                                Tab::Overview => {
                                                    self.draw_kpi_tiles(ui, &data, &ranged);
                                                    self.draw_local_live_card(ui, &data);
                                                    self.draw_grok_live_card(ui, &data);
                                                    self.draw_heatmap(ui, &data);
                                                    self.draw_top_chats(ui, &data);
                                                }
                                                Tab::Models => {
                                                    self.draw_models_tab(ui, &data, &ranged);
                                                }
                                                Tab::Parallel => {
                                                    self.draw_local_live_card(ui, &data);
                                                    self.draw_parallel_tab(ui, &data, &ranged);
                                                }
                                            }
                                            self.draw_footer(ui, &data, &ranged);
                                        });
                                });
                        }
                    });
                // Crisp continuous 1px anti-aliased rounded glass outline around the entire outer shell
                ui.painter().rect_stroke(
                    shell.response.rect,
                    outer_r,
                    Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 36)),
                    egui::StrokeKind::Inside,
                );
                measured_h = shell.response.rect.height() + 2.0;
            });

        // Auto-fit window height cleanly to content (capped to screen work height)
        let (_, sh) = screen_size();
        let target_h = if self.collapsed {
            BAR_H + 2.0
        } else {
            measured_h.ceil().clamp(BAR_H + 82.0, (sh - 60.0).max(400.0))
        };
        if (target_h - self.last_height).abs() >= 2.0 {
            self.last_height = target_h;
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(WIN_W, target_h)));
        }

        // Keep 1:1 smooth clock ticking at low CPU
        ctx.request_repaint_after(Duration::from_millis(500));
    }
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    if let Ok(bytes) = fs::read(r"C:\Windows\Fonts\segoeui.ttf") {
        fonts
            .font_data
            .insert("segoeui".to_owned(), Arc::new(egui::FontData::from_owned(bytes)));
        fonts
            .families
            .entry(egui::FontFamily::Proportional)
            .or_default()
            .insert(0, "segoeui".to_owned());
    }
    if let Ok(bytes) = fs::read(r"C:\Windows\Fonts\msjh.ttc") {
        fonts
            .font_data
            .insert("msjh".to_owned(), Arc::new(egui::FontData::from_owned(bytes)));
        let fam = fonts
            .families
            .entry(egui::FontFamily::Proportional)
            .or_default();
        let pos = if fam.first().map(|s| s.as_str()) == Some("segoeui") {
            1
        } else {
            0
        };
        fam.insert(pos, "msjh".to_owned());
        fonts
            .families
            .entry(egui::FontFamily::Monospace)
            .or_default()
            .push("msjh".to_owned());
    }
    ctx.set_fonts(fonts);
}

fn apply_visuals(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = Color32::TRANSPARENT;
    v.window_fill = BAR_BG;
    v.window_stroke = Stroke::new(1.0_f32, LINE);
    v.override_text_color = Some(TXT);
    ctx.set_visuals(v);
}
