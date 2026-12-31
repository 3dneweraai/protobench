//! Whether the window has where to be whole. The size it opens with is more than
//! many laptops have, by the time the system enlarged what is drawn: there it
//! would open with a part of it beyond the edge, and under the bar of the system.
//! On one of those it opens filling the screen.

use eframe::egui::{Context, Vec2, ViewportCommand, vec2};

use crate::{app::App, feature::Feature};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("fits").each_frame(App::fill_a_small_screen);

/// The size that the window opens with, in points.
pub(crate) const SIZE: Vec2 = vec2(1360.0, 860.0);
/// What its own bar and the one of the system take of the height.
const BARS: f32 = 80.0;

/// Whether the screen was looked at: it is once, as the window opens. From then
/// on its size is what the person makes of it.
#[derive(Default)]
struct Looked(bool);

impl App {
    fn fill_a_small_screen(&mut self, ctx: &Context) {
        fill_when_small(&mut self.states.get_mut::<Looked>().0, ctx);
    }
}

fn fill_when_small(looked: &mut bool, ctx: &Context) {
    if *looked {
        return;
    }
    // The system may take some frames to say on which screen it is.
    if let Some(screen) = ctx.input(|input| input.viewport().monitor_size) {
        *looked = true;
        if screen.x < SIZE.x || screen.y < SIZE.y + BARS {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(true));
        }
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::{RawInput, ViewportId};

    use super::*;

    /// Whether a window fills the screen in a frame where the system says this of
    /// its size.
    fn fills(looked: &mut bool, ctx: &Context, screen: Option<Vec2>) -> bool {
        let mut input = RawInput::default();
        input
            .viewports
            .entry(ViewportId::ROOT)
            .or_default()
            .monitor_size = screen;
        let mut out = ctx.run_ui(input, |ui| fill_when_small(looked, ui.ctx()));
        // Nothing is drawn here.
        out.textures_delta.clear();
        out.viewport_output[&ViewportId::ROOT]
            .commands
            .contains(&ViewportCommand::Maximized(true))
    }

    #[test]
    fn it_fills_a_screen_that_it_does_not_fit_in() {
        // One of 1366 by 768, one of 1920 by 1080 enlarged by half, one that is
        // tall enough and narrow, and one where only the bars do not fit.
        for (wide, tall) in [
            (1366.0, 768.0),
            (1280.0, 720.0),
            (1200.0, 1920.0),
            (1440.0, 900.0),
        ] {
            assert!(
                fills(&mut false, &Context::default(), Some(vec2(wide, tall))),
                "{wide} by {tall}"
            );
        }
        for (wide, tall) in [(1920.0, 1080.0), (1680.0, 1050.0)] {
            assert!(
                !fills(&mut false, &Context::default(), Some(vec2(wide, tall))),
                "{wide} by {tall}"
            );
        }
    }

    #[test]
    fn it_does_that_once_when_the_screen_is_known() {
        let (mut looked, ctx) = (false, Context::default());
        let small = Some(vec2(1024.0, 768.0));
        assert!(!fills(&mut looked, &ctx, None));
        assert!(fills(&mut looked, &ctx, small));
        // Made smaller by the person, it stays so.
        assert!(!fills(&mut looked, &ctx, small));
    }
}
