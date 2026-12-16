use super::*;
use iced::{gradient, Background, Border, Color as C, Font, Radians};
pub const BG: C = iced::color!(0xf0f4f3);
pub const PANEL: C = iced::color!(0xffffff);
pub const EDGE: C = iced::color!(0xd6e3e2);
pub const FG: C = iced::color!(0x142c35);
pub const SUB: C = iced::color!(0x4d636b);
pub const CYAN: C = iced::color!(0x006787);
pub const STEEL: C = iced::color!(0x26577b);
pub const AMBER: C = iced::color!(0x855212);
pub const ROSE: C = iced::color!(0xaa2941);
pub const BLUE: C = iced::color!(0x16658a);
pub const CHROME: C = iced::color!(0x102835);
pub const CHROME_TEXT: C = iced::color!(0xe8f3f5);
pub const CHROME_ACCENT: C = iced::color!(0x91e0f4);
pub const RAIL: C = iced::color!(0xf2f6f5);
const SELECTED: C = iced::color!(0xe0eff1);
const SOFT: C = iced::color!(0xf6f9f9);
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
    colors[hash % colors.len()]
}
pub fn project_mark(key: &str, name: &str) -> Element<'static, Msg> {
    let color = project_color(key);
    let letters = name
        .split_whitespace()
        .filter_map(|s| s.chars().next())
        .take(2)
        .collect::<String>()
        .to_uppercase();
    container(text(letters).font(BOLD).size(13).color(PANEL))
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
        "TaskBot THS".into(),
        iced::theme::Palette {
            background: BG,
            text: FG,
            primary: CYAN,
            success: accent(Done),
            danger: ROSE,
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
pub fn panel(_: &Theme) -> container::Style {
    container::Style {
        background: Some(PANEL.into()),
        border: border(EDGE, 11.),
        text_color: Some(FG),
        ..Default::default()
    }
}
pub fn tint(accent: C) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(accent.scale_alpha(0.09).into()),
        border: border(accent.scale_alpha(0.15), 8.),
        text_color: Some(accent),
        ..Default::default()
    }
}
pub fn hero(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Gradient(
            gradient::Linear::new(Radians(2.0))
                .add_stop(0., iced::color!(0xf7faf9))
                .add_stop(1., iced::color!(0xd8edf0))
                .into(),
        )),
        border: border(EDGE, 12.),
        ..Default::default()
    }
}
pub fn assistant(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Gradient(
            gradient::Linear::new(Radians(2.25))
                .add_stop(0., CHROME)
                .add_stop(1., iced::color!(0x174450))
                .into(),
        )),
        text_color: Some(CHROME_TEXT),
        border: border(iced::color!(0x1c434c), 10.),
        ..Default::default()
    }
}
pub fn rail(_: &Theme) -> container::Style {
    container::Style::default().background(RAIL)
}
pub fn divider(_: &Theme) -> container::Style {
    container::Style::default().background(EDGE)
}
pub fn surface(_: &Theme) -> container::Style {
    container::Style::default().background(PANEL)
}
pub fn accent(p: Phase) -> C {
    match p {
        Done => iced::color!(0x087465),
        Ready => CYAN,
        Wait | Question | Review => STEEL,
        Tech | Info | Link => AMBER,
        _ => BLUE,
    }
}
pub fn badge<'a>(s: &'a str, c: C) -> Element<'a, Msg> {
    container(text(s).size(13).font(MEDIUM).color(c))
        .style(tint(c))
        .padding([4, 9])
        .into()
}
pub fn status_badge(label: String, color: C) -> Element<'static, Msg> {
    row![
        container(Space::new(7, 7)).style(move |_| container::Style {
            background: Some(color.into()),
            border: Border {
                radius: 4.into(),
                ..Default::default()
            },
            ..Default::default()
        }),
        text(label).size(13).font(MEDIUM).color(color)
    ]
    .spacing(6)
    .align_y(iced::Center)
    .into()
}
pub fn main_button(_: &Theme, state: button::Status) -> button::Style {
    let (bg, fg) = match state {
        button::Status::Hovered => (iced::color!(0x005570), PANEL),
        button::Status::Pressed => (iced::color!(0x004257), PANEL),
        button::Status::Disabled => (EDGE, SUB),
        _ => (CYAN, PANEL),
    };
    button::Style {
        background: Some(bg.into()),
        text_color: fg,
        border: Border {
            radius: 7.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}
pub fn item<'a>(on: bool) -> impl Fn(&Theme, button::Status) -> button::Style + 'a {
    move |_, s| {
        let hover = matches!(s, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(
                if on {
                    SELECTED
                } else if hover {
                    SOFT
                } else {
                    PANEL
                }
                .into(),
            ),
            border: border(
                if on {
                    CYAN.scale_alpha(0.65)
                } else if hover {
                    BLUE.scale_alpha(0.55)
                } else {
                    EDGE
                },
                8.,
            ),
            text_color: if on { CYAN } else { FG },
            ..Default::default()
        }
    }
}
pub fn ghost(_: &Theme, s: button::Status) -> button::Style {
    button::Style {
        background: Some(
            match s {
                button::Status::Hovered => SOFT,
                button::Status::Pressed => SELECTED,
                _ => PANEL,
            }
            .into(),
        ),
        border: border(EDGE, 7.),
        text_color: if s == button::Status::Disabled {
            SUB
        } else {
            FG
        },
        ..Default::default()
    }
}
pub fn field(_: &Theme, s: text_input::Status) -> text_input::Style {
    text_input::Style {
        background: PANEL.into(),
        border: border(
            match s {
                text_input::Status::Focused => CYAN,
                text_input::Status::Hovered => SUB,
                _ => EDGE,
            },
            7.,
        ),
        icon: SUB,
        placeholder: SUB,
        value: FG,
        selection: iced::color!(0xb8e8ff),
    }
}
pub fn select(_: &Theme, status: pick_list::Status) -> pick_list::Style {
    pick_list::Style {
        background: PANEL.into(),
        border: border(
            if status == pick_list::Status::Active {
                EDGE
            } else {
                CYAN
            },
            7.,
        ),
        text_color: FG,
        handle_color: CYAN,
        placeholder_color: SUB,
    }
}
pub fn title(s: &str) -> text::Text<'_> {
    text(s).font(BOLD).size(17).color(FG)
}
pub fn scroll(theme: &Theme, status: scrollable::Status) -> scrollable::Style {
    let mut style = scrollable::default(theme, status);
    style.vertical_rail.background = None;
    style.vertical_rail.scroller.color = if matches!(status, scrollable::Status::Dragged { .. }) {
        CYAN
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
                    SELECTED
                } else if hover {
                    BG
                } else {
                    PANEL
                }
                .into(),
            ),
            text_color: if on { CYAN } else { SUB },
            border: Border {
                radius: 7.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}
pub fn header(_: &Theme) -> container::Style {
    container::Style::default()
        .background(CHROME)
        .color(CHROME_TEXT)
}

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
                radius: 7.into(),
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
    move |_, s| button::Style {
        background: Some(
            if on {
                SELECTED
            } else if matches!(s, button::Status::Hovered | button::Status::Pressed) {
                PANEL
            } else {
                C::TRANSPARENT
            }
            .into(),
        ),
        border: Border {
            color: accent.scale_alpha(0.38),
            width: if on { 1. } else { 0. },
            radius: 7.0.into(),
        },
        text_color: FG,
        ..Default::default()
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
            radius: 7.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}
