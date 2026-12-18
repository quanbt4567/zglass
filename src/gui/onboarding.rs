//! First-run & on-demand interactive onboarding pop-up guiding users through
//! ZGlass icons, Liquid Glass wallpapers, AI Assistant, Group Board, and quick actions.

use super::theme::{lucide, ThemePalette};
use super::{SettingsTab, ZaloGuiApp};
use eframe::egui::{
    self, Align, Color32, CursorIcon, Id, Key, Layout, Margin, Order, RichText, Rounding, Sense,
    Stroke, Vec2,
};

/// Increment this constant if a future release adds major onboarding steps.
pub(super) const ONBOARDING_TOUR_VERSION: u32 = 1;
const TOTAL_STEPS: usize = 5;

struct GuidePoint {
    badge: &'static str,
    title: &'static str,
    detail: &'static str,
}

struct GuideSlide {
    icon: &'static str,
    title: &'static str,
    subtitle: &'static str,
    points: [GuidePoint; 3],
    try_label: &'static str,
}

const SLIDES: [GuideSlide; TOTAL_STEPS] = [
    GuideSlide {
        icon: lucide::IMAGE,
        title: "Chào mừng đến với ZGlass",
        subtitle: "Ứng dụng Zalo PC thuần Rust siêu nhẹ (~65–140 MB RAM) với giao diện kính mờ Liquid Glass.",
        points: [
            GuidePoint {
                badge: "Cài đặt → Giao diện",
                title: "4 hình nền Liquid Glass có sẵn (không che chữ)",
                detail: "Chọn 1 chạm Biển Đêm, Cực Quang, Rừng Sương hoặc Hoàng Hôn cho toàn bộ đoạn chat, kèm thanh trượt độ dịu nền 10%–80%.",
            },
            GuidePoint {
                badge: "i → Nền tất cả chat",
                title: "Đổi hình nền ngay trong khung trò chuyện",
                detail: "Mở bảng Thông tin hội thoại (icon i góc trên phải) để đặt nền riêng cho 1 nhóm hoặc áp dụng cho tất cả đoạn chat.",
            },
            GuidePoint {
                badge: "Ghim không giới hạn",
                title: "Phân loại Ưu tiên / Khác & Ghim nhiều hội thoại",
                detail: "Chuột phải vào bất kỳ cuộc trò chuyện nào ở cột trái để ghim, tắt thông báo hoặc chuyển sang mục Khác.",
            },
        ],
        try_label: "Mở chọn hình nền ngay",
    },
    GuideSlide {
        icon: lucide::SPARKLES,
        title: "Trợ lý AI Toàn Cục & AI ngay khung chat",
        subtitle: "Hỗ trợ Gemini, Claude, OpenAI, Groq, DeepSeek, OpenRouter và Ollama offline miễn phí.",
        points: [
            GuidePoint {
                badge: "Tab ✨ bên trái",
                title: "Trợ lý AI Toàn Cục — xem full & thực hiện lệnh",
                detail: "Bấm biểu tượng ✨ ở thanh điều hướng trái để tổng hợp tất cả tin chưa đọc, lọc deadline toàn Zalo, và ra lệnh gửi/hẹn giờ/ghim/đổi nền 1 chạm.",
            },
            GuidePoint {
                badge: "Nút ✨ AI khung chat",
                title: "Tóm tắt, gợi ý trả lời & viết lại bản nháp",
                detail: "Ngay trên thanh soạn tin nhắn, bấm ✨ AI để tóm tắt nhóm, lấy 3 câu trả lời nhanh hoặc dịch/viết lại lịch sự đoạn chữ đang gõ.",
            },
            GuidePoint {
                badge: "Cài đặt → Tiện ích",
                title: "Thiết lập API Key trong 30 giây",
                detail: "Chọn nhanh preset Google Gemini / Groq / Ollama, bấm Tải danh sách model và Kiểm tra kết nối ngay tại chỗ.",
            },
        ],
        try_label: "Mở cài đặt mô hình AI",
    },
    GuideSlide {
        icon: lucide::REFRESH,
        title: "Đồng bộ điện thoại & Bảng tin nhóm 4 tab",
        subtitle: "Giữ trọn lịch sử tin nhắn, tin đã ghim và trạng thái Đã xem hai chiều giữa điện thoại và PC.",
        points: [
            GuidePoint {
                badge: "Icon 🔄 góc dưới trái",
                title: "Đồng bộ lịch sử tin nhắn từ điện thoại",
                detail: "Bấm nút đồng bộ ở góc dưới bên trái để kéo tin cũ từ điện thoại (chỉ cần mở sẵn app Zalo trên điện thoại 1 lần đầu).",
            },
            GuidePoint {
                badge: "i → Ghi chú, ghim, bình chọn",
                title: "Bảng tin nhóm 4 tab chuẩn Zalo",
                detail: "Xem đầy đủ Tin nhắn đã ghim (kèm ảnh thu nhỏ & menu ⋯), Bình chọn, Lịch hẹn giờ và Ghi chú ngay trong cột bên phải.",
            },
            GuidePoint {
                badge: "Thanh ghim đầu nhóm",
                title: "Tự động đồng bộ tin đã ghim từ máy chủ",
                detail: "Các tin đã ghim trên điện thoại tự hiện ngay dưới tiêu đề nhóm — bấm vào để nhảy thẳng tới tin nhắn gốc.",
            },
        ],
        try_label: "Mở cài đặt đồng bộ",
    },
    GuideSlide {
        icon: lucide::COPY,
        title: "Copy ảnh thật, Xem tin gốc & Ghi âm Voice",
        subtitle: "Các thao tác hằng ngày nhanh gọn chỉ bằng chuột phải hoặc phím tắt.",
        points: [
            GuidePoint {
                badge: "Chuột phải / Ctrl+C",
                title: "Sao chép ảnh thật vào Clipboard",
                detail: "Chuột phải vào ảnh trong khung chat, Trình xem ảnh (Ctrl+C) hoặc mục Ảnh/Video để copy pixel ảnh thật và Ctrl+V dán sang mọi app.",
            },
            GuidePoint {
                badge: "Nút ⋯ ở Ảnh / File / Link",
                title: "Xem tin nhắn gốc & tác vụ nhanh bên phải",
                detail: "Trong bảng Thông tin hội thoại, bấm ⋯ hoặc chuột phải lên ảnh, file, tin thoại hay link để nhảy tới tin gốc, tải về hoặc lưu Cloud.",
            },
            GuidePoint {
                badge: "Micro & @tên",
                title: "Ghi âm/nghe Voice trong app & tag @tên xanh",
                detail: "Bấm icon micro trên thanh chat để thu âm gửi trực tiếp, nghe sóng âm ngay trên bong bóng và gõ @ để tag thành viên chuẩn xanh.",
            },
        ],
        try_label: "Mở bảng Thông tin hội thoại",
    },
    GuideSlide {
        icon: lucide::SLIDERS,
        title: "Nhật ký, Khóa PIN & Tự động cập nhật",
        subtitle: "Mọi dữ liệu lưu cục bộ trên máy bạn — an toàn, riêng tư và luôn tự cập nhật bản mới.",
        points: [
            GuidePoint {
                badge: "Thanh trái → Nhật ký",
                title: "Lướt Nhật ký bạn bè & Zalo Video",
                detail: "Bấm biểu tượng Nhật ký ở cột bên trái để xem bài đăng dạng thẻ dọc chuẩn di động và khám phá Zalo Video ngay trên PC.",
            },
            GuidePoint {
                badge: "Ctrl+L · Khóa PIN",
                title: "Khóa ứng dụng nhanh bằng mã PIN 4 số",
                detail: "Bật khóa PIN trong Cài đặt để bảo vệ đoạn chat khi rời máy; phiên đăng nhập session.json luôn được mã hóa cục bộ.",
            },
            GuidePoint {
                badge: "Nút ? góc trái",
                title: "Mở lại hướng dẫn bất cứ lúc nào",
                detail: "Bấm biểu tượng ? ở thanh bên trái (hoặc menu Avatar) nếu cần xem lại hướng dẫn. Vào Cài đặt → Cập nhật để nâng cấp 1 chạm.",
            },
        ],
        try_label: "Mở mục Cập nhật",
    },
];

impl ZaloGuiApp {
    /// Open the interactive onboarding pop-up automatically once for new users after login.
    pub(super) fn maybe_open_first_run_onboarding(&mut self) {
        if self.is_logged_in
            && self.settings.onboarding_seen_version < ONBOARDING_TOUR_VERSION
            && !self.onboarding_modal_open
            && !self.settings_modal_open
        {
            self.onboarding_modal_open = true;
            self.onboarding_step = 0;
        }
    }

    /// Close the onboarding pop-up and optionally mark the tour version as seen.
    pub(super) fn close_onboarding_modal(&mut self, mark_seen: bool) {
        self.onboarding_modal_open = false;
        if mark_seen && self.settings.onboarding_seen_version < ONBOARDING_TOUR_VERSION {
            self.settings.onboarding_seen_version = ONBOARDING_TOUR_VERSION;
            self.settings.save();
        }
    }

    /// Render the interactive 5-step Liquid Glass onboarding guide pop-up.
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
        let slide = &SLIDES[step_idx];

        let mut close_mark_seen = false;
        let mut try_action_step: Option<usize> = None;

        egui::Area::new(Id::new("zglass_onboarding_backdrop"))
            .order(Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (bg_rect, bg_resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter().rect_filled(
                    bg_rect,
                    Rounding::ZERO,
                    Color32::from_rgba_unmultiplied(4, 8, 18, 170),
                );
                if bg_resp.clicked() {
                    close_mark_seen = true;
                }
            });

        let modal_w = (screen.width() - 36.0).clamp(320.0_f32, 560.0_f32);
        let card_fill = if pal.is_glass {
            if pal.is_dark {
                Color32::from_rgba_unmultiplied(15, 21, 35, 242)
            } else {
                Color32::from_rgba_unmultiplied(248, 251, 255, 246)
            }
        } else {
            pal.bg_elevated
        };
        let point_fill = if pal.is_dark {
            Color32::from_rgba_unmultiplied(255, 255, 255, 10)
        } else {
            Color32::from_rgba_unmultiplied(10, 22, 48, 8)
        };

        egui::Area::new(Id::new("zglass_onboarding_card"))
            .order(Order::Tooltip)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(card_fill)
                    .stroke(Stroke::new(1.2_f32, pal.glass_rim_edge))
                    .rounding(Rounding::same(18.0))
                    .shadow(egui::epaint::Shadow {
                        offset: Vec2::new(0.0, 14.0),
                        blur: 36.0,
                        spread: 0.0,
                        color: Color32::from_black_alpha(120),
                    })
                    .inner_margin(Margin::symmetric(22.0, 18.0))
                    .show(ui, |ui| {
                        ui.set_width(modal_w - 44.0);
                        ui.set_max_width(modal_w - 44.0);

                        ui.horizontal(|ui| {
                            egui::Frame::none()
                                .fill(pal.soft_tint(pal.primary))
                                .stroke(Stroke::new(1.0_f32, pal.soft_stroke(pal.primary)))
                                .rounding(Rounding::same(99.0))
                                .inner_margin(Margin::symmetric(10.0, 3.0))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "{} Hướng dẫn nhanh · Bước {}/{}",
                                            lucide::SPARKLES,
                                            step_idx + 1,
                                            TOTAL_STEPS
                                        ))
                                        .size(11.2)
                                        .strong()
                                        .color(pal.primary_hover),
                                    );
                                });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(lucide::X)
                                                .size(13.0)
                                                .color(pal.text_secondary),
                                        )
                                        .fill(pal.bg_input)
                                        .stroke(Stroke::new(1.0_f32, pal.border))
                                        .rounding(Rounding::same(8.0))
                                        .min_size(Vec2::new(26.0, 24.0)),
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
                                                .size(11.5)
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

                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 12.0;
                            let (icon_r, _) = ui.allocate_exact_size(Vec2::splat(42.0), Sense::hover());
                            ui.painter().rect_filled(
                                icon_r,
                                Rounding::same(12.0),
                                pal.soft_tint(pal.primary),
                            );
                            ui.painter().rect_stroke(
                                icon_r,
                                Rounding::same(12.0),
                                Stroke::new(1.0_f32, pal.soft_stroke(pal.primary)),
                            );
                            ui.painter().text(
                                icon_r.center(),
                                egui::Align2::CENTER_CENTER,
                                slide.icon,
                                egui::FontId::proportional(19.0),
                                pal.primary_hover,
                            );
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 3.0;
                                ui.label(
                                    RichText::new(slide.title)
                                        .size(16.5)
                                        .strong()
                                        .color(pal.text_primary),
                                );
                                ui.label(
                                    RichText::new(slide.subtitle)
                                        .size(12.2)
                                        .color(pal.text_secondary),
                                );
                            });
                        });

                        ui.add_space(14.0);
                        for pt in &slide.points {
                            egui::Frame::none()
                                .fill(point_fill)
                                .stroke(Stroke::new(1.0_f32, pal.border.gamma_multiply(0.7)))
                                .rounding(Rounding::same(12.0))
                                .inner_margin(Margin::symmetric(12.0, 9.0))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing = Vec2::new(8.0, 4.0);
                                        egui::Frame::none()
                                            .fill(pal.soft_tint(pal.primary))
                                            .stroke(Stroke::new(
                                                1.0_f32,
                                                pal.soft_stroke(pal.primary),
                                            ))
                                            .rounding(Rounding::same(6.0))
                                            .inner_margin(Margin::symmetric(7.0, 2.0))
                                            .show(ui, |ui| {
                                                ui.label(
                                                    RichText::new(pt.badge)
                                                        .size(10.8)
                                                        .strong()
                                                        .color(pal.primary_hover),
                                                );
                                            });
                                        ui.label(
                                            RichText::new(pt.title)
                                                .size(12.6)
                                                .strong()
                                                .color(pal.text_primary),
                                        );
                                    });
                                    ui.add_space(4.0);
                                    ui.label(
                                        RichText::new(pt.detail)
                                            .size(11.8)
                                            .color(pal.text_secondary),
                                    );
                                });
                            ui.add_space(8.0);
                        }

                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            for i in 0..TOTAL_STEPS {
                                let active = i == step_idx;
                                let sz = Vec2::new(if active { 22.0 } else { 8.0 }, 8.0);
                                let (dot_r, dot_resp) = ui.allocate_exact_size(sz, Sense::click());
                                ui.painter().rect_filled(
                                    dot_r,
                                    Rounding::same(4.0),
                                    if active {
                                        pal.primary
                                    } else {
                                        pal.border
                                    },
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
                                            RichText::new(slide.try_label)
                                                .size(11.5)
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

                        ui.add_space(12.0);
                        ui.separator();
                        ui.add_space(10.0);

                        ui.horizontal(|ui| {
                            if step_idx > 0
                                && ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("← Quay lại")
                                                .size(12.2)
                                                .color(pal.text_primary),
                                        )
                                        .fill(pal.bg_input)
                                        .stroke(Stroke::new(1.0_f32, pal.border))
                                        .rounding(Rounding::same(9.0))
                                        .min_size(Vec2::new(92.0, 32.0)),
                                    )
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    self.onboarding_step = step_idx.saturating_sub(1);
                                }

                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let is_last = step_idx + 1 >= TOTAL_STEPS;
                                let next_lbl = if is_last {
                                    "Bắt đầu dùng ZGlass"
                                } else {
                                    "Tiếp theo →"
                                };
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(next_lbl)
                                                .size(12.5)
                                                .strong()
                                                .color(Color32::WHITE),
                                        )
                                        .fill(pal.primary)
                                        .rounding(Rounding::same(9.0))
                                        .min_size(Vec2::new(
                                            if is_last { 150.0 } else { 112.0 },
                                            32.0,
                                        )),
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

        if let Some(step) = try_action_step {
            self.close_onboarding_modal(true);
            match step {
                0 => {
                    self.settings_modal_open = true;
                    self.settings_tab = SettingsTab::Appearance;
                }
                1 => {
                    self.settings_modal_open = true;
                    self.settings_tab = SettingsTab::Utilities;
                }
                2 => {
                    self.settings_modal_open = true;
                    self.settings_tab = SettingsTab::Sync;
                }
                3 => {
                    self.ai_tab_open = false;
                    self.contacts_view_open = false;
                    self.feed_modal_open = false;
                    self.info_drawer_open = true;
                }
                _ => {
                    self.settings_modal_open = true;
                    self.settings_tab = SettingsTab::Update;
                }
            }
        } else if close_mark_seen {
            self.close_onboarding_modal(true);
        }
    }
}
