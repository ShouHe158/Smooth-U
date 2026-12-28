use super::*;

impl App {
    fn wheel_enabled(&self) -> bool {
        self.st.cfg.scroll.on && self.run.controls_shell() && !self.game
    }
    pub(super) fn glide(&mut self) {
        if self.wheel_enabled() {
            scroll::start(&self.st.cfg.scroll);
        } else {
            scroll::stop();
        }
        self.trying = None;
        self.try_wheel();
        self.after(Tick::Wheel, 200);
    }
    pub fn try_wheel(&mut self) {
        let here = matches!(self.panel(), Some(What::Settings(Page::Scroll))) && matches!(self.hover, Some((_, Slot::Sheet, _)));
        let feel = (here && self.wheel_enabled()).then(|| self.st.cfg.scroll.feel_of(self.st.program.as_deref()).clone());
        if feel != self.trying {
            scroll::try_here(feel.as_ref());
            self.trying = feel;
        }
    }
    pub(super) fn watch_wheel(&mut self) {
        let taken = scroll::waiting();
        if taken != self.st.wheel_taken {
            self.st.wheel_taken = taken;
            self.dirty |= topic::VIEW;
        }
        if taken {
            self.after(Tick::Wheel, 500);
        }
    }
}
