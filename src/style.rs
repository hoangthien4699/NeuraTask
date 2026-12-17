use super::*;
use iced::{gradient, Background, Border, Color as C, Font, Radians};

thread_local! {
    static DARK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn use_dark_mode(dark: bool) {
    DARK.set(dark);
}

fn mode<T>(light: T, dark: T) -> T {
    if DARK.get() { dark } else { light }
}

pub fn bg() -> C { mode(iced::color!(0xeef4f9), iced::color!(0x0a1019)) }
pub fn panel_color() -> C { mode(iced::color!(0xffffff), iced::color!(0x182538)) }
pub fn edge() -> C { mode(iced::color!(0xc5d4e2), iced::color!(0x2c3f59)) }
pub fn fg() -> C { mode(iced::color!(0x0f1e2e), iced::color!(0xf1f5f9)) }
pub fn sub() -> C { mode(iced::color!(0x506579), iced::color!(0x9cb0c9)) }
pub fn cyan() -> C { mode(iced::color!(0x0070a8), iced::color!(0x38bdf8)) }
pub fn steel() -> C { mode(iced::color!(0x506579), iced::color!(0x9cb0c9)) }
pub fn amber() -> C { mode(iced::color!(0xb45309), iced::color!(0xfbbf24)) }
pub fn rose() -> C { mode(iced::color!(0xdc2626), iced::color!(0xfb7185)) }
pub fn blue() -> C { mode(iced::color!(0x0284c7), iced::color!(0x7dd3fc)) }
pub fn rail_color() -> C { mode(iced::color!(0xf6f9fc), iced::color!(0x111926)) }
pub fn selected() -> C { mode(iced::color!(0xe5eef7), iced::color!(0x22344d)) }
pub fn soft() -> C { mode(iced::color!(0xe8eff6), iced::color!(0x162233)) }
pub const CHROME: C = iced::color!(0x142133);
pub const CHROME_TEXT: C = iced::color!(0xf8fafc);
pub const CHROME_ACCENT: C = iced::color!(0xbae6fd);

pub const FONTS: [&[u8]; 3] = [
    include_bytes!("../assets/fonts/BeVietnamPro-Regular.ttf"),
    include_bytes!("../assets/fonts/BeVietnamPro-Medium.ttf"),
    include_bytes!("../assets/fonts/BeVietnamPro-SemiBold.ttf"),
];
pub const BODY: Font = Font {
    family: iced::font::Family::Name("Be Vietnam Pro"),
    ..Font::DEFAULT
};
pub const BOLD: Font = Font {
    weight: iced::font::Weight::Semibold,
    ..BODY
};
pub const MEDIUM: Font = Font {
    weight: iced::font::Weight::Medium,
    ..BODY
};
pub fn project_color(key: &str) -> C {
    let colors = [
        iced::color!(0x8b4557),
        iced::color!(0x12695d),
        iced::color!(0x006987),
        iced::color!(0x355889),
        iced::color!(0x8f501e),
        iced::color!(0x52613e),
    ];
    let hash = key
        .bytes()
        .fold(0usize, |h, b| h.wrapping_mul(31).wrapping_add(b as usize));
    let color = colors[hash % colors.len()];
    mode(color, C::from_rgb(0.51 + color.r * 0.49, 0.51 + color.g * 0.49, 0.51 + color.b * 0.49))
}
pub fn project_mark(key: &str, name: &str) -> Element<'static, Msg> {
    let color = project_color(key);
    let letters = name
        .split_whitespace()
        .filter_map(|s| s.chars().next())
        .take(2)
        .collect::<String>()
        .to_uppercase();
    container(text(letters).font(BOLD).size(13).color(panel_color()))
        .center(28)
        .style(move |_| container::Style {
            background: Some(color.into()),
            border: Border {
                radius: 6.into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .into()
}
pub fn theme() -> Theme {
    Theme::custom(
        "NeuraTask".into(),
        iced::theme::Palette {
            background: bg(),
            text: fg(),
            primary: cyan(),
            success: accent(Done),
            danger: rose(),
        },
    )
}
fn border(color: C, r: f32) -> Border {
    Border {
        width: 1.,
        color,
        radius: r.into(),
    }
}
fn gradient_fill(angle: f32, top: C, bottom: C) -> Background {
    gradient::Linear::new(Radians(angle))
        .add_stop(0., top)
        .add_stop(1., bottom)
        .into()
}

fn glass_fill(color: C, opacity: f32) -> Background {
    let gleam = mode(0.15, 0.10);
    let top = C::from_rgb(
        color.r * (1. - gleam) + gleam,
        color.g * (1. - gleam) + gleam,
        color.b * (1. - gleam) + gleam,
    );
    gradient_fill(2.75, top.scale_alpha(opacity), color.scale_alpha(opacity * 0.72))
}

fn glass_edge() -> C {
    mode(iced::color!(0xd5e1ec).scale_alpha(0.86), C::WHITE.scale_alpha(0.14))
}

fn glass_shadow(opacity: f32, depth: f32) -> iced::Shadow {
    iced::Shadow {
        color: mode(iced::color!(0x17465f), C::BLACK).scale_alpha(opacity),
        offset: iced::Vector::new(0., depth),
        blur_radius: depth * 2.8,
    }
}

pub fn glass_depth<'a>(
    content: impl Into<Element<'a, Msg>>, radius: f32, light: f32, dark: f32, depth: f32,
) -> Element<'a, Msg> {
    if cfg!(feature = "gpu") {
        // Iced's GPU gradient quads do not draw shadows. Use a solid
        // transparent surface beneath the gradient to draw the same depth.
        container(content).width(Fill).style(move |_| container::Style {
            background: Some(C::TRANSPARENT.into()),
            border: Border { radius: radius.into(), ..Default::default() },
            shadow: glass_shadow(mode(light, dark), depth),
            ..Default::default()
        }).into()
    } else {
        content.into()
    }
}

pub fn panel(_: &Theme) -> container::Style {
    container::Style {
        background: Some(if DARK.get() {
            gradient_fill(2.79, iced::color!(0x22324a).scale_alpha(0.64),
                iced::color!(0x141f30).scale_alpha(0.52))
        } else { glass_fill(C::WHITE, 0.74) }),
        border: border(glass_edge(), 16.),
        shadow: glass_shadow(mode(0.17, 0.32), 4.),
        text_color: Some(fg()),
        ..Default::default()
    }
}
pub fn drawer(theme: &Theme) -> container::Style {
    container::Style {
        background: Some(gradient_fill(2.70,
            mode(iced::color!(0xf4f9fd), iced::color!(0x1e2c42)),
            mode(iced::color!(0xe8eff6), iced::color!(0x101927)))),
        ..panel(theme)
    }
}
pub fn tint(accent: C) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(accent.scale_alpha(mode(0.10, 0.14)).into()),
        border: border(accent.scale_alpha(mode(0.18, 0.35)), 8.),
        text_color: Some(accent),
        ..Default::default()
    }
}
pub fn hero(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Gradient(
            gradient::Linear::new(Radians(2.0))
                 .add_stop(0., panel_color())
                .add_stop(1., selected())
                .into(),
        )),
        border: border(edge(), 12.),
        ..Default::default()
    }
}
pub fn assistant(_: &Theme) -> container::Style {
    container::Style {
        background: Some(gradient_fill(2.35,
            iced::color!(0x0e7490).scale_alpha(mode(0.80, 0.55)),
            mode(iced::color!(0x0284c7).scale_alpha(0.74), iced::color!(0x0369a1).scale_alpha(0.48)))),
        text_color: Some(CHROME_TEXT),
        border: border(mode(C::WHITE.scale_alpha(0.36), iced::color!(0x7dd3fc).scale_alpha(0.28)), 16.),
        shadow: if cfg!(feature = "gpu") { iced::Shadow::default() } else { glass_shadow(mode(0.20, 0.40), 5.) },
    }
}
pub fn rail(_: &Theme) -> container::Style {
    container::Style::default().background(rail_color().scale_alpha(mode(0.30, 0.24)))
}
pub fn divider(_: &Theme) -> container::Style {
    container::Style::default().background(edge())
}
pub fn surface(_: &Theme) -> container::Style {
    container::Style::default().background(panel_color().scale_alpha(mode(0.15, 0.10)))
}
pub fn accent(p: Phase) -> C {
    match p {
        Done => mode(iced::color!(0x0f8a62), iced::color!(0x4ade80)),
        Ready => mode(iced::color!(0x0f8a62), iced::color!(0x4ade80)),
        Wait | Question | Review => steel(),
        Tech | Info | Link => amber(),
        _ => blue(),
    }
}
pub fn clickup_status_color(status: &str, color: &str) -> C {
    let status = status.trim().to_lowercase();
    if status.is_empty() {
        return sub();
    }
    if let Some(hex) = color.trim().strip_prefix('#').filter(|hex| hex.len() == 6) {
        if let Ok(rgb) = u32::from_str_radix(hex, 16) {
            let channels = [(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8];
            let brightest = channels.into_iter().max().unwrap_or(0);
            let scale = 104.0 / f32::from(brightest.max(104));
            let [r, g, b] = channels.map(|channel| f32::from(channel) * scale / 255.0);
            let light = C::from_rgb(r, g, b);
            let lift = |channel: u8| 0.52 + 0.48 * f32::from(channel) / 255.;
            return mode(light, C::from_rgb(lift(channels[0]), lift(channels[1]), lift(channels[2])));
        }
    }
    match status.as_str() {
        "open" | "to do" | "todo" | "chưa làm" => sub(),
        "in progress" | "doing" | "đang làm" => blue(),
        "testing" | "in testing" | "qa" | "kiểm thử" => mode(iced::color!(0x67428f), iced::color!(0xcbb2ff)),
        "blocked" | "bị chặn" => rose(),
        "waiting" | "on hold" | "đang chờ" => amber(),
        "closed" | "close" | "done" | "complete" | "completed" | "hoàn tất" => accent(Done),
        _ => project_color(&status),
    }
}

pub fn badge<'a>(s: &'a str, c: C) -> Element<'a, Msg> {
    container(text(s).size(13).font(MEDIUM).color(c))
        .style(tint(c))
        .padding([4, 9])
        .into()
}
pub fn main_button(_: &Theme, state: button::Status) -> button::Style {
    let disabled = state == button::Status::Disabled;
    let bright = mode(iced::color!(0x0ea5e9), iced::color!(0x7dd3fc));
    let primary = cyan();
    button::Style {
        background: Some(if disabled { selected().into() } else {
            gradient_fill(2.88, bright, primary)
        }),
        text_color: if disabled { sub() } else { mode(C::WHITE, iced::color!(0x062133)) },
        border: border(C::WHITE.scale_alpha(mode(0.55, 0.45)), 999.),
        shadow: if disabled { iced::Shadow::default() } else {
            iced::Shadow { color: primary.scale_alpha(0.34), offset: iced::Vector::new(0., 4.), blur_radius: 12. }
        },
    }
}
pub fn item<'a>(on: bool) -> impl Fn(&Theme, button::Status) -> button::Style + 'a {
    move |_, s| {
        let hover = matches!(s, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(
                if on {
                    selected()
                } else if hover {
                    soft()
                } else {
                    panel_color()
                }
                .into(),
            ),
            border: border(
                if on {
                    cyan().scale_alpha(0.65)
                } else if hover {
                    blue().scale_alpha(0.55)
                } else {
                    edge()
                },
                8.,
            ),
            text_color: if on { cyan() } else { fg() },
            ..Default::default()
        }
    }
}
pub fn ghost(_: &Theme, state: button::Status) -> button::Style {
    let color = match state {
        button::Status::Hovered | button::Status::Pressed => selected(),
        _ => panel_color(),
    };
    button::Style {
        background: Some(if DARK.get() && state != button::Status::Hovered && state != button::Status::Pressed {
            gradient_fill(3.14, iced::color!(0x2e4362).scale_alpha(0.68),
                iced::color!(0x1c2b42).scale_alpha(0.56))
        } else { glass_fill(color, mode(0.82, 0.60)) }),
        border: border(glass_edge(), 999.),
        text_color: if state == button::Status::Disabled { sub() } else { fg() },
        shadow: glass_shadow(mode(0.12, 0.18), 2.),
    }
}
pub fn field(_: &Theme, s: text_input::Status) -> text_input::Style {
    text_input::Style {
        background: panel_color().into(),
        border: border(
            match s {
                text_input::Status::Focused => cyan(),
                text_input::Status::Hovered => sub(),
                _ => edge(),
            },
            7.,
        ),
        icon: sub(),
        placeholder: sub(),
        value: fg(),
        selection: iced::color!(0xb8e8ff),
    }
}
pub fn select(_: &Theme, status: pick_list::Status) -> pick_list::Style {
    pick_list::Style {
        background: panel_color().into(),
        border: border(
            if status == pick_list::Status::Active {
                edge()
            } else {
                cyan()
            },
            7.,
        ),
        text_color: fg(),
        handle_color: sub(),
        placeholder_color: sub(),
    }
}
pub fn title(s: &str) -> text::Text<'_> {
    text(s).font(BOLD).size(17).color(fg())
}
pub fn scroll(theme: &Theme, status: scrollable::Status) -> scrollable::Style {
    let mut style = scrollable::default(theme, status);
    style.vertical_rail.background = None;
    style.vertical_rail.scroller.color = if matches!(status, scrollable::Status::Dragged { .. }) {
        cyan()
    } else {
        iced::color!(0xa8bcbe)
    };
    style.vertical_rail.scroller.border = Border {
        radius: 8.into(),
        ..Default::default()
    };
    style
}

pub fn navigation(on: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, s| {
        let hover = s == button::Status::Hovered;
        button::Style {
            background: Some(
                if on {
                    selected()
                } else if hover {
                    bg()
                } else {
                    panel_color()
                }
                .into(),
            ),
            text_color: if on { cyan() } else { sub() },
            border: Border {
                radius: 999.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}
pub fn stage(_: &Theme, native_glass: bool) -> container::Style {
    let opacity = if native_glass { mode(0.91, 0.41) } else { 1. };
    container::Style::default().color(fg()).background(gradient::Linear::new(Radians(2.25))
        .add_stop(0., mode(iced::color!(0xdceaf8), iced::color!(0x1e2c42)).scale_alpha(opacity))
        .add_stop(0.55, bg().scale_alpha(opacity))
        .add_stop(1., mode(iced::color!(0xe8eef7), iced::color!(0x1a273c)).scale_alpha(opacity)))
}

pub fn chrome(_: &Theme) -> container::Style {
    container::Style::default().background(mode(rail_color(), iced::color!(0x121c2b)).scale_alpha(0.56)).color(fg())
}

pub fn pill_group(_: &Theme) -> container::Style {
    container::Style {
        background: Some(mode(soft().scale_alpha(0.54), iced::color!(0x0f1826).scale_alpha(0.58)).into()),
        border: border(C::WHITE.scale_alpha(mode(0.52, 0.13)), 999.),
        shadow: glass_shadow(mode(0.08, 0.19), 1.),
        ..Default::default()
    }
}

pub fn terminal_chrome(_: &Theme) -> container::Style {
    container::Style {
        background: Some(gradient_fill(2.75, iced::color!(0x20324d).scale_alpha(0.91),
            iced::color!(0x142133).scale_alpha(0.84))),
        border: border(C::WHITE.scale_alpha(0.12), 12.),
        text_color: Some(CHROME_TEXT),
        ..Default::default()
    }
}

pub fn glass_nav(selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, state| button::Style {
        background: match state {
            button::Status::Hovered | button::Status::Pressed => Some(selected_color().into()),
            _ if selected => Some(glass_fill(panel_color(), mode(0.90, 0.62))),
            _ => None,
        },
        text_color: if selected { cyan() } else { fg() },
        border: if selected { border(glass_edge(), 999.) } else { Border { radius: 999.into(), ..Default::default() } },
        ..Default::default()
    }
}

fn selected_color() -> C { selected().scale_alpha(0.88) }

pub fn header_button(selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let background = match status {
            button::Status::Pressed => iced::color!(0x31586a),
            button::Status::Hovered => iced::color!(0x244653),
            _ if selected => iced::color!(0x203d4b),
            _ => C::TRANSPARENT,
        };
        button::Style {
            background: Some(background.into()),
            text_color: if selected {
                CHROME_ACCENT
            } else if status == button::Status::Disabled {
                iced::color!(0x91a8ae)
            } else {
                CHROME_TEXT
            },
            border: Border {
                radius: 999.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

pub fn tab(selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let mut style = navigation(selected)(theme, status);
        if status != button::Status::Hovered && status != button::Status::Pressed {
            style.background = None;
        }
        style
    }
}

pub fn assistant_button(_: &Theme, state: button::Status) -> button::Style {
    let (background, text) = match state {
        button::Status::Pressed => (iced::color!(0x387781), CHROME_TEXT),
        button::Status::Hovered => (iced::color!(0x2b5a67), CHROME_TEXT),
        button::Status::Disabled => (CHROME, iced::color!(0xabc2c9)),
        button::Status::Active => (iced::color!(0x1d4652), CHROME_ACCENT),
    };
    button::Style {
        background: Some(background.into()),
        text_color: text,
        border: border(iced::color!(0x507f8a), 7.),
        ..Default::default()
    }
}
pub fn task_row(on: bool, accent: C) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, state| {
        let raised = on || matches!(state, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(glass_fill(if on { selected() } else { panel_color() },
                if raised { mode(0.93, 0.68) } else { mode(0.64, 0.32) })),
            border: border(if on { accent.scale_alpha(0.66) } else { glass_edge() }, 15.),
            text_color: fg(),
            shadow: if cfg!(feature = "gpu") {
                iced::Shadow::default()
            } else {
                glass_shadow(if raised { 0.22 } else { 0.12 }, if raised { 4. } else { 2. })
            },
        }
    }
}
pub fn project_heading(accent: C) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, s| button::Style {
        background: Some(
            accent
                .scale_alpha(
                    if matches!(s, button::Status::Hovered | button::Status::Pressed) {
                        0.11
                    } else {
                        0.045
                    },
                )
                .into(),
        ),
        text_color: accent,
        border: Border {
            radius: 999.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}
