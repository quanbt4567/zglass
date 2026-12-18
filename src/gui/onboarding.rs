//! Interactive Spotlight Coachmark tour that highlights each real ZGlass button
//! with a dark cutout mask, glowing spotlight ring, and directional arrow pointing
//! straight at the exact control being explained.

use super::theme::{lucide, ThemePalette};
use super::{SettingsTab, ZaloGuiApp};
use eframe::egui::{
    self, Align, Color32, CursorIcon, Id, Key, Layout, Margin, Order, Pos2, Rect, RichText,
    Rounding, Sense, Stroke, Vec2,
};

/// Increment this constant whenever the guided spotlight tour is updated.
pub(super) const ONBOARDING_TOUR_VERSION: u32 = 2;
const TOTAL_STEPS: usize = 6;

#[derive(Clone, Copy)]
enum TourTarget {
    AiTab,
    ComposerAi,
    InfoDrawerBtn,
    FeedTab,
    SyncBtn,
    SettingsBtn,
}

#[derive(Clone, Copy)]
enum CardPlacement {
    RightOfTarget,
    LeftOfTarget,
    AboveTarget,
}

struct SpotlightStep {
    target: TourTarget,
    placement: CardPlacement,
    icon: &'static str,
    title: &'static str,
    body: &'static str,
    tip: &'static str,
    try_label: &'static str,
}

const SPOTLIGHT_STEPS: [SpotlightStep; TOTAL_STEPS] = [
    SpotlightStep {
        target: TourTarget::AiTab,
        placement: CardPlacement::RightOfTarget,
        icon: lucide::SPARKLES,
        title: "Tab Trợ lý AI Toàn Cục",
        body: "Bấm vào biểu tượng ✨ ở đây để mở không gian AI đọc toàn bộ hội thoại, tin chưa đọc, nhóm đã ghim và lịch hẹn giờ.",
        tip: "Có thể ra lệnh 1 chạm: tổng hợp tin chưa đọc, lọc deadline, soạn/gửi tin, hẹn giờ, ghim hoặc đổi hình nền.",
        try_label: "Mở Tab AI ngay",
    },
    SpotlightStep {
        target: TourTarget::ComposerAi,
        placement: CardPlacement::AboveTarget,
        icon: lucide::SPARKLES,
        title: "Trợ lý AI ngay trong khung chat",
        body: "Bấm nút ✨ AI trên thanh soạn tin để tóm tắt nhanh đoạn chat đang mở, trích xuất việc cần làm hoặc lấy 3 gợi ý trả lời nhanh.",
        tip: "Khi đã gõ sẵn chữ trong ô nhập, bấm ✨ AI để viết lại lịch sự, ngắn gọn, sửa chính tả hoặc dịch Anh/Việt.",
        try_label: "Cấu hình API Key AI",
    },
    SpotlightStep {
        target: TourTarget::InfoDrawerBtn,
        placement: CardPlacement::LeftOfTarget,
        icon: lucide::IMAGE,
        title: "Thông tin nhóm, Bảng tin 4 tab & Hình nền",
        body: "Bấm nút (i) ở góc trên phải để mở bảng thông tin: đổi Nền tất cả chat, xem Bảng tin nhóm 4 tab (Tin ghim · Bình chọn · Lịch · Ghi chú).",
        tip: "Chuột phải hoặc bấm ⋯ lên Ảnh / File / Link trong bảng này để Xem tin nhắn gốc hoặc Sao chép ảnh thật (Ctrl+C/Ctrl+V).",
        try_label: "Mở bảng Thông tin",
    },
    SpotlightStep {
        target: TourTarget::FeedTab,
        placement: CardPlacement::RightOfTarget,
        icon: lucide::GLOBE,
        title: "Nhật ký bạn bè & Zalo Video",
        body: "Bấm biểu tượng này để lướt Nhật ký dạng thẻ dọc chuẩn di động, xem ảnh HD và khám phá Zalo Video ngay trong ZGlass.",
        tip: "Giữ nguyên hiệu ứng kính mờ Liquid Glass đồng nhất với toàn bộ cửa sổ.",
        try_label: "Mở Nhật ký",
    },
    SpotlightStep {
        target: TourTarget::SyncBtn,
        placement: CardPlacement::RightOfTarget,
        icon: lucide::REFRESH,
        title: "Đồng bộ tin nhắn từ điện thoại",
        body: "Bấm nút đồng bộ này khi cần kéo lịch sử tin nhắn cũ từ điện thoại vào SQLite cục bộ trên máy tính.",
        tip: "Mẹo: Chỉ cần mở sẵn app Zalo trên điện thoại 1 lần đầu để kéo lịch sử cũ; nhắn tin hằng ngày không cần mở điện thoại.",
        try_label: "Mở bảng Đồng bộ",
    },
    SpotlightStep {
        target: TourTarget::SettingsBtn,
        placement: CardPlacement::RightOfTarget,
        icon: lucide::SLIDERS,
        title: "Cài đặt · 4 Hình nền Liquid Glass & Cập nhật",
        body: "Bấm biểu tượng bánh răng để chọn 4 hình nền Liquid Glass có sẵn (dịu giữa, không che chữ), chỉnh độ phủ nền, khóa PIN (Ctrl+L) và cập nhật tự động.",
        tip: "Cần xem lại hướng dẫn? Bấm nút (?) ngay phía trên nút Đồng bộ bất cứ lúc nào.",
        try_label: "Mở chọn Hình nền",
    },
];

impl ZaloGuiApp {
    /// Open the interactive spotlight tour automatically once for new users after login.
    pub(super) fn maybe_open_first_run_onboarding(&mut self) {
        if self.is_logged_in
            && self.settings.onboarding_seen_version < ONBOARDING_TOUR_VERSION
            && !self.onboarding_modal_open
            && !self.settings_modal_open
        {
            self.start_onboarding_tour();
        }
    }

    /// Start the spotlight tour from step 0 and return to the main chat workspace so every target icon is visible.
    pub(super) fn start_onboarding_tour(&mut self) {
        self.ai_tab_open = false;
        self.contacts_view_open = false;
        self.feed_modal_open = false;
        self.onboarding_modal_open = true;
        self.onboarding_step = 0;
    }

    /// Close the spotlight tour and optionally persist that the user has seen this tour version.
    pub(super) fn close_onboarding_modal(&mut self, mark_seen: bool) {
        self.onboarding_modal_open = false;
        if mark_seen && self.settings.onboarding_seen_version < ONBOARDING_TOUR_VERSION {
            self.settings.onboarding_seen_version = ONBOARDING_TOUR_VERSION;
            self.settings.save();
        }
    }

    fn resolve_tour_target_rect(&self, target: TourTarget) -> Option<Rect> {
        match target {
            TourTarget::AiTab => self.tour_ai_tab_rect,
            TourTarget::ComposerAi => self.tour_composer_ai_rect,
            TourTarget::InfoDrawerBtn => self.tour_info_btn_rect,
            TourTarget::FeedTab => self.tour_feed_rect,
            TourTarget::SyncBtn => self.sync_btn_rect,
            TourTarget::SettingsBtn => self.tour_settings_rect,
        }
        .filter(|r| r.width() > 2.0 && r.height() > 2.0)
    }

    /// Render the interactive Spotlight Coachmark tour pointing straight at each target control.
    pub(super) fn render_onboarding_modal(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        if !self.onboarding_modal_open {
            return;
        }

        let screen = ctx.screen_rect();
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.close_onboarding_modal(true);
            return;
        }
        if ctx.input(|i| i.key_pressed(Key::ArrowRight)) && self.onboarding_step + 1 < TOTAL_STEPS {
            self.onboarding_step += 1;
        }
        if ctx.input(|i| i.key_pressed(Key::ArrowLeft)) && self.onboarding_step > 0 {
            self.onboarding_step -= 1;
        }

        let step_idx = self.onboarding_step.min(TOTAL_STEPS - 1);
        let step = &SPOTLIGHT_STEPS[step_idx];
        let target_rect = self.resolve_tour_target_rect(step.target);
        let hole = target_rect.map(|r| r.expand(6.0).intersect(screen));

        let mut close_mark_seen = false;
        let mut try_action_step: Option<usize> = None;

        let scrim_col = Color32::from_rgba_unmultiplied(4, 8, 18, 178);
        let card_w = (screen.width() - 32.0).clamp(280.0_f32, 376.0_f32);
        let est_card_h = 248.0_f32;
        let pad = 14.0_f32;
        let max_x = (screen.right() - card_w - pad).max(screen.left() + pad);
        let max_y = (screen.bottom() - est_card_h - pad).max(screen.top() + pad);

        let card_pos = if let Some(h) = hole {
            let (raw_x, raw_y) = match step.placement {
                CardPlacement::RightOfTarget => {
                    (h.right() + 26.0, h.center().y - est_card_h * 0.42)
                }
                CardPlacement::LeftOfTarget => {
                    (h.left() - card_w - 26.0, h.top() + 4.0)
                }
                CardPlacement::AboveTarget => {
                    (h.center().x - card_w * 0.42, h.top() - est_card_h - 26.0)
                }
            };
            Pos2::new(
                raw_x.clamp(screen.left() + pad, max_x),
                raw_y.clamp(screen.top() + pad, max_y),
            )
        } else {
            Pos2::new(
                ((screen.width() - card_w) * 0.5).max(pad) + screen.left(),
                ((screen.height() - est_card_h) * 0.5).max(pad) + screen.top(),
            )
        };

        let card_bounds_est = Rect::from_min_size(card_pos, Vec2::new(card_w, est_card_h));

        egui::Area::new(Id::new("zglass_onboarding_spotlight_mask"))
            .order(Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (full_r, bg_resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                let p = ui.painter();
                if let Some(h) = hole {
                    let top_r = Rect::from_min_max(full_r.min, Pos2::new(full_r.right(), h.top()));
                    let bot_r = Rect::from_min_max(Pos2::new(full_r.left(), h.bottom()), full_r.max);
                    let left_r =
                        Rect::from_min_max(Pos2::new(full_r.left(), h.top()), Pos2::new(h.left(), h.bottom()));
                    let right_r =
                        Rect::from_min_max(Pos2::new(h.right(), h.top()), Pos2::new(full_r.right(), h.bottom()));
                    for seg in [top_r, bot_r, left_r, right_r] {
                        if seg.width() > 0.0 && seg.height() > 0.0 {
                            p.rect_filled(seg, Rounding::ZERO, scrim_col);
                        }
                    }

                    p.rect_stroke(
                        h.expand(3.0),
                        Rounding::same(14.0),
                        Stroke::new(5.0_f32, pal.primary.linear_multiply(0.38)),
                    );
                    p.rect_stroke(
                        h,
                        Rounding::same(12.0),
                        Stroke::new(2.2_f32, pal.primary_hover),
                    );

                    let (from_pt, to_pt) = match step.placement {
                        CardPlacement::RightOfTarget => (
                            Pos2::new(
                                card_bounds_est.left(),
                                h.center().y.clamp(
                                    card_bounds_est.top() + 26.0,
                                    card_bounds_est.bottom() - 26.0,
                                ),
                            ),
                            Pos2::new(h.right() + 5.0, h.center().y),
                        ),
                        CardPlacement::LeftOfTarget => (
                            Pos2::new(
                                card_bounds_est.right(),
                                h.center().y.clamp(
                                    card_bounds_est.top() + 26.0,
                                    card_bounds_est.bottom() - 26.0,
                                ),
                            ),
                            Pos2::new(h.left() - 5.0, h.center().y),
                        ),
                        CardPlacement::AboveTarget => (
                            Pos2::new(
                                h.center().x.clamp(
                                    card_bounds_est.left() + 28.0,
                                    card_bounds_est.right() - 28.0,
                                ),
                                card_bounds_est.bottom(),
                            ),
                            Pos2::new(h.center().x, h.top() - 5.0),
                        ),
                    };

                    let delta = to_pt - from_pt;
                    let len = delta.length();
                    if len > 8.0 {
                        let dir = delta / len;
                        let perp = Vec2::new(-dir.y, dir.x);
                        let shaft_end = to_pt - dir * 10.0;
                        p.line_segment(
                            [from_pt, shaft_end],
                            Stroke::new(2.4_f32, pal.primary_hover),
                        );
                        let tri = vec![
                            to_pt,
                            shaft_end + perp * 6.5,
                            shaft_end - perp * 6.5,
                        ];
                        p.add(egui::Shape::convex_polygon(
                            tri,
                            pal.primary_hover,
                            Stroke::NONE,
                        ));
                        p.circle_filled(from_pt, 3.5, pal.primary_hover);
                    }
                } else {
                    p.rect_filled(full_r, Rounding::ZERO, scrim_col);
                }

                if bg_resp.clicked() {
                    if let Some(h) = hole {
                        if bg_resp.interact_pointer_pos().is_some_and(|pos| h.contains(pos)) {
                            try_action_step = Some(step_idx);
                        } else {
                            close_mark_seen = true;
                        }
                    } else {
                        close_mark_seen = true;
                    }
                }
            });

        let card_fill = if pal.is_glass {
            if pal.is_dark {
                Color32::from_rgba_unmultiplied(15, 22, 38, 246)
            } else {
                Color32::from_rgba_unmultiplied(249, 252, 255, 248)
            }
        } else {
            pal.bg_elevated
        };
        let tip_fill = if pal.is_dark {
            Color32::from_rgba_unmultiplied(56, 189, 248, 22)
        } else {
            Color32::from_rgba_unmultiplied(10, 132, 255, 18)
        };

        egui::Area::new(Id::new("zglass_onboarding_coachmark"))
            .order(Order::Tooltip)
            .fixed_pos(card_pos)
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(card_fill)
                    .stroke(Stroke::new(1.5_f32, pal.primary_hover))
                    .rounding(Rounding::same(16.0))
                    .shadow(egui::epaint::Shadow {
                        offset: Vec2::new(0.0, 12.0),
                        blur: 30.0,
                        spread: 0.0,
                        color: Color32::from_black_alpha(135),
                    })
                    .inner_margin(Margin::symmetric(18.0, 15.0))
                    .show(ui, |ui| {
                        ui.set_width(card_w - 36.0);
                        ui.set_max_width(card_w - 36.0);

                        ui.horizontal(|ui| {
                            egui::Frame::none()
                                .fill(pal.soft_tint(pal.primary))
                                .stroke(Stroke::new(1.0_f32, pal.soft_stroke(pal.primary)))
                                .rounding(Rounding::same(99.0))
                                .inner_margin(Margin::symmetric(9.0, 2.5))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "{} Bước {}/{}",
                                            step.icon,
                                            step_idx + 1,
                                            TOTAL_STEPS
                                        ))
                                        .size(11.0)
                                        .strong()
                                        .color(pal.primary_hover),
                                    );
                                });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(lucide::X)
                                                .size(12.5)
                                                .color(pal.text_secondary),
                                        )
                                        .fill(pal.bg_input)
                                        .stroke(Stroke::new(1.0_f32, pal.border))
                                        .rounding(Rounding::same(7.0))
                                        .min_size(Vec2::new(24.0, 22.0)),
                                    )
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .on_hover_text("Đóng hướng dẫn (Esc)")
                                    .clicked()
                                {
                                    close_mark_seen = true;
                                }
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Bỏ qua")
                                                .size(11.2)
                                                .color(pal.text_muted),
                                        )
                                        .fill(Color32::TRANSPARENT)
                                        .frame(false),
                                    )
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    close_mark_seen = true;
                                }
                            });
                        });

                        ui.add_space(10.0);
                        ui.label(
                            RichText::new(step.title)
                                .size(15.2)
                                .strong()
                                .color(pal.text_primary),
                        );
                        ui.add_space(5.0);
                        ui.label(
                            RichText::new(step.body)
                                .size(12.4)
                                .color(pal.text_primary),
                        );
                        ui.add_space(8.0);
                        egui::Frame::none()
                            .fill(tip_fill)
                            .stroke(Stroke::new(1.0_f32, pal.soft_stroke(pal.primary)))
                            .rounding(Rounding::same(10.0))
                            .inner_margin(Margin::symmetric(10.0, 7.0))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(
                                    RichText::new(step.tip)
                                        .size(11.4)
                                        .color(pal.text_secondary),
                                );
                            });

                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            for i in 0..TOTAL_STEPS {
                                let active = i == step_idx;
                                let sz = Vec2::new(if active { 18.0 } else { 7.0 }, 7.0);
                                let (dot_r, dot_resp) = ui.allocate_exact_size(sz, Sense::click());
                                ui.painter().rect_filled(
                                    dot_r,
                                    Rounding::same(3.5),
                                    if active { pal.primary } else { pal.border },
                                );
                                if dot_resp
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    self.onboarding_step = i;
                                }
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(step.try_label)
                                                .size(11.2)
                                                .color(pal.primary_hover),
                                        )
                                        .fill(pal.soft_tint(pal.primary))
                                        .stroke(Stroke::new(1.0_f32, pal.soft_stroke(pal.primary)))
                                        .rounding(Rounding::same(8.0)),
                                    )
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    try_action_step = Some(step_idx);
                                }
                            });
                        });

                        ui.add_space(10.0);
                        ui.separator();
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if step_idx > 0
                                && ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("← Lùi")
                                                .size(12.0)
                                                .color(pal.text_primary),
                                        )
                                        .fill(pal.bg_input)
                                        .stroke(Stroke::new(1.0_f32, pal.border))
                                        .rounding(Rounding::same(8.0))
                                        .min_size(Vec2::new(72.0, 30.0)),
                                    )
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    self.onboarding_step = step_idx.saturating_sub(1);
                                }

                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let is_last = step_idx + 1 >= TOTAL_STEPS;
                                let next_lbl = if is_last {
                                    "Hoàn tất"
                                } else {
                                    "Tiếp theo →"
                                };
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(next_lbl)
                                                .size(12.2)
                                                .strong()
                                                .color(Color32::WHITE),
                                        )
                                        .fill(pal.primary)
                                        .rounding(Rounding::same(8.0))
                                        .min_size(Vec2::new(104.0, 30.0)),
                                    )
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    if is_last {
                                        close_mark_seen = true;
                                    } else {
                                        self.onboarding_step = (step_idx + 1).min(TOTAL_STEPS - 1);
                                    }
                                }
                            });
                        });
                    });
            });

        if let Some(step_num) = try_action_step {
            self.close_onboarding_modal(true);
            match step_num {
                0 => {
                    self.ai_tab_open = true;
                }
                1 => {
                    self.settings_modal_open = true;
                    self.settings_tab = SettingsTab::Utilities;
                }
                2 => {
                    self.info_drawer_open = true;
                }
                3 => {
                    self.feed_modal_open = true;
                    self.trigger_feed_timeline_load();
                }
                4 => {
                    self.sync_popover_open = true;
                }
                _ => {
                    self.settings_modal_open = true;
                    self.settings_tab = SettingsTab::Appearance;
                }
            }
        } else if close_mark_seen {
            self.close_onboarding_modal(true);
        }
    }
}
