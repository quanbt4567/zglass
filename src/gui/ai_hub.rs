//! Dedicated Full-Workspace AI Hub tab (`Tab AI ✨`) with query-aware context ranking,
//! deep SQLite full-history retrieval, real-time SSE token streaming, customizable personas,
//! editable action cards, and 13 directly executable ZGlass actions.

use super::theme::{lucide, ThemePalette};
use super::{
    advance_thread_read_point, fold_vn_search, GuiEvent, SettingsTab, WorkerCmd, ZaloGuiApp,
    WORKER_TX,
};
use chrono::{Datelike, Local, NaiveDateTime, NaiveTime, TimeZone};
use eframe::egui::{
    self, Align, Color32, CursorIcon, Layout, Margin, RichText, Rounding, Sense, Stroke, Vec2,
};

/// One executable action card attached to an AI Hub reply.
#[derive(Debug, Clone)]
pub(super) struct AiHubActionCard {
    pub action: crate::llm::AiHubAction,
    pub executed: bool,
}

/// One message turn rendered inside the AI Hub conversation view.
#[derive(Debug, Clone)]
pub(super) struct AiHubChatEntry {
    pub is_user: bool,
    pub text: String,
    pub meta: String,
    pub actions: Vec<AiHubActionCard>,
}

/// Live counts of what the AI Hub can currently inspect across ZGlass.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct AiWorkspaceStats {
    pub total_threads: usize,
    pub visible_threads: usize,
    pub unread_threads: usize,
    pub unread_messages: usize,
    pub pinned_threads: usize,
    pub group_threads: usize,
    pub scheduled_count: usize,
    pub saved_count: usize,
    pub transcript_threads: usize,
}

/// Format local date, weekday, and time so AI calculates relative deadlines accurately.
fn format_local_datetime_now() -> String {
    let now = Local::now();
    let weekday = match now.weekday() {
        chrono::Weekday::Mon => "Thứ Hai",
        chrono::Weekday::Tue => "Thứ Ba",
        chrono::Weekday::Wed => "Thứ Tư",
        chrono::Weekday::Thu => "Thứ Năm",
        chrono::Weekday::Fri => "Thứ Sáu",
        chrono::Weekday::Sat => "Thứ Bảy",
        chrono::Weekday::Sun => "Chủ Nhật",
    };
    format!(
        "{weekday}, {:02}/{:02}/{:04} {:02}:{:02}",
        now.day(),
        now.month(),
        now.year(),
        now.format("%H"),
        now.format("%M"),
    )
}

/// Resolve an optional `at_time` (`"HH:MM"` or `"YYYY-MM-DD HH:MM"`) or `delay_minutes` into a Unix timestamp.
fn resolve_scheduled_unix_ts(at_time: Option<&str>, delay_minutes: u64, now_ts: i64) -> i64 {
    if let Some(raw) = at_time.map(str::trim).filter(|s| !s.is_empty()) {
        for fmt in ["%Y-%m-%d %H:%M", "%d/%m/%Y %H:%M", "%Y-%m-%d %H:%M:%S"] {
            if let Ok(ndt) = NaiveDateTime::parse_from_str(raw, fmt) {
                if let Some(dt) = Local.from_local_datetime(&ndt).earliest() {
                    let ts = dt.timestamp();
                    if ts > now_ts + 30 {
                        return ts;
                    }
                }
            }
        }
        if let Ok(nt) = NaiveTime::parse_from_str(raw, "%H:%M") {
            let today = Local::now().date_naive();
            let cand = today.and_time(nt);
            if let Some(dt) = Local.from_local_datetime(&cand).earliest() {
                let ts = dt.timestamp();
                if ts > now_ts + 30 {
                    return ts;
                }
            }
            if let Some(tomorrow) = today.succ_opt() {
                let cand_tmr = tomorrow.and_time(nt);
                if let Some(dt) = Local.from_local_datetime(&cand_tmr).earliest() {
                    return dt.timestamp();
                }
            }
        }
    }
    now_ts + (delay_minutes.max(1) as i64) * 60
}

/// Extract meaningful search keywords from a user prompt (dropping common Vietnamese/English stopwords).
fn extract_prompt_search_keywords(prompt: &str) -> Vec<String> {
    const STOPWORDS: &[&str] = &[
        "toi", "minh", "ban", "cho", "giup", "hay", "nho", "xem", "tim", "kiem", "tin", "nhan",
        "hoi", "thoai", "nhom", "chat", "zalo", "zglass", "nay", "kia", "trong", "cua", "voi",
        "cac", "nhung", "mot", "nhieu", "het", "tat", "ca", "chua", "doc", "da", "roi", "khong",
        "co", "la", "duoc", "ve", "lai", "ra", "vao", "len", "xuong", "den", "tu", "theo", "nhu",
        "nao", "sao", "gi", "ai", "dau", "luc", "khi", "neu", "thi", "va", "hoac", "nhung", "ma",
        "de", "biet", "gui", "soan", "tom", "tat", "liet", "ke", "viec", "can", "lam", "bao",
        "cao", "di", "nhe", "nha", "a", "oi", "the", "that", "qua", "gan", "day", "moi", "nhat",
        "the", "and", "for", "with", "from", "this", "that", "find", "show", "all", "please",
    ];
    let mut out = Vec::new();
    for raw in prompt.split(|c: char| !c.is_alphanumeric() && c != '_' && c != '-') {
        let trimmed = raw.trim();
        if trimmed.chars().count() < 2 {
            continue;
        }
        let folded = fold_vn_search(trimmed);
        if folded.len() < 2 || STOPWORDS.contains(&folded.as_str()) {
            continue;
        }
        if !out.iter().any(|existing: &String| fold_vn_search(existing) == folded) {
            out.push(trimmed.to_string());
            if out.len() >= 6 {
                break;
            }
        }
    }
    out
}

/// Run a fast off-UI-thread deep SQLite history search for prompt keywords across all synced chats.
fn search_sqlite_context_for_prompt(
    uin: &str,
    prompt: &str,
    thread_names: &[(String, String)],
    focus_thread_id: Option<&str>,
) -> String {
    let keywords = extract_prompt_search_keywords(prompt);
    if keywords.is_empty() && focus_thread_id.is_none() {
        return String::new();
    }
    let db = crate::store::db_path_for_account(uin);
    let Ok(store) = crate::store::MessageStore::open(&db) else {
        return String::new();
    };
    let name_for = |tid: &str| -> String {
        thread_names
            .iter()
            .find(|(id, _)| id == tid)
            .map(|(_, name)| name.clone())
            .unwrap_or_else(|| tid.to_string())
    };
    let mut out = String::new();
    let mut seen_ids: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut total_hits = 0usize;

    if let Some(ftid) = focus_thread_id {
        if let Ok(rows) = store.messages_for_all(ftid) {
            let start = rows.len().saturating_sub(45);
            let slice = &rows[start..];
            if !slice.is_empty() {
                out.push_str(&format!(
                    "\nLỊCH SỬ SQLITE SÂU CỦA HỘI THOẠI ĐANG TẬP TRUNG ({} [id={}]):\n",
                    name_for(ftid),
                    ftid
                ));
                for r in slice {
                    let body: String = r.text.replace('\n', " ").chars().take(200).collect();
                    if body.trim().is_empty() {
                        continue;
                    }
                    let t_str = crate::clock::message_time(crate::clock::normalize_ts_ms(r.ts));
                    let sender = if r.sender_name.trim().is_empty() {
                        if r.is_outgoing { "Bạn" } else { "Thành viên" }
                    } else {
                        r.sender_name.trim()
                    };
                    out.push_str(&format!("  - [{t_str}] {sender}: {body}\n"));
                    seen_ids.insert(r.msg_id.clone());
                }
            }
        }
    }

    if !keywords.is_empty() {
        let mut matched_lines = Vec::new();
        for kw in keywords.iter().take(4) {
            let sq = crate::store::SearchQuery {
                words: vec![kw.clone()],
                ..Default::default()
            };
            if let Ok(hits) = store.search_messages_advanced(&sq, 10) {
                for m in hits {
                    if total_hits >= 25 || !seen_ids.insert(m.msg_id.clone()) {
                        continue;
                    }
                    let body: String = m.text.replace('\n', " ").chars().take(200).collect();
                    if body.trim().is_empty() {
                        continue;
                    }
                    let t_str = crate::clock::message_time(crate::clock::normalize_ts_ms(m.ts));
                    let sender = if m.sender_name.trim().is_empty() {
                        if m.is_outgoing { "Bạn" } else { "Thành viên" }
                    } else {
                        m.sender_name.trim()
                    };
                    let tname = name_for(&m.thread_id);
                    matched_lines.push(format!(
                        "  - [{tname} | id={} | {t_str}] {sender}: {body}\n",
                        m.thread_id
                    ));
                    total_hits += 1;
                }
            }
        }
        if !matched_lines.is_empty() {
            out.push_str("\nKẾT QUẢ TÌM KIẾM SÂU TRONG TOÀN BỘ LỊCH SỬ SQLITE:\n");
            for line in matched_lines {
                out.push_str(&line);
            }
        }
    }
    out
}

impl ZaloGuiApp {
    /// Summarize the entire ZGlass workspace for the Full-Workspace AI Hub, boosting threads
    /// explicitly mentioned in `query_hint` or selected as focus thread.
    pub(super) fn build_ai_workspace_snapshot_for_query(
        &self,
        scope: crate::llm::AiHubScope,
        query_hint: Option<&str>,
    ) -> (String, AiWorkspaceStats) {
        let mut stats = AiWorkspaceStats {
            total_threads: self.threads.len(),
            scheduled_count: self.scheduled_items.len(),
            saved_count: self.saved_items.len(),
            ..Default::default()
        };

        let selected_tid = self
            .ai_hub_focus_thread_id
            .clone()
            .or_else(|| {
                self.threads
                    .get(self.selected_thread_index)
                    .map(|t| t.id.clone())
            })
            .unwrap_or_default();

        let folded_query = query_hint.map(fold_vn_search).unwrap_or_default();

        let is_pinned = |t: &crate::chat::Thread| {
            t.presentation.pinned
                || self.settings.pinned_threads.contains(&t.id)
                || crate::chat::is_pinned_in_list(&t.id, t.is_group, &self.settings.pinned_threads)
        };

        for t in &self.threads {
            let unread = self.unread_counts.get(&t.id).copied().unwrap_or(0);
            if unread > 0 || t.unread.marked_unread {
                stats.unread_threads += 1;
                stats.unread_messages += unread.max(1);
            }
            if is_pinned(t) {
                stats.pinned_threads += 1;
            }
            if t.is_group {
                stats.group_threads += 1;
            }
        }

        let thread_matches_query = |t: &crate::chat::Thread| -> bool {
            if folded_query.is_empty() {
                return false;
            }
            let tname = fold_vn_search(&t.name);
            if tname.len() >= 3 && folded_query.contains(&tname) {
                return true;
            }
            tname
                .split_whitespace()
                .filter(|w| w.len() >= 3)
                .any(|w| folded_query.contains(w))
        };

        let mut indexed: Vec<(usize, &crate::chat::Thread, usize, bool, bool, bool)> = self
            .threads
            .iter()
            .enumerate()
            .filter_map(|(idx, t)| {
                if self.settings.hidden_threads.contains(&t.id) {
                    return None;
                }
                let unread = self.unread_counts.get(&t.id).copied().unwrap_or(0);
                let pinned = is_pinned(t);
                let archived = self.is_thread_archived(&t.id, t.is_group);
                let q_hit = thread_matches_query(t);
                let matches_scope = if self.ai_hub_focus_thread_id.is_some() {
                    t.id == selected_tid
                } else {
                    match scope {
                        crate::llm::AiHubScope::All => true,
                        crate::llm::AiHubScope::Unread => unread > 0 || t.unread.marked_unread,
                        crate::llm::AiHubScope::Pinned => pinned,
                        crate::llm::AiHubScope::Groups => t.is_group,
                        crate::llm::AiHubScope::SelectedThread => t.id == selected_tid,
                    }
                };
                if matches_scope || q_hit {
                    Some((idx, t, unread, pinned, archived, q_hit))
                } else {
                    None
                }
            })
            .collect();

        indexed.sort_by(|a, b| {
            let a_focus = a.1.id == selected_tid;
            let b_focus = b.1.id == selected_tid;
            b.5.cmp(&a.5)
                .then_with(|| b_focus.cmp(&a_focus))
                .then_with(|| (b.2 > 0).cmp(&(a.2 > 0)))
                .then_with(|| b.3.cmp(&a.3))
                .then_with(|| {
                    let ats = a.1.messages.last().map(|m| m.ts).unwrap_or(0);
                    let bts = b.1.messages.last().map(|m| m.ts).unwrap_or(0);
                    bts.cmp(&ats)
                })
        });

        stats.visible_threads = indexed.len();

        let mut out = String::with_capacity(16_384);
        let account_name = if self.user_name.trim().is_empty() {
            "Chủ tài khoản Zalo"
        } else {
            self.user_name.trim()
        };
        let wp_label = if self.settings.global_wallpaper_path.trim().is_empty() {
            "Mặc định".to_string()
        } else {
            Self::BUILTIN_LIQUID_WALLPAPERS
                .iter()
                .find(|(k, _, _)| *k == self.settings.global_wallpaper_path.trim())
                .map(|(_, l, _)| format!("Liquid Glass · {l}"))
                .unwrap_or_else(|| self.settings.global_wallpaper_path.clone())
        };
        let focus_desc = self
            .ai_hub_focus_thread_id
            .as_deref()
            .and_then(|fid| self.threads.iter().find(|t| t.id == fid))
            .map(|t| format!("Tập trung: {}", t.name))
            .unwrap_or_else(|| scope.label().to_string());
        out.push_str(&format!(
            "THỜI GIAN HIỆN TẠI: {}\nTÀI KHOẢN: {} | Phạm vi đọc: {}\nTỔNG QUAN: {} hội thoại ({} nhóm) · {} hội thoại chưa đọc ({} tin) · {} đã ghim · {} hẹn giờ · {} tin đã lưu | Hình nền chung: {}\n\n",
            format_local_datetime_now(),
            account_name,
            focus_desc,
            stats.total_threads,
            stats.group_threads,
            stats.unread_threads,
            stats.unread_messages,
            stats.pinned_threads,
            stats.scheduled_count,
            stats.saved_count,
            wp_label,
        ));

        out.push_str("DANH SÁCH HỘI THOẠI (tối đa 80 mục ưu tiên):\n");
        for (_, t, unread, pinned, archived, _) in indexed.iter().take(80) {
            let kind = if t.is_group { "nhóm" } else { "cá nhân" };
            let mut flags = Vec::new();
            if t.id == selected_tid {
                flags.push("đang chọn");
            }
            if *pinned {
                flags.push("đã ghim");
            }
            if *archived {
                flags.push("mục Khác");
            }
            if t.presentation.muted {
                flags.push("đã tắt thông báo");
            }
            if *unread > 0 {
                flags.push("chưa đọc");
            }
            let last_preview = t
                .messages
                .last()
                .map(|m| {
                    let body: String = m.text.replace('\n', " ").chars().take(84).collect();
                    format!("{} ({}): {}", m.sender, m.time, body)
                })
                .unwrap_or_else(|| t.preview.replace('\n', " "));
            out.push_str(&format!(
                "- [id={} | is_group={}] {} ({}{}) | chưa đọc: {} | tin cuối: {}\n",
                t.id,
                t.is_group,
                t.name,
                kind,
                if flags.is_empty() {
                    String::new()
                } else {
                    format!(", {}", flags.join(", "))
                },
                unread,
                last_preview
            ));
        }

        let focused_single = self.ai_hub_focus_thread_id.is_some()
            || matches!(scope, crate::llm::AiHubScope::SelectedThread);
        let max_transcript_threads = if focused_single { 3 } else { 18 };
        out.push_str("\nCHI TIẾT TIN NHẮN & THÔNG TIN GẦN ĐÂY:\n");
        let mut chars_used = out.len();
        const MAX_SNAPSHOT_CHARS: usize = 32_000;
        for (_, t, unread, pinned, _, q_hit) in indexed.iter().take(max_transcript_threads) {
            if t.messages.is_empty() || chars_used >= MAX_SNAPSHOT_CHARS {
                continue;
            }
            stats.transcript_threads += 1;
            let header = format!(
                "\n### {} [id={} | is_group={} | chưa đọc={} | ghim={} | tắt_tb={}]\n",
                t.name, t.id, t.is_group, unread, pinned, t.presentation.muted
            );
            out.push_str(&header);
            chars_used += header.len();

            if t.is_group {
                let members = self
                    .group_members_map
                    .get(&t.id)
                    .map(Vec::as_slice)
                    .unwrap_or(&t.presentation.members);
                if !members.is_empty() {
                    let names: Vec<&str> = members
                        .iter()
                        .take(15)
                        .map(|m| m.name.trim())
                        .filter(|n| !n.is_empty())
                        .collect();
                    if !names.is_empty() {
                        let mline = format!(
                            "  [Thành viên ({})]: {}\n",
                            members.len(),
                            names.join(", ")
                        );
                        out.push_str(&mline);
                        chars_used += mline.len();
                    }
                }
            }

            if let Some(pins) = self.board_pins_by_thread.get(&t.id) {
                for pin in pins.iter().take(4) {
                    let p_body: String = pin.title.replace('\n', " ").chars().take(140).collect();
                    if !p_body.trim().is_empty() {
                        let line = format!("  [Tin ghim]: {}\n", p_body);
                        out.push_str(&line);
                        chars_used += line.len();
                    }
                }
            }

            let per_thread_limit = if focused_single || *q_hit || t.id == selected_tid {
                40
            } else {
                12
            };
            let start_idx = t.messages.len().saturating_sub(per_thread_limit);
            for m in &t.messages[start_idx..] {
                if chars_used >= MAX_SNAPSHOT_CHARS {
                    break;
                }
                let mut body: String = m.text.replace('\n', " ").chars().take(220).collect();
                if let Some(url) = m.link_url.as_deref().filter(|u| !u.is_empty()) {
                    if !body.contains(url) {
                        body.push_str(&format!(" [link/file: {url}]"));
                    }
                }
                if body.trim().is_empty() {
                    continue;
                }
                let line = format!("  - [{}] {}: {}\n", m.time, m.sender, body);
                out.push_str(&line);
                chars_used += line.len();
            }
        }

        if !self.scheduled_items.is_empty() && chars_used < MAX_SNAPSHOT_CHARS + 1600 {
            out.push_str("\nTIN NHẮN ĐANG HẸN GIỜ:\n");
            for s in self.scheduled_items.iter().take(15) {
                let txt: String = s.text.replace('\n', " ").chars().take(120).collect();
                out.push_str(&format!(
                    "- tới {} [id={}]: \"{}\" lúc {}\n",
                    s.thread_name,
                    s.thread_id,
                    txt,
                    crate::scheduler::format_schedule_time(s.deliver_at)
                ));
            }
        }

        if !self.saved_items.is_empty() && chars_used < MAX_SNAPSHOT_CHARS + 2800 {
            out.push_str("\nTIN NHẮN ĐÃ LƯU / ĐÁNH DẤU:\n");
            for item in self.saved_items.iter().take(15) {
                let preview: String = item.text.replace('\n', " ").chars().take(120).collect();
                out.push_str(&format!(
                    "- [{}] {}: {}\n",
                    item.thread_name, item.sender_name, preview
                ));
            }
        }

        (out, stats)
    }

    /// Dispatch a Full-Workspace AI Hub prompt off the UI thread with SQLite deep search + live SSE streaming.
    pub(super) fn trigger_ai_hub_send(&mut self, ctx: &egui::Context, prompt: String) {
        let clean = prompt.trim().to_string();
        if clean.is_empty() {
            return;
        }
        if self.ai_hub_loading {
            self.show_toast("⏳ Trợ lý AI Toàn Cục đang xử lý yêu cầu trước đó…");
            return;
        }
        let ep = crate::llm::UnifiedProvider::from_settings(
            &self.settings.llm_base_url,
            &self.settings.llm_api_key,
            &self.settings.llm_model,
        )
        .ep;

        let history: Vec<crate::llm::AiHubHistoryTurn> = self
            .ai_hub_messages
            .iter()
            .map(|m| crate::llm::AiHubHistoryTurn {
                is_user: m.is_user,
                text: m.text.clone(),
            })
            .collect();

        let (base_snapshot, stats) =
            self.build_ai_workspace_snapshot_for_query(self.ai_hub_scope, Some(&clean));
        let focus_name = self
            .ai_hub_focus_thread_id
            .as_deref()
            .and_then(|fid| self.threads.iter().find(|t| t.id == fid))
            .map(|t| t.name.clone());
        let scope_meta = if let Some(fname) = focus_name {
            format!("Tập trung: {fname} · {}", self.ai_hub_persona.label())
        } else {
            format!(
                "{} ({} hội thoại) · {}",
                self.ai_hub_scope.label(),
                stats.visible_threads,
                self.ai_hub_persona.label()
            )
        };
        self.ai_hub_messages.push(AiHubChatEntry {
            is_user: true,
            text: clean.clone(),
            meta: scope_meta,
            actions: Vec::new(),
        });
        self.ai_hub_loading = true;
        self.ai_hub_streaming_text.clear();
        self.ai_hub_error = None;

        let uin = self.user_uin.clone();
        let thread_names: Vec<(String, String)> = self
            .threads
            .iter()
            .map(|t| (t.id.clone(), t.name.clone()))
            .collect();
        let focus_tid = self.ai_hub_focus_thread_id.clone();
        let persona = self.ai_hub_persona;
        let tx = self.event_tx.clone();
        let ctx_clone = ctx.clone();
        std::thread::spawn(move || {
            let mut full_snapshot = base_snapshot;
            let sqlite_extra =
                search_sqlite_context_for_prompt(&uin, &clean, &thread_names, focus_tid.as_deref());
            if !sqlite_extra.is_empty() {
                full_snapshot.push_str(&sqlite_extra);
            }
            let result = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(rt) => rt.block_on(async {
                    let tx_stream = tx.clone();
                    let ctx_stream = ctx_clone.clone();
                    crate::llm::run_ai_hub_turn_streaming(
                        &ep,
                        &full_snapshot,
                        &history,
                        &clean,
                        persona,
                        move |delta| {
                            let _ = tx_stream.send(GuiEvent::AiHubStreamDelta(delta.to_string()));
                            ctx_stream.request_repaint();
                        },
                    )
                    .await
                    .map_err(|e| e.to_string())
                }),
                Err(e) => Err(format!("Không thể khởi tạo runtime AI: {e}")),
            };
            let _ = tx.send(GuiEvent::AiHubFinished(result));
            ctx_clone.request_repaint();
        });
    }

    /// Resolve a thread index by exact ID, canonical group ID, or Vietnamese-folded name match.
    fn resolve_ai_hub_thread_index(&self, thread_id: &str, thread_name: &str) -> Option<usize> {
        let tid = thread_id.trim();
        if !tid.is_empty() {
            let tid_canon = crate::chat::canonical_group_id(tid);
            if let Some(idx) = self.threads.iter().position(|t| {
                t.id == tid || (t.is_group && crate::chat::canonical_group_id(&t.id) == tid_canon)
            }) {
                return Some(idx);
            }
        }
        let name_low = thread_name.trim().to_lowercase();
        let name_folded = fold_vn_search(thread_name.trim());
        if !name_low.is_empty() {
            if let Some(idx) = self
                .threads
                .iter()
                .position(|t| t.name.to_lowercase() == name_low || fold_vn_search(&t.name) == name_folded)
            {
                return Some(idx);
            }
            if let Some(idx) = self.threads.iter().position(|t| {
                t.name.to_lowercase().contains(&name_low)
                    || (!name_folded.is_empty() && fold_vn_search(&t.name).contains(&name_folded))
            }) {
                return Some(idx);
            }
        }
        None
    }

    /// Execute one user-confirmed AI Hub action directly on ZGlass state and backend worker.
    pub(super) fn execute_ai_hub_action(
        &mut self,
        ctx: &egui::Context,
        action: &crate::llm::AiHubAction,
        insert_draft_only: bool,
    ) -> bool {
        match action {
            crate::llm::AiHubAction::OpenThread {
                thread_id,
                thread_name,
            } => {
                if let Some(idx) = self.resolve_ai_hub_thread_index(thread_id, thread_name) {
                    let target_name = self.threads[idx].name.clone();
                    self.switch_thread_with_draft(idx);
                    self.ai_tab_open = false;
                    self.contacts_view_open = false;
                    self.feed_modal_open = false;
                    self.show_toast(format!("Đã mở hội thoại «{target_name}»"));
                    true
                } else {
                    self.show_toast(format!("⚠️ Không tìm thấy hội thoại «{thread_name}»"));
                    false
                }
            }
            crate::llm::AiHubAction::SendMessage {
                thread_id,
                thread_name,
                is_group,
                text,
            } => {
                let resolved = self.resolve_ai_hub_thread_index(thread_id, thread_name);
                if insert_draft_only {
                    if let Some(idx) = resolved {
                        self.switch_thread_with_draft(idx);
                        self.input_message = text.clone();
                        self.ai_tab_open = false;
                        self.show_toast("Đã mở hội thoại & điền sẵn nội dung để bạn chỉnh sửa");
                        true
                    } else {
                        self.show_toast(format!("⚠️ Không tìm thấy hội thoại «{thread_name}»"));
                        false
                    }
                } else if let Some(idx) = resolved {
                    let tid = self.threads[idx].id.clone();
                    let grp = self.threads[idx].is_group;
                    let name = self.threads[idx].name.clone();
                    if let Some(tx) = WORKER_TX.get() {
                        let _ = tx.send(WorkerCmd::SendMessage {
                            to_id: tid,
                            text: text.clone(),
                            is_group: grp,
                        });
                    }
                    self.show_toast(format!("✅ Đã gửi tin nhắn tới «{name}»"));
                    true
                } else if !thread_id.trim().is_empty() {
                    if let Some(tx) = WORKER_TX.get() {
                        let _ = tx.send(WorkerCmd::SendMessage {
                            to_id: thread_id.clone(),
                            text: text.clone(),
                            is_group: *is_group,
                        });
                    }
                    self.show_toast(format!("✅ Đã gửi tin nhắn tới «{thread_name}»"));
                    true
                } else {
                    self.show_toast(format!("⚠️ Không tìm thấy người nhận «{thread_name}»"));
                    false
                }
            }
            crate::llm::AiHubAction::ScheduleMessage {
                thread_id,
                thread_name,
                is_group,
                text,
                delay_minutes,
                at_time,
            } => {
                let (tid, tname, grp) =
                    if let Some(idx) = self.resolve_ai_hub_thread_index(thread_id, thread_name) {
                        let t = &self.threads[idx];
                        (t.id.clone(), t.name.clone(), t.is_group)
                    } else if !thread_id.trim().is_empty() {
                        (thread_id.clone(), thread_name.clone(), *is_group)
                    } else {
                        self.show_toast(format!("⚠️ Không tìm thấy hội thoại «{thread_name}»"));
                        return false;
                    };
                let now_ts = crate::login::unix_now() as i64;
                let deliver_at = resolve_scheduled_unix_ts(at_time.as_deref(), *delay_minutes, now_ts);
                let db = crate::store::db_path_for_account(&self.user_uin);
                match crate::scheduler::schedule_message(
                    &db, &tid, &tname, grp, text, deliver_at, now_ts,
                ) {
                    Ok(_) => {
                        self.refresh_scheduled_items();
                        self.show_toast(format!(
                            "🕒 Đã hẹn giờ gửi tới «{tname}» lúc {}",
                            crate::scheduler::format_schedule_time(deliver_at)
                        ));
                        true
                    }
                    Err(e) => {
                        self.show_toast(format!("⚠️ Lỗi hẹn giờ: {e}"));
                        false
                    }
                }
            }
            crate::llm::AiHubAction::PinThread {
                thread_id,
                thread_name,
                pin,
            } => {
                let Some(idx) = self.resolve_ai_hub_thread_index(thread_id, thread_name) else {
                    self.show_toast(format!("⚠️ Không tìm thấy hội thoại «{thread_name}»"));
                    return false;
                };
                let tid = self.threads[idx].id.clone();
                let is_group = self.threads[idx].is_group;
                let name = self.threads[idx].name.clone();
                if *pin {
                    if !self.settings.pinned_threads.contains(&tid) {
                        self.settings.pinned_threads.push(tid.clone());
                    }
                } else {
                    self.settings.pinned_threads.retain(|x| x != &tid);
                }
                self.threads[idx].presentation.pinned = *pin;
                self.thread_list_cache = None;
                self.settings.save();
                self.persist_threads_async();
                if let Some(tx) = WORKER_TX.get() {
                    let _ = tx.send(WorkerCmd::PinThread {
                        thread_id: tid,
                        is_group,
                        pin: *pin,
                    });
                }
                self.show_toast(if *pin {
                    format!("📌 Đã ghim hội thoại «{name}»")
                } else {
                    format!("Đã bỏ ghim hội thoại «{name}»")
                });
                true
            }
            crate::llm::AiHubAction::MuteThread {
                thread_id,
                thread_name,
                mute,
                duration_hours,
            } => {
                let Some(idx) = self.resolve_ai_hub_thread_index(thread_id, thread_name) else {
                    self.show_toast(format!("⚠️ Không tìm thấy hội thoại «{thread_name}»"));
                    return false;
                };
                let tid = self.threads[idx].id.clone();
                let is_group = self.threads[idx].is_group;
                let name = self.threads[idx].name.clone();
                let dur_sec: i64 = if !*mute {
                    0
                } else if *duration_hours == 0 {
                    -1
                } else {
                    (*duration_hours as i64) * 3600
                };
                let now_sec = crate::login::unix_now() as i64;
                if *mute {
                    let until_val = if dur_sec > 0 { now_sec + dur_sec } else { -1 };
                    crate::unread::set_muted_thread(
                        &mut self.settings.muted_threads,
                        &tid,
                        is_group,
                        until_val,
                    );
                    self.threads[idx].presentation.muted = true;
                    self.threads[idx].unread.muted = true;
                    self.threads[idx].unread.muted_until = if dur_sec > 0 {
                        Some(now_sec + dur_sec)
                    } else {
                        None
                    };
                } else {
                    crate::unread::clear_muted_thread(
                        &mut self.settings.muted_threads,
                        &tid,
                        is_group,
                    );
                    self.threads[idx].presentation.muted = false;
                    self.threads[idx].unread.muted = false;
                    self.threads[idx].unread.muted_until = None;
                }
                self.threads[idx].unread.settings_fresh = true;
                self.threads[idx].unread.fresh = true;
                self.settings.save();
                self.persist_threads_async();
                if let Some(tx) = WORKER_TX.get() {
                    let _ = tx.send(WorkerCmd::MuteThread {
                        thread_id: tid,
                        is_group,
                        duration_sec: dur_sec,
                        mute: *mute,
                    });
                }
                self.show_toast(if *mute {
                    format!("🔕 Đã tắt thông báo «{name}»")
                } else {
                    format!("🔔 Đã bật lại thông báo «{name}»")
                });
                true
            }
            crate::llm::AiHubAction::MoveCategory {
                thread_id,
                thread_name,
                to_other,
            } => {
                let Some(idx) = self.resolve_ai_hub_thread_index(thread_id, thread_name) else {
                    self.show_toast(format!("⚠️ Không tìm thấy hội thoại «{thread_name}»"));
                    return false;
                };
                let tid = self.threads[idx].id.clone();
                let is_group = self.threads[idx].is_group;
                let name = self.threads[idx].name.clone();
                if *to_other && !self.settings.split_priority_inbox {
                    self.settings.split_priority_inbox = true;
                    self.on_split_priority_inbox_toggled(true, false);
                }
                let (previous_archived, op_seq) =
                    self.begin_archived_thread_toggle(&tid, is_group, *to_other);
                if let Some(tx) = WORKER_TX.get() {
                    let _ = tx.send(WorkerCmd::UpdateArchivedThread {
                        uin: self.user_uin.clone(),
                        activation_gen: crate::account_manager::account_epoch(),
                        thread_id: tid,
                        is_group,
                        archive: *to_other,
                        previous_archived,
                        version: self.archived_state.version,
                        op_seq,
                    });
                }
                self.show_toast(if *to_other {
                    format!("Đã chuyển «{name}» sang mục Khác")
                } else {
                    format!("Đã chuyển «{name}» về mục Ưu tiên")
                });
                true
            }
            crate::llm::AiHubAction::MarkRead { thread_id, label } => {
                let target_indices: Vec<usize> = if let Some(ref tid) = thread_id {
                    self.resolve_ai_hub_thread_index(tid, label)
                        .into_iter()
                        .collect()
                } else {
                    self.threads
                        .iter()
                        .enumerate()
                        .filter(|(_, t)| {
                            self.unread_counts.get(&t.id).copied().unwrap_or(0) > 0
                                || t.unread.marked_unread
                        })
                        .map(|(i, _)| i)
                        .collect()
                };
                if target_indices.is_empty() {
                    self.show_toast("Tất cả hội thoại đã được đọc");
                    return true;
                }
                let mut persist_pairs: Vec<(String, bool, String)> = Vec::new();
                for idx in &target_indices {
                    let t = &mut self.threads[*idx];
                    let tid = t.id.clone();
                    let is_group = t.is_group;
                    self.unread_counts.remove(&tid);
                    self.reaction_unread_counts.remove(&tid);
                    if t.unread.marked_unread {
                        t.unread.marked_unread = false;
                        if let Some(tx) = WORKER_TX.get() {
                            let _ = tx.send(WorkerCmd::MarkThreadUnread {
                                thread_id: tid.clone(),
                                is_group,
                                unread: false,
                            });
                        }
                    }
                    if let Some(mid) = advance_thread_read_point(t) {
                        persist_pairs.push((tid, is_group, mid));
                    }
                }
                for idx in &target_indices {
                    self.maybe_send_seen_receipt(*idx);
                }
                if !persist_pairs.is_empty() {
                    let uin_c = self.user_uin.clone();
                    std::thread::spawn(move || {
                        let db = crate::store::db_path_for_account(&uin_c);
                        if let Ok(mut store) = crate::store::MessageStore::open(&db) {
                            for (tid, is_grp, mid) in persist_pairs {
                                let _ = store.set_thread_read_canonical(&tid, is_grp, &mid);
                            }
                        }
                    });
                }
                let total_unread: usize = self.unread_counts.values().sum();
                let title = if total_unread > 0 {
                    format!("({total_unread}) ZGlass")
                } else {
                    "ZGlass".to_string()
                };
                ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));
                self.show_toast(format!(
                    "✅ Đã đánh dấu đã đọc {} hội thoại",
                    target_indices.len()
                ));
                true
            }
            crate::llm::AiHubAction::MarkUnread {
                thread_id,
                thread_name,
            } => {
                let Some(idx) = self.resolve_ai_hub_thread_index(thread_id, thread_name) else {
                    self.show_toast(format!("⚠️ Không tìm thấy hội thoại «{thread_name}»"));
                    return false;
                };
                let tid = self.threads[idx].id.clone();
                let is_group = self.threads[idx].is_group;
                let name = self.threads[idx].name.clone();
                self.threads[idx].unread.marked_unread = true;
                self.unread_counts.entry(tid.clone()).or_insert(1);
                if let Some(tx) = WORKER_TX.get() {
                    let _ = tx.send(WorkerCmd::MarkThreadUnread {
                        thread_id: tid,
                        is_group,
                        unread: true,
                    });
                }
                self.show_toast(format!("🔵 Đã đánh dấu chưa đọc «{name}»"));
                true
            }
            crate::llm::AiHubAction::CreateReminder {
                thread_id,
                thread_name,
                title,
                delay_minutes,
                at_time,
            } => {
                let (tid, msg_id) =
                    if let Some(idx) = self.resolve_ai_hub_thread_index(thread_id, thread_name) {
                        let t = &self.threads[idx];
                        let last_mid = t
                            .messages
                            .last()
                            .map(|m| m.id.clone())
                            .unwrap_or_else(|| format!("ai_rem_{}", crate::login::unix_now()));
                        (t.id.clone(), last_mid)
                    } else {
                        let fallback_tid = self
                            .threads
                            .get(self.selected_thread_index)
                            .map(|t| t.id.clone())
                            .unwrap_or_else(|| thread_id.clone());
                        (fallback_tid, format!("ai_rem_{}", crate::login::unix_now()))
                    };
                let now_sec = crate::login::unix_now() as i64;
                let due_at = resolve_scheduled_unix_ts(at_time.as_deref(), *delay_minutes, now_sec);
                let db = crate::store::db_path_for_account(&self.user_uin);
                match crate::store::MessageStore::open(&db) {
                    Ok(mut st) => match st.add_reminder(&tid, &msg_id, due_at, title, now_sec) {
                        Ok(_) => {
                            self.refresh_draft_reminder_cache();
                            self.show_toast(format!(
                                "⏰ Đã tạo nhắc hẹn «{title}» lúc {}",
                                crate::scheduler::format_reminder_time(due_at, now_sec)
                            ));
                            true
                        }
                        Err(e) => {
                            self.show_toast(format!("⚠️ Lỗi tạo nhắc hẹn: {e}"));
                            false
                        }
                    },
                    Err(e) => {
                        self.show_toast(format!("⚠️ Không mở được cơ sở dữ liệu: {e}"));
                        false
                    }
                }
            }
            crate::llm::AiHubAction::OpenGroupStats {
                thread_id,
                thread_name,
            } => {
                let Some(idx) = self.resolve_ai_hub_thread_index(thread_id, thread_name) else {
                    self.show_toast(format!("⚠️ Không tìm thấy hội thoại «{thread_name}»"));
                    return false;
                };
                let tid = self.threads[idx].id.clone();
                let name = self.threads[idx].name.clone();
                self.switch_thread_with_draft(idx);
                self.ai_tab_open = false;
                self.contacts_view_open = false;
                self.feed_modal_open = false;
                self.info_drawer_open = true;
                self.group_stats_cache.remove(&tid);
                self.show_toast(format!("📊 Đã mở Thống kê & Thông tin «{name}»"));
                true
            }
            crate::llm::AiHubAction::SearchInThread {
                thread_id,
                thread_name,
                query,
            } => {
                let Some(idx) = self.resolve_ai_hub_thread_index(thread_id, thread_name) else {
                    self.show_toast(format!("⚠️ Không tìm thấy hội thoại «{thread_name}»"));
                    return false;
                };
                let name = self.threads[idx].name.clone();
                self.switch_thread_with_draft(idx);
                self.ai_tab_open = false;
                self.contacts_view_open = false;
                self.feed_modal_open = false;
                self.in_chat_search_open = true;
                self.in_chat_search_query = query.clone();
                self.show_toast(format!("🔍 Đang tìm «{query}» trong «{name}»"));
                true
            }
            crate::llm::AiHubAction::SaveToCloud { text } => {
                if let Some(cloud_id) = self
                    .threads
                    .iter()
                    .find(|t| t.name.contains("Cloud của tôi"))
                    .map(|t| t.id.clone())
                {
                    if let Some(tx) = WORKER_TX.get() {
                        let _ = tx.send(WorkerCmd::SendMessage {
                            to_id: cloud_id,
                            text: format!("[Trợ lý AI Toàn Cục]\n{text}"),
                            is_group: false,
                        });
                    }
                    self.show_toast("✅ Đã lưu vào Cloud của tôi");
                    true
                } else {
                    self.show_toast("⚠️ Không tìm thấy hội thoại Cloud của tôi");
                    false
                }
            }
            crate::llm::AiHubAction::SetWallpaper { preset } => {
                let key = format!("builtin:{preset}");
                if let Some((_, label, _)) = Self::BUILTIN_LIQUID_WALLPAPERS
                    .iter()
                    .find(|(k, _, _)| *k == key.as_str())
                {
                    self.settings.global_wallpaper_path = key;
                    self.settings.chat_wallpapers.clear();
                    self.settings.save();
                    self.show_toast(format!(
                        "✨ Đã đổi hình nền Liquid Glass «{label}» cho tất cả đoạn chat"
                    ));
                    true
                } else {
                    self.show_toast("⚠️ Không tìm thấy mẫu hình nền yêu cầu");
                    false
                }
            }
        }
    }

    /// Render the dedicated Full-Workspace AI Hub tab inside the unified Liquid Glass workspace.
    pub(super) fn render_ai_hub_page(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        let screen_w = ctx.screen_rect().width();
        let show_side_rail = screen_w >= 860.0;
        let (_, stats) = self.build_ai_workspace_snapshot_for_query(self.ai_hub_scope, None);
        let active_ep = crate::llm::UnifiedProvider::from_settings(
            &self.settings.llm_base_url,
            &self.settings.llm_api_key,
            &self.settings.llm_model,
        )
        .ep;

        let mut quick_prompt_to_send: Option<String> = None;
        let mut open_ai_settings = false;
        let mut clear_hub_chat = false;
        let mut action_to_run: Option<(usize, usize, bool)> = None;
        let mut run_all_for_msg: Option<usize> = None;
        let mut copy_text_now: Option<String> = None;
        let mut save_cloud_text: Option<String> = None;
        let mut retry_user_prompt: Option<String> = None;

        if show_side_rail {
            egui::SidePanel::left("ai_hub_context_rail")
                .resizable(false)
                .exact_width(278.0)
                .frame(if pal.is_glass {
                    egui::Frame::none()
                        .fill(Color32::TRANSPARENT)
                        .inner_margin(Margin::symmetric(14.0, 14.0))
                } else {
                    egui::Frame::none()
                        .fill(pal.bg_sidebar)
                        .inner_margin(Margin::symmetric(14.0, 14.0))
                })
                .show(ctx, |ui| {
                    if pal.is_glass {
                        let r = ui.max_rect().expand(14.0);
                        ui.painter().vline(
                            r.right(),
                            r.y_range(),
                            Stroke::new(1.0_f32, pal.glass_rim_edge),
                        );
                    }
                    egui::ScrollArea::vertical()
                        .id_salt("ai_hub_rail_scroll")
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(format!("{} Trợ lý AI Toàn Cục", lucide::SPARKLES))
                                    .size(15.0)
                                    .strong()
                                    .color(pal.primary_hover),
                            );
                            ui.add_space(3.0);
                            ui.label(
                                RichText::new(
                                    "Tìm sâu toàn bộ SQLite, đọc ngữ cảnh nhóm/ghim/lịch và thực thi 13 lệnh trực tiếp.",
                                )
                                .size(11.2)
                                .color(pal.text_secondary),
                            );
                            ui.add_space(10.0);

                            let card_fill = if pal.is_glass {
                                if pal.is_dark {
                                    Color32::from_rgba_unmultiplied(16, 22, 36, 165)
                                } else {
                                    Color32::from_rgba_unmultiplied(255, 255, 255, 190)
                                }
                            } else {
                                pal.bg_elevated
                            };
                            egui::Frame::none()
                                .fill(card_fill)
                                .stroke(Stroke::new(1.0_f32, pal.border))
                                .rounding(Rounding::same(12.0))
                                .inner_margin(Margin::symmetric(12.0, 9.0))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.label(
                                        RichText::new("Dữ liệu AI đang nhìn thấy")
                                            .size(11.3)
                                            .strong()
                                            .color(pal.text_primary),
                                    );
                                    ui.add_space(5.0);
                                    for (lbl, val) in [
                                        (
                                            "Tổng hội thoại",
                                            format!(
                                                "{} ({} nhóm)",
                                                stats.total_threads, stats.group_threads
                                            ),
                                        ),
                                        (
                                            "Tin chưa đọc",
                                            format!(
                                                "{} mục ({} tin)",
                                                stats.unread_threads, stats.unread_messages
                                            ),
                                        ),
                                        ("Đã ghim", format!("{} hội thoại", stats.pinned_threads)),
                                        (
                                            "Hẹn giờ / Đã lưu",
                                            format!(
                                                "{} / {}",
                                                stats.scheduled_count, stats.saved_count
                                            ),
                                        ),
                                    ] {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(lbl)
                                                    .size(11.0)
                                                    .color(pal.text_secondary),
                                            );
                                            ui.with_layout(
                                                Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    ui.label(
                                                        RichText::new(val)
                                                            .size(11.0)
                                                            .strong()
                                                            .color(pal.text_primary),
                                                    );
                                                },
                                            );
                                        });
                                    }
                                });

                            ui.add_space(12.0);
                            ui.label(
                                RichText::new("Phong cách trả lời")
                                    .size(11.3)
                                    .strong()
                                    .color(pal.text_secondary),
                            );
                            ui.add_space(5.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(5.0, 5.0);
                                for persona in [
                                    crate::llm::AiHubPersona::Balanced,
                                    crate::llm::AiHubPersona::Concise,
                                    crate::llm::AiHubPersona::Detailed,
                                    crate::llm::AiHubPersona::Friendly,
                                    crate::llm::AiHubPersona::Professional,
                                ] {
                                    let active = self.ai_hub_persona == persona;
                                    let pbtn = egui::Button::new(
                                        RichText::new(persona.label())
                                            .size(11.0)
                                            .color(if active {
                                                pal.primary_hover
                                            } else {
                                                pal.text_primary
                                            }),
                                    )
                                    .fill(if active {
                                        pal.soft_tint(pal.primary)
                                    } else {
                                        card_fill
                                    })
                                    .stroke(Stroke::new(
                                        1.0_f32,
                                        if active {
                                            pal.soft_stroke(pal.primary)
                                        } else {
                                            pal.border.gamma_multiply(0.6)
                                        },
                                    ))
                                    .rounding(Rounding::same(12.0));
                                    if ui
                                        .add(pbtn)
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        self.ai_hub_persona = persona;
                                    }
                                }
                            });

                            ui.add_space(12.0);
                            ui.label(
                                RichText::new("Phạm vi AI đọc")
                                    .size(11.3)
                                    .strong()
                                    .color(pal.text_secondary),
                            );
                            ui.add_space(5.0);
                            for scope in [
                                crate::llm::AiHubScope::All,
                                crate::llm::AiHubScope::Unread,
                                crate::llm::AiHubScope::Pinned,
                                crate::llm::AiHubScope::Groups,
                                crate::llm::AiHubScope::SelectedThread,
                            ] {
                                let active =
                                    self.ai_hub_focus_thread_id.is_none() && self.ai_hub_scope == scope;
                                let btn = egui::Button::new(
                                    RichText::new(scope.label())
                                        .size(11.8)
                                        .color(if active {
                                            pal.primary_hover
                                        } else {
                                            pal.text_primary
                                        }),
                                )
                                .fill(if active {
                                    pal.soft_tint(pal.primary)
                                } else {
                                    Color32::TRANSPARENT
                                })
                                .stroke(Stroke::new(
                                    1.0_f32,
                                    if active {
                                        pal.soft_stroke(pal.primary)
                                    } else {
                                        pal.border.gamma_multiply(0.5)
                                    },
                                ))
                                .rounding(Rounding::same(9.0))
                                .min_size(Vec2::new(ui.available_width(), 26.0));
                                if ui
                                    .add(btn)
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    self.ai_hub_scope = scope;
                                    self.ai_hub_focus_thread_id = None;
                                }
                                ui.add_space(3.0);
                            }

                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Tập trung 1 hội thoại")
                                        .size(11.3)
                                        .strong()
                                        .color(pal.text_secondary),
                                );
                                if self.ai_hub_focus_thread_id.is_some() {
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if ui
                                            .small_button("Bỏ chọn")
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .clicked()
                                        {
                                            self.ai_hub_focus_thread_id = None;
                                        }
                                    });
                                }
                            });
                            ui.add_space(4.0);
                            ui.add_sized(
                                [ui.available_width(), 26.0],
                                egui::TextEdit::singleline(&mut self.ai_hub_thread_filter)
                                    .hint_text("Lọc tên người / nhóm…"),
                            );
                            let tf_q = fold_vn_search(self.ai_hub_thread_filter.trim());
                            if !tf_q.is_empty() || self.ai_hub_focus_thread_id.is_some() {
                                ui.add_space(4.0);
                                let candidates: Vec<(String, String, bool)> = self
                                    .threads
                                    .iter()
                                    .filter(|t| !self.settings.hidden_threads.contains(&t.id))
                                    .filter(|t| {
                                        if tf_q.is_empty() {
                                            self.ai_hub_focus_thread_id.as_deref()
                                                == Some(t.id.as_str())
                                        } else {
                                            fold_vn_search(&t.name).contains(&tf_q)
                                        }
                                    })
                                    .take(6)
                                    .map(|t| (t.id.clone(), t.name.clone(), t.is_group))
                                    .collect();
                                for (tid, tname, is_grp) in candidates {
                                    let is_focus =
                                        self.ai_hub_focus_thread_id.as_deref() == Some(tid.as_str());
                                    let prefix = if is_grp { "👥 " } else { "👤 " };
                                    let fbtn = egui::Button::new(
                                        RichText::new(format!("{prefix}{tname}"))
                                            .size(11.2)
                                            .color(if is_focus {
                                                pal.primary_hover
                                            } else {
                                                pal.text_primary
                                            }),
                                    )
                                    .fill(if is_focus {
                                        pal.soft_tint(pal.primary)
                                    } else {
                                        card_fill
                                    })
                                    .stroke(Stroke::new(
                                        1.0_f32,
                                        if is_focus {
                                            pal.soft_stroke(pal.primary)
                                        } else {
                                            pal.border
                                        },
                                    ))
                                    .rounding(Rounding::same(8.0))
                                    .min_size(Vec2::new(ui.available_width(), 24.0));
                                    if ui
                                        .add(fbtn)
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        self.ai_hub_focus_thread_id = Some(tid);
                                        self.ai_hub_thread_filter.clear();
                                    }
                                    ui.add_space(3.0);
                                }
                            }

                            ui.add_space(10.0);
                            ui.label(
                                RichText::new("Lệnh nhanh 1 chạm")
                                    .size(11.3)
                                    .strong()
                                    .color(pal.text_secondary),
                            );
                            ui.add_space(5.0);
                            for (title, prompt) in [
                                (
                                    "📋 Tổng hợp tin chưa đọc & ưu tiên",
                                    "Hãy tổng hợp toàn bộ tin nhắn chưa đọc hiện tại, xếp theo mức độ khẩn cấp và gợi ý câu trả lời ngắn cho những người cần hồi âm trước.",
                                ),
                                (
                                    "⏰ Quét Deadline & tạo nhắc hẹn",
                                    "Quét toàn bộ hội thoại gần đây để tìm tất cả công việc, lịch họp, deadline sắp tới và đề xuất tạo nhắc hẹn (`create_reminder`) cho các mốc quan trọng nhất.",
                                ),
                                (
                                    "📎 Tìm Link / File / Số TK gần đây",
                                    "Liệt kê các đường link, tập tin, tài liệu hoặc thông tin thanh toán / số tài khoản quan trọng được chia sẻ gần đây trong các hội thoại.",
                                ),
                                (
                                    "📌 Báo cáo các nhóm đã ghim",
                                    "Tóm tắt những trao đổi, quyết định và tin ghim quan trọng nhất trong các hội thoại đang được ghim của tôi.",
                                ),
                                (
                                    "🧹 Dọn gọn hộp thư chưa đọc",
                                    "Kiểm tra các hội thoại chưa đọc chỉ là tin quảng cáo hoặc không quan trọng và tạo hành động đánh dấu đã đọc (`mark_read`) hoặc tắt thông báo (`mute_thread`) cho chúng.",
                                ),
                            ] {
                                let qbtn = egui::Button::new(
                                    RichText::new(title).size(11.3).color(pal.text_primary),
                                )
                                .fill(card_fill)
                                .stroke(Stroke::new(1.0_f32, pal.border))
                                .rounding(Rounding::same(9.0))
                                .min_size(Vec2::new(ui.available_width(), 27.0));
                                if ui
                                    .add_enabled(!self.ai_hub_loading, qbtn)
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    quick_prompt_to_send = Some(prompt.to_string());
                                }
                                ui.add_space(4.0);
                            }

                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Cài đặt AI")
                                                .size(11.3)
                                                .color(pal.text_primary),
                                        )
                                        .fill(pal.bg_elevated)
                                        .stroke(Stroke::new(1.0_f32, pal.border))
                                        .rounding(Rounding::same(8.0)),
                                    )
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    open_ai_settings = true;
                                }
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Xóa phiên")
                                                .size(11.3)
                                                .color(pal.danger_text),
                                        )
                                        .fill(pal.soft_tint(pal.danger))
                                        .stroke(Stroke::new(1.0_f32, pal.soft_stroke(pal.danger)))
                                        .rounding(Rounding::same(8.0)),
                                    )
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    clear_hub_chat = true;
                                }
                            });
                        });
                });
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(if pal.is_glass {
                Color32::TRANSPARENT
            } else {
                pal.bg_chat_canvas
            }))
            .show(ctx, |ui| {
                let area_rect = ui.max_rect();
                let header_fill = if pal.is_glass {
                    if pal.is_dark {
                        Color32::from_rgba_unmultiplied(12, 16, 26, 148)
                    } else {
                        Color32::from_rgba_unmultiplied(255, 255, 255, 165)
                    }
                } else {
                    pal.bg_elevated
                };
                let focus_header_label = self
                    .ai_hub_focus_thread_id
                    .as_deref()
                    .and_then(|fid| self.threads.iter().find(|t| t.id == fid))
                    .map(|t| format!("Tập trung: {}", t.name))
                    .unwrap_or_else(|| self.ai_hub_scope.label().to_string());

                egui::Frame::none()
                    .fill(header_fill)
                    .inner_margin(Margin::symmetric(18.0, 11.0))
                    .show(ui, |ui| {
                        ui.set_width((area_rect.width() - 36.0).max(160.0));
                        ui.horizontal(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Cài đặt AI")
                                                .size(11.5)
                                                .color(pal.text_primary),
                                        )
                                        .fill(pal.bg_input)
                                        .stroke(Stroke::new(1.0_f32, pal.border))
                                        .rounding(Rounding::same(8.0)),
                                    )
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    open_ai_settings = true;
                                }
                                if !self.ai_hub_messages.is_empty()
                                    && ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("Phiên mới")
                                                    .size(11.5)
                                                    .color(pal.text_secondary),
                                            )
                                            .fill(pal.bg_input)
                                            .stroke(Stroke::new(1.0_f32, pal.border))
                                            .rounding(Rounding::same(8.0)),
                                        )
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .clicked()
                                {
                                    clear_hub_chat = true;
                                }
                                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "{} Không gian AI · {}",
                                            lucide::SPARKLES,
                                            focus_header_label
                                        ))
                                        .size(14.5)
                                        .strong()
                                        .color(pal.text_primary),
                                    );
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(format!(
                                                "{} · {} · {} hội thoại",
                                                active_ep.model,
                                                self.ai_hub_persona.label(),
                                                stats.visible_threads
                                            ))
                                            .size(11.3)
                                            .color(pal.text_secondary),
                                        )
                                        .truncate(),
                                    );
                                });
                            });
                        });
                    });
                ui.painter().hline(
                    area_rect.x_range(),
                    ui.cursor().top(),
                    Stroke::new(1.0_f32, pal.glass_rim_edge),
                );

                let composer_h = 84.0;
                let stream_h = (ui.available_height() - composer_h).max(120.0);
                let (stream_rect, _) = ui.allocate_exact_size(
                    Vec2::new(area_rect.width().max(1.0), stream_h),
                    Sense::hover(),
                );
                let mut stream_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .id_salt("ai_hub_stream_host")
                        .max_rect(stream_rect)
                        .layout(Layout::top_down(Align::Min)),
                );
                stream_ui.set_clip_rect(stream_rect);

                egui::ScrollArea::vertical()
                    .id_salt("ai_hub_messages_scroll")
                    .auto_shrink([false, false])
                    .stick_to_bottom(true)
                    .show(&mut stream_ui, |ui| {
                        egui::Frame::none()
                            .inner_margin(Margin::symmetric(20.0, 16.0))
                            .show(ui, |ui| {
                                let content_w = (stream_rect.width() - 40.0).max(200.0);
                                ui.set_width(content_w);
                                if self.ai_hub_messages.is_empty() && !self.ai_hub_loading {
                                    ui.add_space(24.0);
                                    ui.vertical_centered(|ui| {
                                        ui.label(
                                            RichText::new(format!(
                                                "{} Trợ lý AI Toàn Cục ZGlass",
                                                lucide::SPARKLES
                                            ))
                                            .size(20.0)
                                            .strong()
                                            .color(pal.text_primary),
                                        );
                                        ui.add_space(6.0);
                                        ui.label(
                                            RichText::new(
                                                "Tự tìm kiếm sâu trong toàn bộ lịch sử SQLite, phát trực tiếp từng chữ theo thời gian thực và thực thi 13 tác vụ Zalo với xác nhận chỉnh sửa ngay trên thẻ.",
                                            )
                                            .size(12.8)
                                            .color(pal.text_secondary),
                                        );
                                        ui.add_space(18.0);
                                        ui.horizontal_wrapped(|ui| {
                                            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                                            for (lbl, p) in [
                                                (
                                                    "Tổng hợp tin chưa đọc & việc gấp",
                                                    "Tổng hợp toàn bộ tin nhắn chưa đọc hiện tại, xếp theo mức độ khẩn cấp và gợi ý câu trả lời ngắn cho những người cần hồi âm trước.",
                                                ),
                                                (
                                                    "Quét Deadline & tạo nhắc hẹn",
                                                    "Quét toàn bộ các nhóm và hội thoại gần đây để liệt kê việc cần làm, deadline và đề xuất tạo nhắc hẹn cho các mốc quan trọng.",
                                                ),
                                                (
                                                    "Tìm link / file / số TK gần đây",
                                                    "Tìm và liệt kê các đường link, file đính kèm hoặc thông tin thanh toán quan trọng được gửi gần đây trong Zalo của tôi.",
                                                ),
                                                (
                                                    "Soạn & hẹn giờ gửi tin nhắn",
                                                    "Gợi ý những người vừa nhắn tin chưa được trả lời để tôi soạn hoặc hẹn giờ gửi phản hồi nhanh.",
                                                ),
                                            ] {
                                                if ui
                                                    .add(
                                                        egui::Button::new(
                                                            RichText::new(lbl)
                                                                .size(12.0)
                                                                .color(pal.primary_hover),
                                                        )
                                                        .fill(pal.soft_tint(pal.primary))
                                                        .stroke(Stroke::new(
                                                            1.0_f32,
                                                            pal.soft_stroke(pal.primary),
                                                        ))
                                                        .rounding(Rounding::same(14.0)),
                                                    )
                                                    .on_hover_cursor(CursorIcon::PointingHand)
                                                    .clicked()
                                                {
                                                    quick_prompt_to_send = Some(p.to_string());
                                                }
                                            }
                                        });
                                    });
                                } else {
                                    let bubble_max_w = (content_w * 0.86).max(220.0);
                                    let total_msgs = self.ai_hub_messages.len();
                                    for msg_idx in 0..total_msgs {
                                        let is_user = self.ai_hub_messages[msg_idx].is_user;
                                        let fill = if is_user {
                                            pal.primary
                                        } else if pal.is_glass {
                                            if pal.is_dark {
                                                Color32::from_rgba_unmultiplied(16, 22, 36, 205)
                                            } else {
                                                Color32::from_rgba_unmultiplied(255, 255, 255, 215)
                                            }
                                        } else {
                                            pal.bg_elevated
                                        };
                                        let txt_color = if is_user {
                                            Color32::WHITE
                                        } else {
                                            pal.text_primary
                                        };
                                        let layout = if is_user {
                                            Layout::right_to_left(Align::Min)
                                        } else {
                                            Layout::left_to_right(Align::Min)
                                        };
                                        let prev_user_prompt = if !is_user && msg_idx > 0 {
                                            self.ai_hub_messages[..msg_idx]
                                                .iter()
                                                .rev()
                                                .find(|m| m.is_user)
                                                .map(|m| m.text.clone())
                                        } else {
                                            None
                                        };
                                        ui.with_layout(layout, |ui| {
                                            egui::Frame::none()
                                                .fill(fill)
                                                .stroke(Stroke::new(
                                                    1.0_f32,
                                                    if is_user {
                                                        pal.primary_hover
                                                    } else {
                                                        pal.border
                                                    },
                                                ))
                                                .rounding(Rounding::same(14.0))
                                                .inner_margin(Margin::symmetric(14.0, 10.0))
                                                .show(ui, |ui| {
                                                    ui.set_max_width(bubble_max_w);
                                                    ui.with_layout(
                                                        Layout::top_down(Align::Min),
                                                        |ui| {
                                                            let entry = &mut self.ai_hub_messages[msg_idx];
                                                            if !entry.text.is_empty() {
                                                                ui.label(
                                                                    RichText::new(&entry.text)
                                                                        .size(13.0)
                                                                        .color(txt_color),
                                                                );
                                                            }
                                                            if !entry.actions.is_empty() {
                                                                let pending_cnt = entry
                                                                    .actions
                                                                    .iter()
                                                                    .filter(|c| !c.executed)
                                                                    .count();
                                                                ui.add_space(8.0);
                                                                if pending_cnt >= 2 {
                                                                    if ui
                                                                        .add(
                                                                            egui::Button::new(
                                                                                RichText::new(format!(
                                                                                    "⚡ Thực hiện tất cả ({pending_cnt} lệnh)"
                                                                                ))
                                                                                .size(11.6)
                                                                                .strong()
                                                                                .color(Color32::WHITE),
                                                                            )
                                                                            .fill(pal.primary)
                                                                            .rounding(Rounding::same(8.0)),
                                                                        )
                                                                        .on_hover_cursor(CursorIcon::PointingHand)
                                                                        .clicked()
                                                                    {
                                                                        run_all_for_msg = Some(msg_idx);
                                                                    }
                                                                    ui.add_space(6.0);
                                                                }
                                                                for (act_idx, card) in
                                                                    entry.actions.iter_mut().enumerate()
                                                                {
                                                                    egui::Frame::none()
                                                                        .fill(pal.bg_input)
                                                                        .stroke(Stroke::new(
                                                                            1.0_f32,
                                                                            if card.executed {
                                                                                pal.accent_online
                                                                            } else {
                                                                                pal.soft_stroke(
                                                                                    pal.primary,
                                                                                )
                                                                            },
                                                                        ))
                                                                        .rounding(Rounding::same(
                                                                            10.0,
                                                                        ))
                                                                        .inner_margin(
                                                                            Margin::symmetric(
                                                                                10.0, 8.0,
                                                                            ),
                                                                        )
                                                                        .show(ui, |ui| {
                                                                            ui.label(
                                                                                RichText::new(
                                                                                    card.action
                                                                                        .summary_title(),
                                                                                )
                                                                                .size(12.2)
                                                                                .strong()
                                                                                .color(
                                                                                    pal.text_primary,
                                                                                ),
                                                                            );
                                                                            if !card.executed {
                                                                                if let Some(body_mut) =
                                                                                    card.action.preview_body_mut()
                                                                                {
                                                                                    ui.add_space(4.0);
                                                                                    let edit_w = (bubble_max_w - 56.0)
                                                                                        .clamp(160.0, 560.0);
                                                                                    ui.add_sized(
                                                                                        [edit_w, 42.0],
                                                                                        egui::TextEdit::multiline(body_mut)
                                                                                            .desired_rows(2)
                                                                                            .hint_text("Chỉnh sửa nội dung trước khi thực hiện…"),
                                                                                    );
                                                                                }
                                                                            } else if let Some(body) =
                                                                                card.action.preview_body()
                                                                            {
                                                                                ui.add_space(3.0);
                                                                                ui.label(
                                                                                    RichText::new(
                                                                                        format!("“{body}”"),
                                                                                    )
                                                                                    .size(12.0)
                                                                                    .color(
                                                                                        pal.text_secondary,
                                                                                    ),
                                                                                );
                                                                            }
                                                                            ui.add_space(6.0);
                                                                            ui.horizontal_wrapped(|ui| {
                                                                                if card.executed {
                                                                                    ui.label(
                                                                                        RichText::new(
                                                                                            format!(
                                                                                                "{} Đã thực hiện",
                                                                                                lucide::CHECK
                                                                                            ),
                                                                                        )
                                                                                        .size(11.6)
                                                                                        .strong()
                                                                                        .color(
                                                                                            pal.accent_online,
                                                                                        ),
                                                                                    );
                                                                                } else {
                                                                                    if ui
                                                                                        .add(
                                                                                            egui::Button::new(
                                                                                                RichText::new(
                                                                                                    "Thực hiện ngay",
                                                                                                )
                                                                                                .size(11.6)
                                                                                                .strong()
                                                                                                .color(Color32::WHITE),
                                                                                            )
                                                                                            .fill(pal.primary)
                                                                                            .rounding(Rounding::same(8.0)),
                                                                                        )
                                                                                        .on_hover_cursor(CursorIcon::PointingHand)
                                                                                        .clicked()
                                                                                    {
                                                                                        action_to_run =
                                                                                            Some((
                                                                                                msg_idx,
                                                                                                act_idx,
                                                                                                false,
                                                                                            ));
                                                                                    }
                                                                                    if matches!(
                                                                                        card.action,
                                                                                        crate::llm::AiHubAction::SendMessage { .. }
                                                                                    ) && ui
                                                                                        .add(
                                                                                            egui::Button::new(
                                                                                                RichText::new(
                                                                                                    "Mở & chỉnh trong chat",
                                                                                                )
                                                                                                .size(11.6)
                                                                                                .color(pal.text_primary),
                                                                                            )
                                                                                            .fill(pal.bg_elevated)
                                                                                            .stroke(Stroke::new(1.0_f32, pal.border))
                                                                                            .rounding(Rounding::same(8.0)),
                                                                                        )
                                                                                        .on_hover_cursor(CursorIcon::PointingHand)
                                                                                        .clicked()
                                                                                    {
                                                                                        action_to_run =
                                                                                            Some((
                                                                                                msg_idx,
                                                                                                act_idx,
                                                                                                true,
                                                                                            ));
                                                                                    }
                                                                                }
                                                                            });
                                                                        });
                                                                    ui.add_space(4.0);
                                                                }
                                                            }
                                                            if !is_user && !entry.text.is_empty() {
                                                                ui.add_space(6.0);
                                                                ui.horizontal(|ui| {
                                                                    ui.spacing_mut().item_spacing.x = 6.0;
                                                                    if ui
                                                                        .add(
                                                                            egui::Button::new(
                                                                                RichText::new(format!(
                                                                                    "{} Sao chép",
                                                                                    lucide::COPY
                                                                                ))
                                                                                .size(10.8)
                                                                                .color(pal.text_secondary),
                                                                            )
                                                                            .fill(pal.bg_input)
                                                                            .stroke(Stroke::new(1.0_f32, pal.border))
                                                                            .rounding(Rounding::same(7.0)),
                                                                        )
                                                                        .on_hover_cursor(CursorIcon::PointingHand)
                                                                        .clicked()
                                                                    {
                                                                        copy_text_now =
                                                                            Some(entry.text.clone());
                                                                    }
                                                                    if ui
                                                                        .add(
                                                                            egui::Button::new(
                                                                                RichText::new("☁ Lưu Cloud")
                                                                                    .size(10.8)
                                                                                    .color(pal.text_secondary),
                                                                            )
                                                                            .fill(pal.bg_input)
                                                                            .stroke(Stroke::new(1.0_f32, pal.border))
                                                                            .rounding(Rounding::same(7.0)),
                                                                        )
                                                                        .on_hover_cursor(CursorIcon::PointingHand)
                                                                        .clicked()
                                                                    {
                                                                        save_cloud_text =
                                                                            Some(entry.text.clone());
                                                                    }
                                                                    if let Some(ref prev_p) = prev_user_prompt {
                                                                        if !self.ai_hub_loading
                                                                            && ui
                                                                                .add(
                                                                                    egui::Button::new(
                                                                                        RichText::new(format!(
                                                                                            "{} Hỏi lại",
                                                                                            lucide::REFRESH
                                                                                        ))
                                                                                        .size(10.8)
                                                                                        .color(pal.text_secondary),
                                                                                    )
                                                                                    .fill(pal.bg_input)
                                                                                    .stroke(Stroke::new(1.0_f32, pal.border))
                                                                                    .rounding(Rounding::same(7.0)),
                                                                                )
                                                                                .on_hover_cursor(CursorIcon::PointingHand)
                                                                                .clicked()
                                                                        {
                                                                            retry_user_prompt =
                                                                                Some(prev_p.clone());
                                                                        }
                                                                    }
                                                                });
                                                            }
                                                            if !entry.meta.is_empty() {
                                                                ui.add_space(4.0);
                                                                ui.label(
                                                                    RichText::new(&entry.meta)
                                                                        .size(10.5)
                                                                        .color(if is_user {
                                                                            Color32::from_rgba_unmultiplied(
                                                                                255, 255, 255, 185,
                                                                            )
                                                                        } else {
                                                                            pal.text_muted
                                                                        }),
                                                                );
                                                            }
                                                        },
                                                    );
                                                });
                                        });
                                        ui.add_space(10.0);
                                    }
                                    if self.ai_hub_loading {
                                        let stream_preview = crate::llm::visible_streaming_hub_text(
                                            &self.ai_hub_streaming_text,
                                        );
                                        let ai_fill = if pal.is_glass {
                                            if pal.is_dark {
                                                Color32::from_rgba_unmultiplied(16, 22, 36, 205)
                                            } else {
                                                Color32::from_rgba_unmultiplied(255, 255, 255, 215)
                                            }
                                        } else {
                                            pal.bg_elevated
                                        };
                                        egui::Frame::none()
                                            .fill(ai_fill)
                                            .stroke(Stroke::new(1.0_f32, pal.soft_stroke(pal.primary)))
                                            .rounding(Rounding::same(14.0))
                                            .inner_margin(Margin::symmetric(14.0, 10.0))
                                            .show(ui, |ui| {
                                                ui.set_max_width(bubble_max_w);
                                                if !stream_preview.trim().is_empty() {
                                                    ui.label(
                                                        RichText::new(&stream_preview)
                                                            .size(13.0)
                                                            .color(pal.text_primary),
                                                    );
                                                    ui.add_space(6.0);
                                                }
                                                ui.horizontal(|ui| {
                                                    ui.spinner();
                                                    ui.label(
                                                        RichText::new(if stream_preview.trim().is_empty() {
                                                            "Đang quét lịch sử SQLite & phân tích yêu cầu…"
                                                        } else {
                                                            "Đang hoàn tất câu trả lời…"
                                                        })
                                                        .size(11.6)
                                                        .color(pal.text_secondary),
                                                    );
                                                });
                                            });
                                        ctx.request_repaint_after(std::time::Duration::from_millis(80));
                                    }
                                    if let Some(ref err) = self.ai_hub_error {
                                        ui.add_space(6.0);
                                        ui.label(
                                            RichText::new(format!("⚠️ {err}"))
                                                .size(12.2)
                                                .color(pal.danger_text),
                                        );
                                    }
                                }
                            });
                    });

                let comp_fill = if pal.is_glass {
                    if pal.is_dark {
                        Color32::from_rgba_unmultiplied(14, 19, 32, 195)
                    } else {
                        Color32::from_rgba_unmultiplied(255, 255, 255, 210)
                    }
                } else {
                    pal.bg_elevated
                };
                egui::Frame::none()
                    .fill(comp_fill)
                    .stroke(Stroke::new(1.0_f32, pal.glass_rim_edge))
                    .rounding(Rounding::same(14.0))
                    .inner_margin(Margin::symmetric(12.0, 10.0))
                    .outer_margin(Margin::symmetric(16.0, 10.0))
                    .show(ui, |ui| {
                        let inner_w = (area_rect.width() - 56.0).max(160.0);
                        ui.set_width(inner_w);
                        ui.horizontal(|ui| {
                            let input_w = (inner_w - 86.0).max(100.0);
                            let te = ui.add_sized(
                                [input_w, 38.0],
                                egui::TextEdit::singleline(&mut self.ai_hub_input)
                                    .hint_text("Hỏi bất cứ điều gì về lịch sử Zalo hoặc ra lệnh (VD: Tìm số TK của..., Hẹn 8h sáng mai nhắn..., Tắt thông báo nhóm...)")
                                    .vertical_align(Align::Center),
                            );
                            let enter_send = te.lost_focus()
                                && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            let send_clicked = ui
                                .add_enabled(
                                    !self.ai_hub_loading && !self.ai_hub_input.trim().is_empty(),
                                    egui::Button::new(
                                        RichText::new(format!("{} Gửi", lucide::SPARKLES))
                                            .size(12.5)
                                            .strong()
                                            .color(Color32::WHITE),
                                    )
                                    .fill(pal.primary)
                                    .rounding(Rounding::same(10.0))
                                    .min_size(Vec2::new(76.0, 38.0)),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .clicked();
                            if (enter_send || send_clicked)
                                && !self.ai_hub_loading
                                && !self.ai_hub_input.trim().is_empty()
                            {
                                let prompt = std::mem::take(&mut self.ai_hub_input);
                                quick_prompt_to_send = Some(prompt);
                            }
                        });
                    });
            });

        if open_ai_settings {
            self.settings_modal_open = true;
            self.settings_tab = SettingsTab::Utilities;
        }
        if clear_hub_chat {
            self.ai_hub_messages.clear();
            self.ai_hub_streaming_text.clear();
            self.ai_hub_error = None;
            self.show_toast("Đã bắt đầu phiên trò chuyện AI mới");
        }
        if let Some(txt) = copy_text_now {
            ctx.copy_text(txt);
            self.show_toast("📋 Đã sao chép câu trả lời của AI");
        }
        if let Some(txt) = save_cloud_text {
            let _ = self.execute_ai_hub_action(ctx, &crate::llm::AiHubAction::SaveToCloud { text: txt }, false);
        }
        if let Some(msg_idx) = run_all_for_msg {
            let acts: Vec<(usize, crate::llm::AiHubAction)> = self
                .ai_hub_messages
                .get(msg_idx)
                .map(|m| {
                    m.actions
                        .iter()
                        .enumerate()
                        .filter(|(_, c)| !c.executed)
                        .map(|(i, c)| (i, c.action.clone()))
                        .collect()
                })
                .unwrap_or_default();
            let mut done_cnt = 0usize;
            for (act_idx, act) in acts {
                if self.execute_ai_hub_action(ctx, &act, false) {
                    done_cnt += 1;
                    if let Some(card) = self
                        .ai_hub_messages
                        .get_mut(msg_idx)
                        .and_then(|m| m.actions.get_mut(act_idx))
                    {
                        card.executed = true;
                    }
                }
            }
            if done_cnt > 0 {
                self.show_toast(format!("⚡ Đã thực hiện xong {done_cnt} lệnh liên tiếp"));
            }
        }
        if let Some((msg_idx, act_idx, draft_only)) = action_to_run {
            let cloned_action = self
                .ai_hub_messages
                .get(msg_idx)
                .and_then(|m| m.actions.get(act_idx))
                .map(|c| c.action.clone());
            if let Some(act) = cloned_action {
                let ok = self.execute_ai_hub_action(ctx, &act, draft_only);
                if ok {
                    if let Some(card) = self
                        .ai_hub_messages
                        .get_mut(msg_idx)
                        .and_then(|m| m.actions.get_mut(act_idx))
                    {
                        card.executed = true;
                    }
                }
            }
        }
        if let Some(prompt) = retry_user_prompt.or(quick_prompt_to_send) {
            self.trigger_ai_hub_send(ctx, prompt);
        }
    }
}
