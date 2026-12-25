//! Toasts: short notices stacked at the bottom right of the screen. A new
//! one rises from below and takes the top of the stack; one that has been
//! read long enough leaves to the right, off the screen, and those above it settle down.
//! Every movement is a spring, so it overshoots a little and comes to rest.

use bevy_egui::egui;

/// How long a notice stays before it leaves.
const SHOWN_SECONDS: f64 = 6.0;
/// How many are shown at once; an older one leaves early to make room.
const MOST: usize = 5;
/// Space between two toasts, and between the stack and the screen's edge.
const GAP: f32 = 8.0;
/// How far to the right a toast travels while it fades out.
const EXIT: f32 = 260.0;

/// A value pulled towards a target by a spring with some friction.
#[derive(Clone, Copy, Default)]
struct Spring {
    at: f32,
    speed: f32,
}

impl Spring {
    /// Stiff enough to arrive in about half a second, loose enough to
    /// overshoot once on the way.
    const PULL: f32 = 180.0;
    const FRICTION: f32 = 14.0;

    fn step(&mut self, target: f32, seconds: f32) {
        // Small steps: one long frame must not throw the spring away.
        let steps = (seconds / 0.004).ceil().clamp(1.0, 50.0);
        let dt = seconds.min(0.2) / steps;
        for _ in 0..steps as u32 {
            let force = Self::PULL * (target - self.at) - Self::FRICTION * self.speed;
            self.speed += force * dt;
            self.at += self.speed * dt;
        }
    }
}

struct Toast {
    /// Tells the toasts apart for egui, whatever their order becomes.
    serial: u64,
    text: String,
    /// A warning stays as long as it is true, and is drawn in its colour.
    warning: bool,
    born: f64,
    leaving: bool,
    /// How far above the bottom of the stack it is drawn.
    up: Spring,
    /// How far to the right of its place it is drawn.
    right: Spring,
    /// How tall it was drawn last frame.
    height: f32,
}

#[derive(Default)]
pub struct Toasts {
    list: Vec<Toast>,
    serial: u64,
    /// The clock at the last frame drawn.
    clock: f64,
}

impl Toasts {
    /// Adds a notice on top of the stack.
    pub fn push(&mut self, text: String, now: f64) {
        self.add(text, false, now);
    }

    fn add(&mut self, text: String, warning: bool, now: f64) {
        self.serial += 1;
        self.list.push(Toast {
            serial: self.serial,
            text,
            warning,
            born: now,
            leaving: false,
            // It starts below the screen's edge and springs up.
            up: Spring {
                at: -80.0,
                speed: 0.0,
            },
            right: Spring::default(),
            height: 36.0,
        });
    }

    /// Draws the stack with its bottom right corner at `corner`. `warnings`
    /// are what is wrong right now: each has a toast for as long as it is
    /// in the list.
    pub fn show(&mut self, ctx: &egui::Context, corner: egui::Pos2, warnings: &[&str], now: f64) {
        let seconds = (now - self.clock).clamp(0.0, 0.2) as f32;
        self.clock = now;
        for warning in warnings {
            let shown = |toast: &Toast| toast.warning && !toast.leaving && toast.text == *warning;
            if !self.list.iter().any(shown) {
                self.add((*warning).to_owned(), true, now);
            }
        }
        let staying = self.list.iter().filter(|toast| !toast.leaving).count();
        let mut early = staying.saturating_sub(MOST);
        for toast in self.list.iter_mut().filter(|toast| !toast.leaving) {
            let over = match toast.warning {
                true => !warnings.contains(&toast.text.as_str()),
                false => now - toast.born > SHOWN_SECONDS || early > 0,
            };
            if over {
                early = early.saturating_sub(usize::from(!toast.warning));
                toast.leaving = true;
                // A step back before the run to the right.
                toast.right.speed = -260.0;
            }
        }
        self.list.retain(|toast| toast.right.at < EXIT);

        let mut slot = 0.0;
        for toast in &mut self.list {
            toast.up.step(slot, seconds);
            if toast.leaving {
                toast.right.step(EXIT + 40.0, seconds);
            } else {
                // One that leaves gives its place to those above it.
                slot += toast.height + GAP;
            }
            let fade = (1.0 - toast.right.at / EXIT).clamp(0.0, 1.0);
            let at = corner + egui::vec2(toast.right.at, -toast.up.at);
            let shown = egui::Area::new(egui::Id::new(("toast", toast.serial)))
                .order(egui::Order::Foreground)
                .pivot(egui::Align2::RIGHT_BOTTOM)
                .fixed_pos(at)
                .interactable(false)
                .show(ctx, |ui| {
                    ui.set_opacity(fade);
                    egui::Frame::popup(ui.style())
                        .inner_margin(egui::Margin::symmetric(14, 9))
                        .show(ui, |ui| {
                            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                            let text = egui::RichText::new(&toast.text).size(16.0);
                            match toast.warning {
                                true => ui.colored_label(ui.visuals().warn_fg_color, text),
                                false => ui.label(text.strong()),
                            }
                        });
                });
            toast.height = shown.response.rect.height();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Draws one frame of the stack, with no window.
    fn frame(toasts: &mut Toasts, warnings: &[&str], now: f64) {
        let ctx = egui::Context::default();
        ctx.begin_pass(egui::RawInput::default());
        toasts.show(&ctx, egui::pos2(800.0, 600.0), warnings, now);
        // The font texture it asks for has no screen to go to.
        ctx.end_pass().textures_delta.clear();
    }

    fn staying(toasts: &Toasts) -> Vec<&str> {
        let staying = toasts.list.iter().filter(|toast| !toast.leaving);
        staying.map(|toast| toast.text.as_str()).collect()
    }

    #[test]
    fn a_sixth_toast_sends_the_oldest_away() {
        let mut toasts = Toasts::default();
        for number in 1..=6 {
            toasts.push(number.to_string(), 0.0);
        }
        frame(&mut toasts, &[], 0.0);
        assert_eq!(staying(&toasts), ["2", "3", "4", "5", "6"]);
    }

    #[test]
    fn a_toast_leaves_to_the_right_when_its_time_is_up() {
        let mut toasts = Toasts::default();
        toasts.push("Battle won".to_owned(), 0.0);
        frame(&mut toasts, &[], SHOWN_SECONDS - 0.1);
        assert_eq!(staying(&toasts), ["Battle won"]);
        let mut now = SHOWN_SECONDS + 0.1;
        frame(&mut toasts, &[], now);
        assert!(staying(&toasts).is_empty());
        let mut furthest: f32 = 0.0;
        while let Some(toast) = toasts.list.first() {
            furthest = furthest.max(toast.right.at);
            assert!(now < 20.0, "it never left");
            now += 1.0 / 60.0;
            frame(&mut toasts, &[], now);
        }
        assert!(furthest > EXIT / 2.0, "it went {furthest} to the right");
    }

    #[test]
    fn a_warning_stays_while_it_is_true_and_leaves_after() {
        let mut toasts = Toasts::default();
        let trouble = ["No connection"];
        frame(&mut toasts, &trouble, 0.0);
        frame(&mut toasts, &trouble, 100.0);
        assert_eq!(staying(&toasts), trouble);
        frame(&mut toasts, &[], 100.1);
        assert!(staying(&toasts).is_empty());
    }

    #[test]
    fn a_spring_overshoots_and_then_rests_on_its_target() {
        let mut spring = Spring::default();
        let mut furthest: f32 = 0.0;
        for _ in 0..120 {
            spring.step(100.0, 1.0 / 60.0);
            furthest = furthest.max(spring.at);
        }
        assert!(furthest > 101.0, "no overshoot: {furthest}");
        assert!(
            (spring.at - 100.0).abs() < 0.5,
            "not at rest: {}",
            spring.at
        );
    }

    #[test]
    fn a_long_frame_does_not_throw_a_spring_away() {
        let mut spring = Spring::default();
        spring.step(100.0, 5.0);
        assert!(spring.at.is_finite() && spring.at.abs() < 300.0);
    }
}
