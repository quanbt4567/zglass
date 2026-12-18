//! Dedicated Full-Workspace AI Hub tab (`Tab AI ✨`) with complete workspace visibility
//! (all threads, unread/pinned/group transcripts, pinned messages, scheduled messages, saved notes)
//! and interactive 1-click execution of user-requested ZGlass actions.

use super::theme::{lucide, ThemePalette};
use super::{
    advance_thread_read_point, GuiEvent, SettingsTab, WorkerCmd, ZaloGuiApp, WORKER_TX,
};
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

impl ZaloGuiApp {
    /// Summarize the entire ZGlass workspace for the Full-Workspace AI Hub within a clean token budget.
    pub(super) fn build_ai_workspace_snapshot(
        &self,
        scope: crate::llm::AiHubScope,
    ) -> (String, AiWorkspaceStats) {
        let mut stats = AiWorkspaceStats {
            total_threads: self.threads.len(),
            scheduled_count: self.scheduled_items.len(),
            saved_count: self.saved_items.len(),
            ..Default::default()
        };

        let selected_tid = self
            .threads
            .get(self.selected_thread_index)
            .map(|t| t.id.clone())
            .unwrap_or_default();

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

        let mut indexed: Vec<(usize, &crate::chat::Thread, usize, bool, bool)> = self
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
                let matches_scope = match scope {
                    crate::llm::AiHubScope::All => true,
                    crate::llm::AiHubScope::Unread => unread > 0 || t.unread.marked_unread,
                    crate::llm::AiHubScope::Pinned => pinned,
                    crate::llm::AiHubScope::Groups => t.is_group,
                    crate::llm::AiHubScope::SelectedThread => t.id == selected_tid,
                };
                if matches_scope {
                    Some((idx, t, unread, pinned, archived))
                } else {
                    None
                }
            })
            .collect();

        indexed.sort_by(|a, b| {
            let a_sel = a.1.id == selected_tid;
            let b_sel = b.1.id == selected_tid;
            b_sel
                .cmp(&a_sel)
                .then_with(|| (b.2 > 0).cmp(&(a.2 > 0)))
                .then_with(|| b.3.cmp(&a.3))
                .then_with(|| {
                    let ats = a.1.messages.last().map(|m| m.ts).unwrap_or(0);
                    let bts = b.1.messages.last().map(|m| m.ts).unwrap_or(0);
                    bts.cmp(&ats)
                })
        });

        stats.visible_threads = indexed.len();

        let mut out = String::with_capacity(8192);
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
        out.push_str(&format!(
            "TÀI KHOẢN: {} | Phạm vi đọc: {}\nTỔNG QUAN: {} hội thoại ({} nhóm) · {} hội thoại chưa đọc ({} tin) · {} đã ghim · {} hẹn giờ · {} tin đã lưu | Hình nền chung: {}\n\n",
            account_name,
            scope.label(),
            stats.total_threads,
            stats.group_threads,
            stats.unread_threads,
            stats.unread_messages,
            stats.pinned_threads,
            stats.scheduled_count,
            stats.saved_count,
            wp_label,
        ));

        out.push_str("DANH SÁCH HỘI THOẠI (tối đa 55 mục ưu tiên):\n");
        for (_, t, unread, pinned, archived) in indexed.iter().take(55) {
            let kind = if t.is_group { "nhóm" } else { "cá nhân" };
            let mut flags = Vec::new();
            if t.id == selected_tid {
                flags.push("đang mở");
            }
            if *pinned {
                flags.push("đã ghim");
            }
            if *archived {
                flags.push("mục Khác");
            }
            if *unread > 0 {
                flags.push("chưa đọc");
            }
            let last_preview = t
                .messages
                .last()
                .map(|m| {
                    let body: String = m.text.replace('\n', " ").chars().take(72).collect();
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

        let max_transcript_threads = if matches!(scope, crate::llm::AiHubScope::SelectedThread) {
            1
        } else {
            14
        };
        let msgs_per_thread = if matches!(scope, crate::llm::AiHubScope::SelectedThread) {
            35
        } else {
            9
        };
        out.push_str("\nCHI TIẾT TIN NHẮN GẦN ĐÂY:\n");
        let mut chars_used = out.len();
        const MAX_SNAPSHOT_CHARS: usize = 15_000;
        for (_, t, unread, pinned, _) in indexed.iter().take(max_transcript_threads) {
            if t.messages.is_empty() || chars_used >= MAX_SNAPSHOT_CHARS {
                continue;
            }
            stats.transcript_threads += 1;
            let header = format!(
                "\n### {} [id={} | is_group={} | chưa đọc={} | ghim={}]\n",
                t.name, t.id, t.is_group, unread, pinned
            );
            out.push_str(&header);
            chars_used += header.len();
            if let Some(pins) = self.board_pins_by_thread.get(&t.id) {
                for pin in pins.iter().take(3) {
                    let p_body: String = pin.title.replace('\n', " ").chars().take(120).collect();
                    if !p_body.trim().is_empty() {
                        let line = format!("  [Tin ghim]: {}\n", p_body);
                        out.push_str(&line);
                        chars_used += line.len();
                    }
                }
            }
            let start_idx = t.messages.len().saturating_sub(msgs_per_thread);
            for m in &t.messages[start_idx..] {
                if chars_used >= MAX_SNAPSHOT_CHARS {
                    break;
                }
                let body: String = m.text.replace('\n', " ").chars().take(180).collect();
                if body.trim().is_empty() {
                    continue;
                }
                let line = format!("  - [{}] {}: {}\n", m.time, m.sender, body);
                out.push_str(&line);
                chars_used += line.len();
            }
        }

        if !self.scheduled_items.is_empty() && chars_used < MAX_SNAPSHOT_CHARS + 1200 {
            out.push_str("\nTIN NHẮN ĐANG HẸN GIỜ:\n");
            for s in self.scheduled_items.iter().take(12) {
                let txt: String = s.text.replace('\n', " ").chars().take(100).collect();
                out.push_str(&format!(
                    "- tới {} [id={}]: \"{}\" lúc {}\n",
                    s.thread_name,
                    s.thread_id,
                    txt,
                    crate::scheduler::format_schedule_time(s.deliver_at)
                ));
            }
        }

        if !self.saved_items.is_empty() && chars_used < MAX_SNAPSHOT_CHARS + 2200 {
            out.push_str("\nTIN NHẮN ĐÃ LƯU / ĐÁNH DẤU:\n");
            for item in self.saved_items.iter().take(12) {
                let preview: String = item.text.replace('\n', " ").chars().take(100).collect();
                out.push_str(&format!(
                    "- [{}] {}: {}\n",
                    item.thread_name, item.sender_name, preview
                ));
            }
        }

        (out, stats)
    }

    /// Dispatch a Full-Workspace AI Hub prompt off the UI thread.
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

        let (snapshot, stats) = self.build_ai_workspace_snapshot(self.ai_hub_scope);
        self.ai_hub_messages.push(AiHubChatEntry {
            is_user: true,
            text: clean.clone(),
            meta: format!(
                "Ngữ cảnh: {} ({} hội thoại)",
                self.ai_hub_scope.label(),
                stats.visible_threads
            ),
            actions: Vec::new(),
        });
        self.ai_hub_loading = true;
        self.ai_hub_error = None;

        let tx = self.event_tx.clone();
        let ctx_clone = ctx.clone();
        std::thread::spawn(move || {
            let result = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(rt) => rt.block_on(async {
                    crate::llm::run_ai_hub_turn(&ep, &snapshot, &history, &clean)
                        .await
                        .map_err(|e| e.to_string())
                }),
                Err(e) => Err(format!("Không thể khởi tạo runtime AI: {e}")),
            };
            let _ = tx.send(GuiEvent::AiHubFinished(result));
            ctx_clone.request_repaint();
        });
    }

    /// Resolve a thread index by exact ID or case-insensitive name match.
    fn resolve_ai_hub_thread_index(&self, thread_id: &str, thread_name: &str) -> Option<usize> {
        let tid = thread_id.trim();
        if !tid.is_empty() {
            if let Some(idx) = self.threads.iter().position(|t| t.id == tid) {
                return Some(idx);
            }
        }
        let name_low = thread_name.trim().to_lowercase();
        if !name_low.is_empty() {
            if let Some(idx) = self
                .threads
                .iter()
                .position(|t| t.name.to_lowercase() == name_low)
            {
                return Some(idx);
            }
            if let Some(idx) = self
                .threads
                .iter()
                .position(|t| t.name.to_lowercase().contains(&name_low))
            {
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
                let deliver_at = now_ts + (*delay_minutes as i64) * 60;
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
                let mut persist_pairs: Vec<(String, String)> = Vec::new();
                for idx in &target_indices {
                    let t = &mut self.threads[*idx];
                    let tid = t.id.clone();
                    let is_group = t.is_group;
                    self.unread_counts.remove(&tid);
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
                        persist_pairs.push((tid, mid));
                    }
                }
                if !persist_pairs.is_empty() {
                    let uin_c = self.user_uin.clone();
                    std::thread::spawn(move || {
                        let db = crate::store::db_path_for_account(&uin_c);
                        if let Ok(mut store) = crate::store::MessageStore::open(&db) {
                            for (tid, mid) in persist_pairs {
                                let _ = store.set_thread_read(&tid, &mid);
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
        let (_, stats) = self.build_ai_workspace_snapshot(self.ai_hub_scope);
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

        if show_side_rail {
            egui::SidePanel::left("ai_hub_context_rail")
                .resizable(false)
                .exact_width(268.0)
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
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new("AI nhìn thấy toàn bộ hội thoại, tin chưa đọc, ghim, hẹn giờ & có thể thực hiện lệnh trực tiếp.")
                                    .size(11.4)
                                    .color(pal.text_secondary),
                            );
                            ui.add_space(12.0);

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
                                .inner_margin(Margin::symmetric(12.0, 10.0))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.label(
                                        RichText::new("Dữ liệu AI đang nhìn thấy")
                                            .size(11.5)
                                            .strong()
                                            .color(pal.text_primary),
                                    );
                                    ui.add_space(6.0);
                                    for (lbl, val) in [
                                        ("Tổng hội thoại", format!("{} ({} nhóm)", stats.total_threads, stats.group_threads)),
                                        ("Tin chưa đọc", format!("{} hội thoại ({} tin)", stats.unread_threads, stats.unread_messages)),
                                        ("Đã ghim", format!("{} hội thoại", stats.pinned_threads)),
                                        ("Hẹn giờ / Đã lưu", format!("{} / {}", stats.scheduled_count, stats.saved_count)),
                                    ] {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(lbl)
                                                    .size(11.2)
                                                    .color(pal.text_secondary),
                                            );
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                ui.label(
                                                    RichText::new(val)
                                                        .size(11.2)
                                                        .strong()
                                                        .color(pal.text_primary),
                                                );
                                            });
                                        });
                                    }
                                });

                            ui.add_space(14.0);
                            ui.label(
                                RichText::new("Phạm vi AI đọc")
                                    .size(11.5)
                                    .strong()
                                    .color(pal.text_secondary),
                            );
                            ui.add_space(6.0);
                            for scope in [
                                crate::llm::AiHubScope::All,
                                crate::llm::AiHubScope::Unread,
                                crate::llm::AiHubScope::Pinned,
                                crate::llm::AiHubScope::Groups,
                                crate::llm::AiHubScope::SelectedThread,
                            ] {
                                let active = self.ai_hub_scope == scope;
                                let btn = egui::Button::new(
                                    RichText::new(scope.label())
                                        .size(12.0)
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
                                .min_size(Vec2::new(ui.available_width(), 28.0));
                                if ui
                                    .add(btn)
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    self.ai_hub_scope = scope;
                                }
                                ui.add_space(4.0);
                            }

                            ui.add_space(12.0);
                            ui.label(
                                RichText::new("Lệnh nhanh 1 chạm")
                                    .size(11.5)
                                    .strong()
                                    .color(pal.text_secondary),
                            );
                            ui.add_space(6.0);
                            for (title, prompt) in [
                                (
                                    "Tổng hợp tất cả tin chưa đọc",
                                    "Hãy tổng hợp ngắn gọn toàn bộ các tin nhắn chưa đọc hiện tại, xếp theo mức độ quan trọng và gợi ý hội thoại cần trả lời trước.",
                                ),
                                (
                                    "Lọc việc cần làm & Deadline",
                                    "Hãy quét toàn bộ các hội thoại gần đây và lập danh sách tất cả việc cần làm (todo), người phụ trách và deadline.",
                                ),
                                (
                                    "Báo cáo các nhóm đã ghim",
                                    "Hãy tóm tắt những trao đổi quan trọng nhất trong các hội thoại đang được ghim của tôi.",
                                ),
                                (
                                    "Đánh dấu đã đọc tất cả tin",
                                    "Hãy tạo hành động đánh dấu đã đọc toàn bộ các hội thoại chưa đọc giúp tôi.",
                                ),
                                (
                                    "Đổi hình nền Liquid Glass Cực Quang",
                                    "Hãy đổi hình nền chung cho tất cả đoạn chat sang mẫu Liquid Glass Cực Quang (aurora).",
                                ),
                            ] {
                                let qbtn = egui::Button::new(
                                    RichText::new(title).size(11.6).color(pal.text_primary),
                                )
                                .fill(card_fill)
                                .stroke(Stroke::new(1.0_f32, pal.border))
                                .rounding(Rounding::same(9.0))
                                .min_size(Vec2::new(ui.available_width(), 28.0));
                                if ui
                                    .add_enabled(!self.ai_hub_loading, qbtn)
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    quick_prompt_to_send = Some(prompt.to_string());
                                }
                                ui.add_space(5.0);
                            }

                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Cài đặt AI")
                                                .size(11.5)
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
                                            RichText::new("Xóa đoạn chat")
                                                .size(11.5)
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
                                            self.ai_hub_scope.label()
                                        ))
                                        .size(14.5)
                                        .strong()
                                        .color(pal.text_primary),
                                    );
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(format!(
                                                "{} · {} hội thoại",
                                                active_ep.model, stats.visible_threads
                                            ))
                                            .size(11.5)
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
                                if self.ai_hub_messages.is_empty() {
                                    ui.add_space(28.0);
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
                                            RichText::new("Đọc toàn bộ hội thoại, tin chưa đọc, nhóm đã ghim, lịch hẹn giờ và thực hiện lệnh trực tiếp theo yêu cầu của bạn.")
                                                .size(13.0)
                                                .color(pal.text_secondary),
                                        );
                                        ui.add_space(18.0);
                                        ui.horizontal_wrapped(|ui| {
                                            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                                            for (lbl, p) in [
                                                (
                                                    "Tổng hợp tin chưa đọc",
                                                    "Tổng hợp toàn bộ tin nhắn chưa đọc hiện tại và cho tôi biết việc nào cần trả lời gấp nhất.",
                                                ),
                                                (
                                                    "Tìm việc cần làm & Deadline",
                                                    "Quét toàn bộ các nhóm và hội thoại gần đây để liệt kê việc cần làm và deadline.",
                                                ),
                                                (
                                                    "Soạn & gửi tin nhắn hộ",
                                                    "Tôi muốn nhắn tin cho một người trong danh sách hội thoại — hãy hỏi tôi muốn gửi cho ai và nội dung gì, hoặc gợi ý những người vừa nhắn tin chưa được trả lời.",
                                                ),
                                            ] {
                                                if ui
                                                    .add(
                                                        egui::Button::new(
                                                            RichText::new(lbl)
                                                                .size(12.2)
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
                                    let bubble_max_w = (content_w * 0.84).max(220.0);
                                    for (msg_idx, entry) in self.ai_hub_messages.iter().enumerate() {
                                        let fill = if entry.is_user {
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
                                        let txt_color = if entry.is_user {
                                            Color32::WHITE
                                        } else {
                                            pal.text_primary
                                        };
                                        let layout = if entry.is_user {
                                            Layout::right_to_left(Align::Min)
                                        } else {
                                            Layout::left_to_right(Align::Min)
                                        };
                                        ui.with_layout(layout, |ui| {
                                            egui::Frame::none()
                                                .fill(fill)
                                                .stroke(Stroke::new(
                                                    1.0_f32,
                                                    if entry.is_user {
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
                                                            if !entry.text.is_empty() {
                                                                ui.label(
                                                                    RichText::new(&entry.text)
                                                                        .size(13.0)
                                                                        .color(txt_color),
                                                                );
                                                            }
                                                            if !entry.actions.is_empty() {
                                                                ui.add_space(8.0);
                                                                for (act_idx, card) in
                                                                    entry.actions.iter().enumerate()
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
                                                                                        .summary_title(
                                                                                        ),
                                                                                )
                                                                                .size(12.2)
                                                                                .strong()
                                                                                .color(
                                                                                    pal.text_primary,
                                                                                ),
                                                                            );
                                                                            if let Some(body) = card
                                                                                .action
                                                                                .preview_body()
                                                                            {
                                                                                ui.add_space(3.0);
                                                                                ui.label(
                                                                                    RichText::new(
                                                                                        format!(
                                                                                            "“{body}”"
                                                                                        ),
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
                                                                                                .size(
                                                                                                    11.6,
                                                                                                )
                                                                                                .strong()
                                                                                                .color(
                                                                                                    Color32::WHITE,
                                                                                                ),
                                                                                            )
                                                                                            .fill(
                                                                                                pal.primary,
                                                                                            )
                                                                                            .rounding(
                                                                                                Rounding::same(
                                                                                                    8.0,
                                                                                                ),
                                                                                            ),
                                                                                        )
                                                                                        .on_hover_cursor(
                                                                                            CursorIcon::PointingHand,
                                                                                        )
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
                                                                                                    "Mở & chỉnh trước",
                                                                                                )
                                                                                                .size(
                                                                                                    11.6,
                                                                                                )
                                                                                                .color(
                                                                                                    pal.text_primary,
                                                                                                ),
                                                                                            )
                                                                                            .fill(
                                                                                                pal.bg_elevated,
                                                                                            )
                                                                                            .stroke(
                                                                                                Stroke::new(
                                                                                                    1.0_f32,
                                                                                                    pal.border,
                                                                                                ),
                                                                                            )
                                                                                            .rounding(
                                                                                                Rounding::same(
                                                                                                    8.0,
                                                                                                ),
                                                                                            ),
                                                                                        )
                                                                                        .on_hover_cursor(
                                                                                            CursorIcon::PointingHand,
                                                                                        )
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
                                                            if !entry.meta.is_empty() {
                                                                ui.add_space(4.0);
                                                                ui.label(
                                                                    RichText::new(&entry.meta)
                                                                        .size(10.5)
                                                                        .color(if entry.is_user {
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
                                        ui.horizontal(|ui| {
                                            ui.spinner();
                                            ui.label(
                                                RichText::new(
                                                    "Trợ lý AI đang đọc dữ liệu và phân tích yêu cầu…",
                                                )
                                                .size(12.2)
                                                .color(pal.text_secondary),
                                            );
                                        });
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
                                    .hint_text("Yêu cầu AI làm bất cứ điều gì (VD: Tổng hợp tin chưa đọc, Nhắn cho Nam..., Ghim nhóm..., Đổi hình nền...)")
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
            self.ai_hub_error = None;
            self.show_toast("Đã bắt đầu phiên trò chuyện AI mới");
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
        if let Some(prompt) = quick_prompt_to_send {
            self.trigger_ai_hub_send(ctx, prompt);
        }
    }
}
