//! PATRAN 船体线型坐标提取工具（Rust + egui 版）
//!
//! 与 Python 版功能、输出格式、提示文案完全一致，编译为单个 exe，无需运行时依赖。
//! 界面沿用 v2.0 的扁平卡片风格：分段标签、参数三列等宽、状态栏反馈、快捷键。

#![cfg_attr(all(not(debug_assertions), not(feature = "console")), windows_subsystem = "windows")]

use patran_core as logic;
use eframe::egui::{self, Align, Align2, Color32, FontFamily, FontId, Layout, Margin, RichText,
                   Rounding, Stroke, TextStyle, Vec2};
use patran_core::{parse_f64, parse_int, ParseErrorKind};

// ==================== 主题色 ====================
const BG: Color32 = Color32::from_rgb(0xF2, 0xF4, 0xF8);
const CARD: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
const BORDER: Color32 = Color32::from_rgb(0xE2, 0xE7, 0xF0);
const FIELD_BG: Color32 = Color32::from_rgb(0xF2, 0xF5, 0xFA);      // 输入框填充：与白卡明显区分
const READONLY_BG: Color32 = Color32::from_rgb(0xEF, 0xF3, 0xF9);   // 只读结果区：再深一档
const FIELD_BORDER: Color32 = Color32::from_rgb(0xC2, 0xCE, 0xE2);  // 静止边框（要能在白卡上直接看见）
const FIELD_BORDER_HOVER: Color32 = Color32::from_rgb(0x8F, 0xA3, 0xC6); // 悬停/聚焦边框
const AUTHOR: &str = "王岩浩";
const TEXT: Color32 = Color32::from_rgb(0x1B, 0x21, 0x30);
const MUTED: Color32 = Color32::from_rgb(0x78, 0x82, 0x9A);
const SCROLL_HANDLE: Color32 = Color32::from_rgb(0xC2, 0xCE, 0xE2);
const SCROLL_HANDLE_HOVER: Color32 = Color32::from_rgb(0x8F, 0xA3, 0xC6);
const FAINT: Color32 = Color32::from_rgb(0xA3, 0xAB, 0xBB);
const ACCENT: Color32 = Color32::from_rgb(0x2F, 0x6B, 0xFF);
const ACCENT_DARK: Color32 = Color32::from_rgb(0x1E, 0x53, 0xDA);
const ACCENT_LIGHT: Color32 = Color32::from_rgb(0xEA, 0xF0, 0xFF);
const HOVER: Color32 = Color32::from_rgb(0xE9, 0xEE, 0xF8);
const GREEN: Color32 = Color32::from_rgb(0x0F, 0xA9, 0x68);

// ==================== 嵌入资源 ====================
const APP_ICON_RGBA: &[u8] = include_bytes!("../assets/icon_256.rgba");
const APP_ICON_SIZE: u32 = 256;
const CJK_FONT: &[u8] = include_bytes!("../assets/NotoSansSC-Regular.subset.otf");

// ==================== 页面数据 ====================
const MODE_TITLES: [&str; 3] = ["水线面", "横剖面", "纵剖面"];

#[derive(Clone, Copy, PartialEq)]
enum FieldKind {
    Float,
    Int,
    Text,
}

struct FieldDef {
    label: &'static str,
    default: &'static str,
    kind: FieldKind,
}

fn field_defs(mode: usize) -> [FieldDef; 3] {
    match mode {
        0 => [
            FieldDef { label: "X 偏移", default: "0", kind: FieldKind::Float },
            FieldDef { label: "Y 偏移", default: "0", kind: FieldKind::Float },
            FieldDef { label: "自定义 Z", default: "0", kind: FieldKind::Text },
        ],
        1 => [
            FieldDef { label: "自定义 X", default: "0", kind: FieldKind::Int },
            FieldDef { label: "Y 偏移", default: "0", kind: FieldKind::Float },
            FieldDef { label: "Z 偏移", default: "0", kind: FieldKind::Float },
        ],
        _ => [
            FieldDef { label: "X 偏移", default: "0", kind: FieldKind::Float },
            FieldDef { label: "自定义 Y", default: "0", kind: FieldKind::Text },
            FieldDef { label: "Z 偏移", default: "0", kind: FieldKind::Float },
        ],
    }
}

fn mode_hint(mode: usize) -> &'static str {
    match mode {
        0 => "把水线点换算到目标 Z 平面",
        1 => "固定 X，点序自动反转",
        _ => "固定 Y，X / Z 平移",
    }
}

fn mode_sample(mode: usize) -> &'static str {
    match mode {
        0 => "X= 1200.5 Y= -32.4\nX= 1240.0 Y= -30.1",
        1 => "X= 12.5 Y= 3400.0\nX= 18.0 Y= 3720.5",
        _ => "X= 3200.0 Y= 5.5\nX= 3460.0 Y= 6.2",
    }
}

#[derive(Default)]
struct Tab {
    fields: [String; 3],
    raw: String,
    result: String,
    count: usize,
    /// 仅横剖面使用：输出 Y 取绝对值（按左舷建模）
    abs_y: bool,
}

impl Tab {
    fn new(mode: usize) -> Self {
        let defs = field_defs(mode);
        Self {
            fields: [
                defs[0].default.to_string(),
                defs[1].default.to_string(),
                defs[2].default.to_string(),
            ],
            raw: String::new(),
            result: String::new(),
            count: 0,
            abs_y: false,
        }
    }

    fn reset(&mut self, mode: usize) {
        *self = Tab::new(mode);
    }
}

struct DialogBox {
    title: String,
    message: String,
}

enum Tone {
    Ok,
    Neutral,
}

struct App {
    mode: usize,
    tabs: [Tab; 3],
    status: String,
    status_tone: Tone,
    dialog: Option<DialogBox>,
    /// 转换成功后把页面滚到结果区，长文本也不用自己往下拖
    scroll_to_result: bool,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        install_fonts(&cc.egui_ctx);
        install_style(&cc.egui_ctx);

        let mut tabs = [Tab::default(), Tab::default(), Tab::default()];
        for (i, tab) in tabs.iter_mut().enumerate() {
            *tab = Tab::new(i);
        }

        Self {
            mode: 0,
            tabs,
            status: "就绪".to_string(),
            status_tone: Tone::Ok,
            dialog: None,
            scroll_to_result: false,
        }
    }

    fn set_status(&mut self, text: impl Into<String>, tone: Tone) {
        self.status = text.into();
        self.status_tone = tone;
    }

    fn error(&mut self, title: &str, message: impl Into<String>) {
        self.dialog = Some(DialogBox {
            title: title.to_string(),
            message: message.into(),
        });
    }

    // ---------- 换算 ----------
    fn do_convert(&mut self) {
        let mode = self.mode;
        let defs = field_defs(mode);
        let tab = &self.tabs[mode];

        // 1. 参数校验（提示文案与原版一致）
        let mut numbers = [0.0f64; 3];
        let mut int_field = 0i64;
        let mut text_field = String::new();

        for (i, def) in defs.iter().enumerate() {
            let raw = tab.fields[i].trim().to_string();
            match def.kind {
                FieldKind::Float => match parse_f64(&raw) {
                    Some(v) => numbers[i] = v,
                    None => return self.error("错误", "请输入有效的数字"),
                },
                FieldKind::Int => match parse_int(&raw) {
                    Some(v) => int_field = v,
                    None => return self.error("错误", "请输入有效的数字"),
                },
                FieldKind::Text => {
                    if raw.is_empty() {
                        let msg = if mode == 1 { "请输入自定义 X 值" } else if mode == 0 {
                            "请输入自定义 Z 值"
                        } else {
                            "请输入自定义 Y 值"
                        };
                        return self.error("错误", msg);
                    }
                    text_field = raw;
                }
            }
        }

        if tab.raw.trim().is_empty() {
            return self.error("提示", "请先粘贴原始坐标文本");
        }

        // 2. 换算
        let abs_y = tab.abs_y;
        let result = match mode {
            0 => logic::convert_waterline(&tab.raw, numbers[0], numbers[1], &text_field),
            1 => logic::convert_cross(&tab.raw, int_field, numbers[1], numbers[2], abs_y),
            _ => logic::convert_longitudinal(&tab.raw, numbers[0], numbers[2], &text_field),
        };

        match result {
            Ok(conv) => {
                let count = conv.lines.len();
                let skipped = conv.skipped;
                let tab = &mut self.tabs[mode];
                tab.result = conv.lines.join(" ");
                tab.count = count;
                self.scroll_to_result = count > 0;
                let mut msg = if skipped > 0 {
                    format!("转换完成，共 {} 个点（已忽略 {} 行非坐标内容）", count, skipped)
                } else {
                    format!("转换完成，共 {} 个点", count)
                };
                if mode == 1 && abs_y {
                    msg.push_str("，Y 已取绝对值");
                }
                self.set_status(msg, Tone::Ok);
            }
            Err(err) => match err.kind {
                ParseErrorKind::NoPoints => {
                    let tab = &mut self.tabs[mode];
                    tab.result.clear();
                    tab.count = 0;
                    self.error(
                        "未找到坐标",
                        "文本里没有同时包含 X= 与 Y= 的行，请检查粘贴内容，或点“填充示例”查看格式",
                    )
                }
            },
        }
    }

    fn copy_result(&mut self, ctx: &egui::Context) {
        let tab = &self.tabs[self.mode];
        if tab.result.trim().is_empty() {
            return self.error("提示", "没有可复制的结果");
        }
        let text = tab.result.clone();
        let count = tab.count;
        ctx.output_mut(|o| o.copied_text = text);
        self.set_status(format!("结果已复制到剪贴板，共 {} 个点", count), Tone::Ok);
    }

    fn clear_tab(&mut self) {
        let mode = self.mode;
        self.tabs[mode].reset(mode);
        self.set_status("已清空当前页", Tone::Neutral);
    }

    fn fill_sample(&mut self) {
        let sample = mode_sample(self.mode);
        let tab = &mut self.tabs[self.mode];
        if !tab.raw.is_empty() {
            tab.raw.push('\n');
        }
        tab.raw.push_str(sample);
        self.set_status("已填入示例数据，可直接点击“开始转换”试用", Tone::Ok);
    }
}

// ==================== 字体与样式 ====================
fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "cjk".to_owned(),
        egui::FontData::from_static(CJK_FONT).into(),
    );
    if let Some(list) = fonts.families.get_mut(&FontFamily::Proportional) {
        list.insert(0, "cjk".to_owned());
    }
    if let Some(list) = fonts.families.get_mut(&FontFamily::Monospace) {
        list.push("cjk".to_owned());
    }
    ctx.set_fonts(fonts);
}

fn install_style(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    style.spacing.scroll.floating = false; // 滚动条占位，不压住文本末列

    style.text_styles = [
        (TextStyle::Heading, FontId::new(19.0, FontFamily::Proportional)),
        (TextStyle::Body, FontId::new(14.0, FontFamily::Proportional)),
        (TextStyle::Button, FontId::new(14.0, FontFamily::Proportional)),
        (TextStyle::Small, FontId::new(12.0, FontFamily::Proportional)),
        (TextStyle::Monospace, FontId::new(13.5, FontFamily::Monospace)),
    ]
    .into();

    let mut v = egui::Visuals::light();
    v.panel_fill = BG;
    v.window_fill = CARD;
    v.extreme_bg_color = FIELD_BG;
    v.override_text_color = Some(TEXT);
    v.selection.bg_fill = ACCENT_LIGHT;
    v.selection.stroke = Stroke::new(1.0_f32, ACCENT);
    v.widgets.noninteractive.bg_fill = CARD;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    v.widgets.inactive.bg_fill = FIELD_BG;
    v.widgets.inactive.weak_bg_fill = CARD;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, FIELD_BORDER);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    v.widgets.hovered.bg_fill = ACCENT_LIGHT;
    v.widgets.hovered.weak_bg_fill = ACCENT_LIGHT;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, FIELD_BORDER_HOVER);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT);
    v.widgets.active.bg_fill = ACCENT_LIGHT;
    v.widgets.active.weak_bg_fill = ACCENT_LIGHT;
    v.widgets.active.bg_stroke = Stroke::new(1.5_f32, ACCENT);
    v.widgets.active.fg_stroke = Stroke::new(1.0_f32, TEXT);
    v.widgets.open.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    v.window_rounding = Rounding::same(12.0);
    style.visuals = v;

    style.spacing.item_spacing = Vec2::new(10.0, 8.0);
    style.spacing.button_padding = Vec2::new(14.0, 6.0);
    ctx.set_style(style);
}

// ==================== 通用控件 ====================
fn card(ui: &mut egui::Ui, pad: (f32, f32), add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::none()
        .fill(CARD)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .rounding(Rounding::same(10.0))
        .inner_margin(Margin::symmetric(pad.0, pad.1))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
}

fn card_header(ui: &mut egui::Ui, title: &str, hint: Option<&str>, right: Option<egui::WidgetText>) -> egui::Response {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        ui.label(RichText::new(title).size(14.5).strong().color(TEXT));
        if let Some(hint) = hint {
            ui.label(RichText::new(hint).size(12.0).color(MUTED));
        }
        if let Some(right) = right {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(right);
            });
        }
    })
    .response
}

fn tab_button(ui: &mut egui::Ui, text: &str, selected: bool) -> egui::Response {
    let font = FontId::new(14.0, FontFamily::Proportional);
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font.clone(), TEXT);
    let size = Vec2::new(galley.size().x + 44.0, 36.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());

    let (fill, stroke, color) = if selected {
        (CARD, Stroke::new(1.0_f32, BORDER), ACCENT)
    } else if response.hovered() {
        (HOVER, Stroke::NONE, TEXT)
    } else {
        (Color32::TRANSPARENT, Stroke::NONE, MUTED)
    };

    if fill != Color32::TRANSPARENT {
        ui.painter().rect(rect, Rounding::same(9.0), fill, stroke);
    }
    ui.painter()
        .text(rect.center(), Align2::CENTER_CENTER, text, font, color);
    if selected {
        let y = rect.bottom() - 6.0;
        ui.painter().line_segment(
            [egui::pos2(rect.center().x - 10.0, y), egui::pos2(rect.center().x + 10.0, y)],
            Stroke::new(2.0_f32, ACCENT),
        );
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

fn primary_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.scope(|ui| {
        let w = &mut ui.style_mut().visuals.widgets;
        w.inactive.weak_bg_fill = ACCENT;
        w.inactive.bg_fill = ACCENT;
        w.inactive.bg_stroke = Stroke::NONE;
        w.inactive.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
        w.hovered.weak_bg_fill = ACCENT_DARK;
        w.hovered.bg_fill = ACCENT_DARK;
        w.hovered.bg_stroke = Stroke::NONE;
        w.hovered.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
        w.active.weak_bg_fill = ACCENT_DARK;
        w.active.bg_fill = ACCENT_DARK;
        w.active.bg_stroke = Stroke::NONE;
        w.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);

        ui.add(
            egui::Button::new(RichText::new(text).size(14.0).color(Color32::WHITE))
                .rounding(Rounding::same(9.0))
                .min_size(Vec2::new(112.0, 38.0)),
        )
    })
    .inner
}

fn secondary_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(text).size(14.0).color(ACCENT))
            .fill(CARD)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .rounding(Rounding::same(9.0))
            .min_size(Vec2::new(112.0, 38.0)),
    )
}

fn labeled_field(ui: &mut egui::Ui, label: &str, value: &mut String) {
    ui.vertical(|ui| {
        ui.label(RichText::new(label).size(12.0).color(MUTED));
        ui.add_space(4.0);
        let id = ui.make_persistent_id(("field", label));
        let focused = ui.memory(|m| m.has_focus(id));
        let stroke = if focused {
            Stroke::new(1.5_f32, ACCENT)
        } else {
            Stroke::new(1.0_f32, FIELD_BORDER)
        };
        egui::Frame::none()
            .fill(FIELD_BG)
            .stroke(stroke)
            .rounding(Rounding::same(7.0))
            .show(ui, |ui| {
                ui.add_sized(
                    [ui.available_width(), 32.0],
                    egui::TextEdit::singleline(value)
                        .id(id)
                        .frame(false)
                        .font(TextStyle::Monospace)
                        .desired_width(f32::INFINITY)
                        .margin(Margin::symmetric(9.0, 6.0)),
                );
            });
    });
}

/// 文本域：边框与底色由自己绘制（不依赖 egui 的交互态颜色，静止时也清晰可见），
/// 高度固定，内容超出时在框内滚动，不会把下面的结果区顶下去。
/// 文本域：固定高度，内容超出时在框内滚动，不改变页面布局。
fn text_area(ui: &mut egui::Ui, text: &mut String, height: f32, read_only: bool, hint: &str) -> egui::Response {
    let id = ui.make_persistent_id(("text_area", hint));
    let focused = ui.memory(|m| m.has_focus(id));

    let (fill, stroke) = if read_only {
        (READONLY_BG, Stroke::new(1.0_f32, BORDER))
    } else if focused {
        (FIELD_BG, Stroke::new(1.5_f32, ACCENT))
    } else {
        (FIELD_BG, Stroke::new(1.0_f32, FIELD_BORDER))
    };

    egui::Frame::none()
        .fill(fill)
        .stroke(stroke)
        .rounding(Rounding::same(8.0))
        .show(ui, |ui| {
            ui.scope(|ui| {
                // 滚动条只在这一层生效：细一点、浅灰蓝把手，使用 bg_fill 而不是前景文字色
                let st = ui.style_mut();
                st.spacing.scroll.floating = false;
                st.spacing.scroll.foreground_color = false;
                st.spacing.scroll.bar_width = 10.0;
                st.spacing.scroll.bar_inner_margin = 4.0;
                st.spacing.scroll.bar_outer_margin = 2.0;
                st.visuals.widgets.inactive.bg_fill = SCROLL_HANDLE;
                st.visuals.widgets.hovered.bg_fill = SCROLL_HANDLE_HOVER;
                st.visuals.widgets.active.bg_fill = SCROLL_HANDLE_HOVER;

            egui::ScrollArea::vertical()
                .id_salt(("scroll", hint))
                .max_height(height)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let mut edit = egui::TextEdit::multiline(text)
                        .id(id)
                        .frame(false)
                        .font(TextStyle::Monospace)
                        .desired_width(f32::INFINITY)
                        .desired_rows(2)
                        .margin(Margin::symmetric(10.0, 8.0))
                        .hint_text(RichText::new(hint).size(13.0).color(FAINT));
                    if read_only {
                        edit = edit.interactive(false);
                    }
                    ui.add(edit)
                });
            });
        });
    ui.allocate_response(Vec2::ZERO, egui::Sense::hover())
}

impl App {
    fn header(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("header")
            .frame(egui::Frame::none().fill(CARD).inner_margin(Margin { left: 16.0, right: 16.0, top: 11.0, bottom: 10.0 }))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(RichText::new("PATRAN 船体线型坐标提取工具").size(19.0).strong().color(TEXT));
                        ui.label(RichText::new("水线面 / 横剖面 / 纵剖面坐标批量换算").size(12.0).color(MUTED));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        egui::Frame::none()
                            .fill(ACCENT_LIGHT)
                            .rounding(Rounding::same(6.0))
                            .inner_margin(Margin::symmetric(10.0, 4.0))
                            .show(ui, |ui| {
                                ui.label(RichText::new(format!("Rust 原生版 v{}", env!("CARGO_PKG_VERSION"))).size(12.0).color(ACCENT));
                            });
                    });
                });
            });

        egui::TopBottomPanel::top("header_sep")
            .exact_height(1.0)
            .frame(egui::Frame::none().fill(BORDER))
            .show(ctx, |_| {});
    }

    fn status_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("status_sep")
            .exact_height(1.0)
            .frame(egui::Frame::none().fill(BORDER))
            .show(ctx, |_| {});

        egui::TopBottomPanel::bottom("status")
            .exact_height(30.0)
            .frame(egui::Frame::none().fill(CARD).inner_margin(Margin { left: 16.0, right: 16.0, top: 0.0, bottom: 0.0 }))
            .show(ctx, |ui| {
                let color = match self.status_tone {
                    Tone::Ok => GREEN,
                    Tone::Neutral => MUTED,
                };
                ui.horizontal_centered(|ui| {
                    ui.label(RichText::new("●").size(10.0).color(color));
                    ui.label(RichText::new(&self.status).size(12.0).color(MUTED));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("作者 {} · {}", AUTHOR, env!("BUILD_DATE")))
                                .size(12.0)
                                .color(FAINT),
                        )
                        .on_hover_text("逻辑与原版一致 · 单文件无依赖");
                    });
                });
            });
    }

    fn tab_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (i, title) in MODE_TITLES.iter().enumerate() {
                if tab_button(ui, title, self.mode == i).clicked() {
                    self.mode = i;
                    self.set_status("就绪", Tone::Ok);
                }
            }
        });
    }

    fn params_card(&mut self, ui: &mut egui::Ui) {
        let mode = self.mode;
        let defs = field_defs(mode);
        // 先取出三个字段的可变引用，避免与 self 的其他借用冲突
        let App { tabs, .. } = self;
        let tab = &mut tabs[mode];
        let fields = &mut tab.fields;
        let abs_y = &mut tab.abs_y;
        card(ui, (16.0, 13.0), |ui| {
            card_header(ui, "坐标参数", Some(mode_hint(mode)), None);
            ui.add_space(8.0);
            ui.columns(3, |cols| {
                for i in 0..3 {
                    labeled_field(&mut cols[i], defs[i].label, &mut fields[i]);
                }
            });
            if mode == 1 {
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.checkbox(abs_y, RichText::new("输出 Y 取绝对值").size(13.0).color(TEXT));
                    ui.label(
                        RichText::new("勾选后半宽统一为正向坐标，便于先建左舷再镜像")
                            .size(12.0)
                            .color(FAINT),
                    );
                });
            }
        });
    }

    fn input_card(&mut self, ui: &mut egui::Ui, text_h: f32) -> bool {
        let mode = self.mode;
        let mut sample_clicked = false;
        let App { tabs, .. } = self;
        let tab = &mut tabs[mode];
        card(ui, (16.0, 13.0), |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(RichText::new("原始坐标文本").size(14.5).strong().color(TEXT));
                    ui.label(
                        RichText::new("每行一组 X= / Y=，表头、节点号等其他内容自动忽略")
                            .size(12.0)
                            .color(MUTED),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                    let link = ui.add(
                        egui::Label::new(RichText::new("填充示例").size(12.0).color(ACCENT))
                            .sense(egui::Sense::click()),
                    );
                    if link.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    sample_clicked = link.clicked();
                });
            });
            ui.add_space(8.0);
            text_area(
                ui,
                &mut tab.raw,
                text_h,
                false,
                "在此粘贴 PATRAN 端点坐标，每行一组 X= / Y=\n其他内容（表头、节点号、说明）会自动忽略",
            );
        });
        sample_clicked
    }

    fn action_row(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.horizontal(|ui| {
            if primary_button(ui, "开始转换").clicked() {
                self.do_convert();
            }
            if secondary_button(ui, "复制结果").clicked() {
                self.copy_result(ctx);
            }
            if secondary_button(ui, "一键清空").clicked() {
                self.clear_tab();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new("Ctrl+Enter 转换    Ctrl+D 复制").size(12.0).color(FAINT));
            });
        });
    }

    fn result_card(&mut self, ui: &mut egui::Ui, text_h: f32) {
        let mode = self.mode;
        let App { tabs, .. } = self;
        let tab = &mut tabs[mode];
        card(ui, (16.0, 13.0), |ui| {
            card_header(ui, "转换结果", None, Some(RichText::new(format!("共 {} 个点", tab.count)).size(12.0).color(MUTED).into()));
            ui.add_space(8.0);
            text_area(ui, &mut tab.result, text_h, true, "转换结果将显示在这里");
        });
    }

    fn dialog(&mut self, ctx: &egui::Context) {
        let Some(dialog) = &self.dialog else { return };

        // 背景压暗
        let screen = ctx.screen_rect();
        ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("dim")))
            .rect_filled(screen, 0.0, Color32::from_black_alpha(40));

        let mut close = false;
        egui::Window::new("dialog")
            .order(egui::Order::Tooltip)
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .frame(
                egui::Frame::none()
                    .fill(CARD)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .rounding(Rounding::same(12.0))
                    .inner_margin(Margin::symmetric(22.0, 18.0))
                    .shadow(egui::epaint::Shadow {
                        offset: Vec2::new(0.0, 6.0),
                        blur: 18.0,
                        spread: 0.0,
                        color: Color32::from_black_alpha(30),
                    }),
            )
            .show(ctx, |ui| {
                ui.set_width(300.0);
                ui.label(RichText::new(&dialog.title).size(15.0).strong().color(TEXT));
                ui.add_space(8.0);
                ui.label(RichText::new(&dialog.message).size(13.5).color(TEXT));
                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                        if primary_button(ui, "确定").clicked() {
                            close = true;
                        }
                    });
                });
            });

        if close
            || ctx.input(|i| {
                i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Escape)
            })
        {
            self.dialog = None;
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // 快捷键
        if self.dialog.is_none() {
            let enter = ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter));
            let copy = ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::D));
            let tab = [egui::Key::Num1, egui::Key::Num2, egui::Key::Num3]
                .iter()
                .position(|k| ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, *k)));
            if let Some(idx) = tab {
                if self.mode != idx {
                    self.mode = idx;
                    self.set_status("就绪", Tone::Ok);
                }
            }
            if enter {
                self.do_convert();
            }
            if copy {
                self.copy_result(ctx);
            }
        }

        self.header(ctx);
        self.status_bar(ctx);

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(BG).inner_margin(Margin { left: 14.0, right: 14.0, top: 10.0, bottom: 10.0 }))
            .show(ctx, |ui| {
                self.tab_bar(ui);
                ui.add_space(8.0);

                // 参数卡片
                self.params_card(ui);
                ui.add_space(10.0);

                // 高度分配：两块文本域都用固定高度、框内滚动，
                // 这样无论粘贴多少行，按钮和结果区都稳稳留在窗口里。
                // 卡片高度 = 文本域高度 + 标题与内边距（约 58px）。
                let remain = ui.available_height();
                let chrome = 58.0 + 10.0 + 38.0 + 10.0; // 输入卡标题/内边距 + 间距 + 按钮行 + 间距
                let space = (remain - chrome).max(260.0);
                let input_text_h = (space * 0.56 - 58.0).clamp(96.0, space - 58.0 - 120.0);
                let result_text_h = (space - input_text_h - 58.0 - 58.0).max(90.0);

                if self.input_card(ui, input_text_h) {
                    self.fill_sample();
                }
                ui.add_space(10.0);
                self.action_row(ui, ctx);
                ui.add_space(10.0);
                self.result_card(ui, result_text_h);
                self.scroll_to_result = false;
            });

        self.dialog(ctx);
    }
}

// ==================== 入口 ====================
fn load_icon() -> egui::IconData {
    egui::IconData {
        rgba: APP_ICON_RGBA.to_vec(),
        width: APP_ICON_SIZE,
        height: APP_ICON_SIZE,
    }
}


// ==================== 启动诊断日志 ====================
// GUI 子系统下进程崩溃时没有任何提示，故把每个启动阶段写进日志：
// exe 同目录的 patran_extract_run.log（无写权限时自动跳过）+ 系统临时目录同名文件。
/// 原生 Win32 MessageBox：不依赖控制台、不依赖日志文件、不依赖 GPU，任何环境都能看到。
#[cfg(windows)]
fn native_msgbox(title: &str, text: &str) {
    #[link(name = "user32")]
    extern "system" {
        fn MessageBoxW(
            hwnd: *mut core::ffi::c_void,
            text: *const u16,
            caption: *const u16,
            utype: u32,
        ) -> i32;
    }
    let mut cap: Vec<u16> = title.encode_utf16().collect();
    cap.push(0);
    let mut body: Vec<u16> = text.encode_utf16().collect();
    body.push(0);
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            body.as_ptr(),
            cap.as_ptr(),
            0x0000_0040 | 0x0004_0000, // MB_ICONINFORMATION | MB_SETFOREGROUND | MB_TOPMOST 位
        );
    }
}

#[cfg(not(windows))]
fn native_msgbox(_title: &str, _text: &str) {}

fn diag_targets() -> Vec<std::path::PathBuf> {
    let mut v = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            v.push(dir.join("patran_extract_run.log"));
        }
    }
    v.push(std::env::temp_dir().join("patran_extract_run.log"));
    v
}

fn diag(msg: &str) {
    use std::io::Write;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let line = format!("[{}] {}\n", stamp, msg);
    for path in diag_targets() {
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
            let _ = f.write_all(line.as_bytes());
            let _ = f.flush();
        }
    }
    #[cfg(feature = "console")]
    eprintln!("{}", line.trim_end());
}

fn install_diagnostics() {
    diag("===== 启动 =====");
    diag(&format!(
        "exe={:?} arch={} profile={}",
        std::env::current_exe().ok(),
        std::env::consts::ARCH,
        if cfg!(debug_assertions) { "debug" } else { "release" }
    ));
    std::panic::set_hook(Box::new(|info| {
        let msg = format!("PANIC: {}", info);
        diag(&msg);
        diag("PANIC: 已捕获崩溃，进程即将退出");
        native_msgbox("PATRAN 工具 · 崩溃", &format!("程序内部崩溃，已捕获：\n\n{msg}\n\n请把这段文字截图反馈。"));
    }));
}

fn main() {
    install_diagnostics();

    diag("step1: 读取窗口图标");
    let icon = load_icon();
    diag("step2: 构造 NativeOptions（glow/OpenGL 后端）");
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Glow,
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([920.0, 880.0])
            .with_min_inner_size([880.0, 852.0])
            .with_icon(icon)
            .with_title("PATRAN 船体线型坐标提取工具"),
        ..Default::default()
    };

    diag("step3: run_native 进入事件循环");
    match eframe::run_native(
        "PATRAN 船体线型坐标提取工具",
        options,
        Box::new(|cc| {
            diag("step4: 创建 App（注册字体）");
            Ok(Box::new(App::new(cc)))
        }),
    ) {
        Ok(()) => diag("exit: 正常关闭"),
        Err(e) => {
            diag(&format!("exit: run_native 失败 -> {e}"));
            native_msgbox(
                "PATRAN 工具 · 启动失败",
                &format!(
                    "窗口/图形上下文创建失败：\n\n{e}\n\n\
                     常见原因：显卡驱动异常、无 OpenGL 支持（远程桌面/基本显示驱动）、\
                     或被安全软件阻止创建窗口。\n\n请把这段文字截图反馈。"
                ),
            );
            #[cfg(feature = "console")]
            {
                eprintln!("\n启动失败: {e}\n按回车退出…");
                let mut s = String::new();
                let _ = std::io::stdin().read_line(&mut s);
            }
        }
    }
}
