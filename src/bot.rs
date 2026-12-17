use super::{Element, Msg};
use iced::{
    widget::{
        canvas,
        canvas::{gradient, Frame, Path, Stroke},
    },
    Color, Point as P, Size, Vector,
};
use std::f32::consts::TAU;
pub static MEASURE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub static FRAMES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
type F = Frame<iced::Renderer>;
fn c(n: u32) -> Color {
    Color::from_rgb8((n >> 16) as u8, (n >> 8) as u8, n as u8)
}
fn rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Path {
    Path::rounded_rectangle(P::new(x, y), Size::new(w, h), r.into())
}
fn grad(y: f32, end: f32, a: u32, b: u32) -> gradient::Linear {
    gradient::Linear::new(P::new(0., y), P::new(0., end))
        .add_stop(0., c(a))
        .add_stop(1., c(b))
}
fn dot(f: &mut F, x: f32, y: f32, r: f32, color: Color) {
    f.fill(&Path::circle(P::new(x, y), r), color)
}
fn ring(f: &mut F, x: f32, y: f32, r: f32, color: Color, w: f32) {
    f.stroke(
        &Path::circle(P::new(x, y), r),
        Stroke::default().with_color(color).with_width(w),
    )
}
fn line(f: &mut F, a: (f32, f32), b: (f32, f32), n: u32, w: f32) {
    f.stroke(
        &Path::line(P::new(a.0, a.1), P::new(b.0, b.1)),
        Stroke::default()
            .with_color(c(n))
            .with_width(w)
            .with_line_cap(canvas::LineCap::Round),
    )
}
pub struct Bot {
    t: f32,
    busy: bool,
    accent: Color,
    icon: bool,
    logo: bool,
    #[cfg(windows)]
    floating: bool,
    follow: bool,
}
pub fn avatar(
    t: f32,
    follow: bool,
    busy: bool,
    accent: Color,
    height: f32,
) -> Element<'static, Msg> {
    draw_avatar(t, follow, busy, accent, height, false)
}

pub fn floating(t: f32, follow: bool, busy: bool, accent: Color, height: f32) -> Element<'static, Msg> {
    draw_avatar(t, follow, busy, accent, height, true)
}

fn draw_avatar(
    t: f32, follow: bool, busy: bool, accent: Color, height: f32, _floating: bool,
) -> Element<'static, Msg> {
    canvas(Bot {
        #[cfg(windows)]
        floating: _floating,
        t,
        busy,
        accent,
        icon: false,
        logo: height < 50. && !cfg!(windows),
        follow,
    })
    .width(if height < 50. {
        height * 1.15
    } else {
        height * 1.62
    })
    .height(height)
    .into()
}
#[cfg(all(test, not(feature = "gpu")))]
pub fn dock_icon() -> Element<'static, Msg> {
    canvas(Bot {
        #[cfg(windows)]
        floating: false,
        icon: true,
        logo: false,
        follow: false,
        t: 0.,
        busy: false,
        accent: c(0x0076a5),
    })
    .width(64.)
    .height(64.)
    .into()
}
#[derive(Default, Clone, Copy)]
pub struct Pose {
    time: Option<f32>,
    gaze: (f32, f32),
    velocity: (f32, f32),
    joy: f32,
}
fn gaze_target(b: iced::Rectangle, p: P) -> (f32, f32) {
    let scale = b.height.max(1.);
    let dx = (p.x - b.center_x()) / (scale * 0.45);
    let dy = (p.y - b.center_y() + scale * 18. / 238.) / (scale * 0.35);
    let norm = (1. + dx * dx + dy * dy).sqrt();
    (6. * dx / norm, 4. * dy / norm)
}
impl Pose {
    fn advance(&mut self, time: f32, target: (f32, f32)) {
        let Some(previous) = self.time.replace(time) else {
            return;
        };
        let dt = (time - previous).rem_euclid(4.).min(0.08);
        self.joy = (self.joy - dt).max(0.);
        if dt == 0. {
            return;
        }
        // Exact critically damped spring, preserving velocity on direction changes.
        let omega = 25.;
        let decay = (-omega * dt).exp();
        let step = |x: &mut f32, v: &mut f32, goal: f32| {
            let offset = *x - goal;
            let impulse = (*v + omega * offset) * dt;
            *x = goal + (offset + impulse) * decay;
            *v = (*v - omega * impulse) * decay;
        };
        step(&mut self.gaze.0, &mut self.velocity.0, target.0);
        step(&mut self.gaze.1, &mut self.velocity.1, target.1);
    }
}
#[test]
fn gaze_wrap_freeze_and_settle() {
    let mut p = Pose::default();
    p.advance(3.99, (0., 0.));
    p.advance(0.006, (6., 4.));
    assert!((0.2..0.5).contains(&p.gaze.0));
    let frozen = p;
    p.advance(0.006, (-6., 0.));
    assert_eq!((p.velocity, p.gaze), (frozen.velocity, frozen.gaze));
    for i in 1..=25 {
        p.advance(0.006 + i as f32 * 0.016, (6., 4.));
        assert!(p.gaze.0 <= 6.);
    }
    assert!(p.gaze.0 > 5.99);
    for i in 26..=50 {
        p.advance(0.006 + i as f32 * 0.016, (0., 0.));
    }
    assert!(p.gaze.0.abs() < 0.01);
}
#[test]
fn gaze_continuous_at_canvas_edge() {
    let b = iced::Rectangle {
        x: 400.,
        y: 200.,
        width: 360.,
        height: 220.,
    };
    let left = gaze_target(b, P::new(399., 290.));
    let right = gaze_target(b, P::new(401., 290.));
    assert!(left.0 < -4. && (right.0 - left.0).abs() < 0.05);
}
impl Bot {
    fn hit(&self, b: iced::Rectangle, cursor: iced::mouse::Cursor) -> bool {
        self.follow
            && !self.logo
            && !self.icon
            && cursor.position_in(b).is_some_and(|p| {
                let x = (p.x - b.width / 2.) * 238. / b.height;
                let y = (p.y - b.height / 2.) * 238. / b.height;
                x.abs() < 71. && (-101. ..90.).contains(&y)
            })
    }
}
impl canvas::Program<Msg> for Bot {
    type State = std::cell::Cell<Pose>;
    fn mouse_interaction(
        &self,
        _: &Self::State,
        b: iced::Rectangle,
        cursor: iced::mouse::Cursor,
    ) -> iced::mouse::Interaction {
        if self.hit(b, cursor) {
            iced::mouse::Interaction::Pointer
        } else {
            iced::mouse::Interaction::default()
        }
    }
    fn update(
        &self,
        state: &mut Self::State,
        event: canvas::Event,
        b: iced::Rectangle,
        cursor: iced::mouse::Cursor,
    ) -> (canvas::event::Status, Option<Msg>) {
        use iced::mouse::{Button, Event};
        if matches!(
            event,
            canvas::Event::Mouse(Event::ButtonPressed(Button::Left))
        ) && self.hit(b, cursor)
        {
            let pose = state.get_mut();
            pose.joy = if pose.joy > 0. {
                pose.joy.max(1.)
            } else {
                1.12
            };
            // Let the surrounding mouse area initiate dragging the floating pet.
            #[cfg(windows)]
            if self.floating {
                return (canvas::event::Status::Ignored, None);
            }
            return (canvas::event::Status::Captured, None);
        }
        (canvas::event::Status::Ignored, None)
    }
    fn draw(
        &self,
        state: &Self::State,
        r: &iced::Renderer,
        _: &iced::Theme,
        b: iced::Rectangle,
        cursor: iced::mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        if !self.logo && MEASURE.load(std::sync::atomic::Ordering::Relaxed) {
            FRAMES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        let mut f = Frame::new(r, b.size());
        let t = self.t.max(0.) * TAU / 4.;
        // A small floating pet needs a wider silhouette change than the full-size cat.
        #[cfg(windows)]
        let energy = if !self.follow { 0. } else if self.floating { 1. } else { 0.48 };
        #[cfg(not(windows))]
        let energy = 0_f32;
        let hover = (2. * t).sin();
        let wave = ((t - 1.55).cos().max(0.)).powi(3) * energy;
        let glow = self.accent;
        f.translate(Vector::new(b.width * 0.5, b.height * 0.5));
        if self.logo {
            f.scale(b.height / 102.);
            trademark(&mut f, 0., 0., 50., true);
            return vec![f.into_geometry()];
        }

        let cyan = c(0x20a9dc);
        let white = Color::WHITE;
        let mut pose = state.get();
        let target = cursor
            .position()
            .filter(|_| self.follow)
            .map(|p| gaze_target(b, p))
            .unwrap_or_default();
        pose.advance(self.t, target);
        state.set(pose);
        let mut look = pose.gaze;
        if cursor.position().is_none() {
            look.0 += 5. * energy * (t + 0.3).sin();
            look.1 += 2.5 * energy * (2. * t - 0.5).cos();
        }
        let big = b.height > 140. || self.icon;
        if self.icon {
            f.scale(b.height / 173.);
            f.translate(Vector::new(0., 12.));
        } else {
            f.scale(b.height / 238.);
            // Circular field and binary packets follow the silhouette of the THS mark.
            dot(&mut f, 0., 0., 101., cyan.scale_alpha(0.085));
            ring(&mut f, 0., 0., 111., cyan.scale_alpha(0.25), 0.85);
            ring(&mut f, 0., 0., 94., white.scale_alpha(0.78), 1.4);
            for i in 0..3 {
                let a = t + i as f32 * TAU / 3.;
                let (x, y) = (111. * a.cos(), 111. * a.sin());
                dot(&mut f, x, y, 5., white);
                dot(&mut f, x, y, 3., glow);
            }
            if big {
                for (i, (x, y)) in [(-140., -49.), (126., -29.), (-129., 36.), (139., 55.)]
                    .into_iter()
                    .enumerate()
                {
                    let y = y + 4. * (t + i as f32).sin();
                    f.fill(
                        &rect(x - 27., y - 10., 54., 20., 10.),
                        white.scale_alpha(0.9),
                    );
                    binary(&mut f, x, y, 5, 1.55, glow, i + usize::from(self.busy));
                }
                for (x, y) in [(-118., -4.), (93., -74.), (-75., 78.), (144., 10.)] {
                    let size = 4. + 1.6 * (t + x).sin();
                    line(&mut f, (x - size, y), (x + size, y), 0x19a8d9, 1.6);
                    line(&mut f, (x, y - size), (x, y + size), 0x19a8d9, 1.6);
                }
            }
            f.with_save(|f| {
                f.translate(Vector::new(0., 98.));
                f.scale_nonuniform(Vector::new(1., 0.135));
                for i in 0..6 {
                    dot(
                        f,
                        0.,
                        0.,
                        53. - i as f32 * 6. + 3. * t.sin() + 10. * energy * hover,
                        glow.scale_alpha(0.055),
                    );
                }
            });
            f.translate(Vector::new(
                9. * energy * t.sin(),
                4. * t.sin() + energy * (10. * hover + 4.),
            ));
            f.rotate(0.065 * energy * (t - 0.3).sin());
            // Flexible tail and status light.
            let wag = (3. * t - 0.5).sin() * energy;
            let tip = P::new(83. + 6. * t.cos() + 14. * wag, 32. + 9. * t.sin() - 24. * wag);
            let tail = Path::new(|p| {
                p.move_to(P::new(22., 62.));
                p.bezier_curve_to(P::new(48., 87.), P::new(78. + 24. * wag, 75. - 12. * wag), tip)
            });
            f.stroke(
                &tail,
                Stroke::default().with_color(c(0x0878ad)).with_width(9.),
            );
            f.stroke(
                &tail,
                Stroke::default().with_color(c(0x34c9f4)).with_width(5.),
            );
            dot(&mut f, tip.x, tip.y, 10., white);
            dot(&mut f, tip.x, tip.y, 7., glow);
            dot(&mut f, tip.x - 2., tip.y - 2., 2., white);
            for s in [-1., 1.] {
                f.with_save(|f| {
                    f.translate(Vector::new(25. * s, 74. + s * (2. * t.sin() + 6. * energy * (2. * t - 0.6).sin())));
                    f.rotate(-s * 0.18);
                    f.fill(
                        &rect(-15., -9., 30., 21., 10.),
                        grad(-9., 12., 0x24c3ed, 0x036d9f),
                    );
                    f.fill(&rect(-12., -7., 24., 14., 7.), white)
                });
            }
            f.fill(
                &rect(-40., 12., 80., 66., 30.),
                grad(15., 78., 0x58bede, 0x087db5),
            );
            f.fill(
                &rect(-37., 13., 74., 60., 28.),
                grad(22., 73., 0xbce8f9, 0xffffff),
            );
            trademark(&mut f, 0., 50., 20., big);
            for s in [-1., 1.] {
                f.with_save(|f| {
                    if energy > 0. {
                        // Rotate the arm around its shoulder, including during the wave.
                        let lift = if s < 0. { wave } else { 0. };
                        let angle = 0.65 + 0.28 * (2. * t).cos()
                            + lift * (1.45 + 0.42 * (9. * t).sin());
                        f.translate(Vector::new(s * 38., 39. + s * 3. * t.cos()));
                        f.rotate(-s * angle);
                        f.translate(Vector::new(0., 11.));
                    } else {
                        f.translate(Vector::new(s * 47., 43. + s * 3. * t.cos()));
                        f.rotate(s * (0.5 + 0.16 * t.sin()));
                    }
                    f.fill(
                        &rect(-11., -20., 22., 40., 11.),
                        grad(-18., 20., 0x0a97cc, 0x05638e),
                    );
                    f.fill(
                        &rect(-10., -10., 20., 28., 10.),
                        grad(-10., 17., 0xb1e7f7, 0xffffff),
                    );
                    dot(f, 0., 9., 4., cyan)
                })
            }
            f.translate(Vector::new(0., -23.));
            f.rotate(0.045 * t.cos() + look.0 * 0.009 + energy * 0.14 * (t + 0.4).cos());
        }
        for s in [-1., 1.] {
            f.with_save(|f| {
                f.translate(Vector::new(s * 44., -34.));
                f.rotate(s * (0.34 + 0.10 * (t * 2. + s).sin() + energy * 0.16 * (4. * t + s).sin()));
                let ear = Path::new(|p| {
                    p.move_to(P::new(-26., 9.));
                    p.line_to(P::new(-10., -37.));
                    p.quadratic_curve_to(P::new(0., -53.), P::new(10., -37.));
                    p.line_to(P::new(24., 10.));
                    p.close()
                });
                f.fill(&ear, grad(-41., 5., 0x12a9dc, 0x006caa));
                f.scale(0.68_f32);
                f.fill(&ear, grad(-37., 7., 0xf6ffff, 0x7bdfff));
            });
            f.fill(
                &rect(s * 65. - 10., -11., 20., 38., 10.),
                grad(-11., 27., 0x0eaddd, 0x05649c),
            );
            f.fill(&rect(s * 70. - 3., -4., 6., 23., 3.), white)
        }
        f.fill(
            &rect(-67., -55., 134., 110., 48.),
            grad(-55., 54., 0x51d7f6, 0x0074ae),
        );
        f.fill(
            &rect(-65., -53., 130., 104., 47.),
            grad(-53., 52., 0x36bce9, 0x0085c4),
        );
        if big {
            for i in 0..3 {
                binary(
                    &mut f,
                    0.,
                    -47. + i as f32 * 6.,
                    5 + i * 3,
                    0.85,
                    white.scale_alpha(0.75),
                    i,
                )
            }
        }
        f.fill(
            &rect(-59., -28., 118., 73., 34.),
            grad(-30., 45., 0xbce8fc, 0xf7feff),
        );
        f.fill(
            &rect(-56., -25., 112., 66., 31.),
            grad(-25., 41., 0xfefeff, 0xe7faff),
        );
        let joy = (pose.joy / 0.18)
            .min((1.12 - pose.joy) / 0.12)
            .clamp(0., 1.);
        let joy = joy.max((wave * 1.6).min(1.));
        let blink = ((t - 4.65).abs() * (5. - 2. * energy)).min(1.);
        for s in [-1., 1.] {
            let x = s * 24. + look.0;
            let y = 5. + look.1;
            let h = 4. + 22. * blink * (1. - joy);
            if joy > 0.8 {
                let eye = Path::new(|p| {
                    p.move_to(P::new(x - 8., y + 2.));
                    p.quadratic_curve_to(P::new(x, y - 12.), P::new(x + 8., y + 2.));
                });
                f.stroke(
                    &eye,
                    Stroke::default()
                        .with_color(c(0x064569))
                        .with_width(4.5)
                        .with_line_cap(canvas::LineCap::Round),
                );
            } else {
                f.fill(
                    &rect(x - 8., y - h / 2., 16., h, 8_f32.min(h / 2.)),
                    grad(y - 10., y + 11., 0x043456, 0x0373a8),
                );
                if blink > 0.35 && joy < 0.45 {
                    dot(&mut f, x - 2., y - 5. * blink, 3.3 * blink, white);
                    dot(&mut f, x + 3., y + 5. * blink, 1.6 * blink, c(0x5ceaff));
                }
            }
            f.fill(
                &rect(
                    s * 37. - 6. - 2. * joy,
                    17. - joy,
                    12. + 4. * joy,
                    5. + 3. * joy,
                    3.,
                ),
                c(0xff9c9d),
            );
        }
        let x = look.0 * 0.56;
        if joy > 0. {
            let mouth = Path::new(|p| {
                p.move_to(P::new(x - 10., 16.));
                p.quadratic_curve_to(P::new(x, 21. + 22. * joy), P::new(x + 10., 16.));
                p.quadratic_curve_to(P::new(x, 20.), P::new(x - 10., 16.));
            });
            f.fill(&mouth, grad(18., 29., 0x06456b, 0xf66e89));
        }
        let smile = Path::new(|p| {
            p.move_to(P::new(x - 10., 15.));
            p.quadratic_curve_to(P::new(x - 6., 23.), P::new(x, 15. + 3. * joy));
            p.quadratic_curve_to(P::new(x + 6., 23.), P::new(x + 10., 15.))
        });
        f.stroke(
            &smile,
            Stroke::default()
                .with_color(c(0x075481))
                .with_width(2.6)
                .with_line_cap(canvas::LineCap::Round),
        );
        f.fill(&rect(x - 4., 10., 8., 5., 2.5), c(0x009dd3));
        vec![f.into_geometry()]
    }
}

fn binary(f: &mut F, x: f32, y: f32, n: usize, k: f32, color: Color, seed: usize) {
    f.with_save(|f| {
        f.translate(Vector::new(x, y));
        f.scale(k);
        for i in 0..n {
            let left = (i as f32 - (n - 1) as f32 / 2.) * 5.5 - 1.5;
            if (i + seed * 3) % 5 < 2 {
                f.stroke(
                    &rect(left, -2., 3., 4., 1.),
                    Stroke::default().with_color(color).with_width(0.85),
                )
            } else {
                f.fill(&rect(left + 1., -2.3, 1., 4.6, 0.4), color);
                f.fill(&rect(left, -2.2, 1.5, 0.9, 0.3), color)
            }
        }
    });
}
// Rounded lower-case lettering, drawn in a 100-unit circle.
fn trademark(f: &mut F, x: f32, y: f32, r: f32, code: bool) {
    f.with_save(|f| {
        f.translate(Vector::new(x, y));
        f.scale(r / 50.);
        dot(f, 0., 0., 50., c(0x23a9d9));
        if code {
            for i in 0..5 {
                binary(
                    f,
                    0.,
                    -34. + i as f32 * 7.,
                    5 + i * 2,
                    1.,
                    Color::WHITE.scale_alpha(0.86),
                    i,
                )
            }
        }
        let white = Color::WHITE;
        let t = Path::new(|p| {
            p.move_to(P::new(-39., -15.));
            p.line_to(P::new(-27., -15.));
            p.line_to(P::new(-27., -2.));
            p.line_to(P::new(-21., -2.));
            p.line_to(P::new(-21., 11.));
            p.line_to(P::new(-27., 11.));
            p.quadratic_curve_to(P::new(-27., 20.), P::new(-21., 20.));
            p.line_to(P::new(-21., 33.));
            p.quadratic_curve_to(P::new(-39., 33.), P::new(-39., 13.));
            p.close()
        });
        f.fill(&t, white);
        f.fill(&rect(-16., -15., 12., 48., 0.), white);
        let h = Path::new(|p| {
            p.move_to(P::new(-6., 0.));
            p.quadratic_curve_to(P::new(14., -9.), P::new(14., 13.));
            p.line_to(P::new(14., 33.));
            p.line_to(P::new(2., 33.));
            p.line_to(P::new(2., 14.));
            p.quadratic_curve_to(P::new(-1., 8.), P::new(-5., 14.));
            p.close()
        });
        f.fill(&h, white);
        let s = Path::new(|p| {
            p.move_to(P::new(42., -2.));
            p.quadratic_curve_to(P::new(24., -2.), P::new(24., 12.));
            p.quadratic_curve_to(P::new(24., 20.), P::new(19., 20.));
            p.line_to(P::new(19., 33.));
            p.quadratic_curve_to(P::new(36., 33.), P::new(36., 16.));
            p.quadratic_curve_to(P::new(36., 10.), P::new(42., 10.));
            p.close()
        });
        f.fill(&s, white);
    })
}
