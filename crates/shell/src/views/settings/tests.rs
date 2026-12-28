use super::*;
use crate::surface::{Cx, Place, Surface};
use smooth_compose::{parts::Lens, Backdrop, Gfx, GlassStyle};

fn component_switches(page: &crate::surface::Page, cfg: &Config) -> [Place; 2] {
    let order = page.order();
    let tray = order.iter().position(|&p| matches!(page.spot(p).unwrap().act, Act::Open(What::Quick(Quick::Tray)))).expect("tray icons row");
    let switches = [order[tray + 1], order[tray + 2]];
    let rows = [(tr("Music"), cfg.bar.show_music), (super::last_copy_name(), cfg.bar.show_recent_copy)];
    for (place, (name, on)) in switches.into_iter().zip(rows) {
        let spot = page.spot(place).unwrap();
        assert_eq!(spot.label, name);
        assert_eq!(spot.role, Role::Toggle(on));
        let count = order.iter().filter_map(|&p| page.spot(p)).filter(|s| s.label == name && matches!(s.role, Role::Toggle(_))).count();
        assert_eq!(count, 1, "duplicate {name} toggle");
    }
    switches
}

#[test]
fn music_and_recent_copy_have_independent_bar_switches() -> windows::core::Result<()> {
    // Use a detached settings surface, including its real scroller and hit targets.
    let (_guard, _queue) = crate::render::test_dispatcher()?;
    let scale = 1.5;
    let gfx = Gfx::new()?;
    let lens = Lens::new(&gfx)?;
    let style = GlassStyle::new(&gfx, Backdrop::Solid, scale, 0.0)?;
    let what = What::Settings(Page::Bar);
    for (history, h) in [(false, 614.4), (true, 720.0)] {
        let ctx = Ctx { flat: false, apps: 0, monitor: 1, w: 1280.0, h };
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: false, h24: true, language: "en", accent: None };
        let mut st = State::new(Default::default(), look);
        st.cfg.feeds.clipboard = history;
        st.cfg.bar.show_music = true;
        st.cfg.bar.show_recent_copy = true;
        st.cfg.repair();
        let (w, h) = crate::views::size(&st, &gfx.shared, ctx, &what);
        let panel = rect(200.0, 50.0, w, h);
        let cx = Cx { gfx: &gfx, st: &st, pal: &st.pal, win: 0, motion: Default::default(), ctx, scale, lens: &lens };
        let mut surface = Surface::new(&cx, &style, (ctx.w * scale, ctx.h * scale), &what, panel, (0.5, 0.5))?;
        // Adding Scrolling must leave About and its Quit action reachable on short screens.
        let page = &surface.page;
        let about = page.order().into_iter().find(|&p| matches!(page.spot(p).unwrap().act, Act::Open(What::Settings(Page::About)))).unwrap();
        let r = page.place(about).unwrap();
        assert!(r.bottom() <= panel.h);
        assert_eq!(page.hit(r.cx(), r.cy()), Some(about));
        let mut switches = component_switches(&surface.page, &st.cfg);
        surface.page.focus(&cx, &what, Some(switches[1]))?;

        // Turn music off, toggle the still-visible copy row both ways, then use music alone.
        for (index, music, copy) in [(0, false, true), (1, false, false), (1, false, true), (0, true, true), (1, true, false)] {
            let target = switches[index];
            let r = surface.page.place(target).unwrap();
            let hit = surface.page.hit(r.right() - ROW_PAD - 21.0, r.cy()).expect("switch centre must be clickable");
            assert_eq!(hit, target);
            let Act::Set(change) = &surface.page.spot(hit).unwrap().act else { panic!("expected a settings action") };
            change(&mut st.cfg);
            st.cfg.repair();
            assert_eq!((st.cfg.bar.show_music, st.cfg.bar.show_recent_copy, st.cfg.feeds.clipboard), (music, copy, history));
            let cx = Cx { gfx: &gfx, st: &st, pal: &st.pal, win: 0, motion: Default::default(), ctx, scale, lens: &lens };
            surface.update(&cx, &what, panel, crate::views::topic::ALL, None)?;
            switches = component_switches(&surface.page, &st.cfg);
        }
    }
    Ok(())
}
