use crate::desktop::{Patch, Seen, SHRINK, STEP};
use crate::effect::{source, Effect};
use crate::glass::Amount;
use std::ops::Range;
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

const BAND: f32 = 44.0;
const BEND: f32 = 52.0;
const WHOLE: Vector2 = Vector2 { X: 1.0, Y: 1.0 };
const COARSE: usize = 2;
const FINE: f32 = 0.6;
const FEW: usize = 14;
const MANY: usize = 22;
const CRISP: f32 = 12.0;
const SPREAD: f32 = 0.13;
const SOFTEN: f32 = 4.5;
const SHARPEST: f32 = 0.25;
const SPARE: f32 = 9.0;
const SHARE: f32 = 0.38;
const MOST: f32 = 0.49;
pub(crate) const SWELL: f32 = 2.0;

struct Hue {
    name: &'static HSTRING,
    share: [f32; 3],
    side: f32,
}

const PURE: f32 = 0.8;
const REST: f32 = 1.0 - PURE;
const PLAIN: [Hue; 1] = [Hue { name: h!("all"), share: [1.0, 1.0, 1.0], side: 0.0 }];
const RAINBOW: [Hue; 3] = [
    Hue { name: h!("warm"), share: [PURE, REST, 0.0], side: -1.0 },
    Hue { name: h!("middle"), share: [REST, 1.0 - 2.0 * REST, REST], side: 0.0 },
    Hue { name: h!("cold"), share: [0.0, REST, PURE], side: 1.0 },
];

impl Hue {
    fn bends(&self, amount: Amount) -> f32 {
        amount.bend * (1.0 + self.side * SPREAD * amount.fringe)
    }
}

fn hues(amount: Amount) -> &'static [Hue] {
    if amount.fringe * amount.bend > 0.0 {
        &RAINBOW
    } else {
        &PLAIN
    }
}

struct Cut {
    rings: usize,
}

impl Cut {
    fn new(bend: f32) -> Cut {
        Cut { rings: ((FEW as f32 * bend).round() as usize).clamp(FEW, MANY) }
    }
    fn edge(&self, ring: usize) -> f32 {
        BAND * ring as f32 / self.rings as f32
    }
    fn middle(&self, ring: usize) -> f32 {
        ((self.edge(ring) + self.edge(ring + 1)) / 2.0).min(BAND)
    }
    fn crisp(&self, blur: f32) -> usize {
        let least = CRISP / self.edge(1);
        if blur > SHARPEST {
            ((least / blur).round() as usize).clamp(least.round() as usize, self.rings)
        } else {
            self.rings + 1
        }
    }
}

fn bend(depth: f32) -> f32 {
    let u = (1.0 - depth / BAND).max(0.0);
    BEND * u * u
}

pub(crate) fn reach(unit: f32, amount: f32) -> f32 {
    BEND * SWELL * unit * amount
}

pub(crate) struct Refraction {
    pub visual: ContainerVisual,
    _thick: CompositionPropertySet,
    _seen: Seen,
}

// Effect factories are immutable and compositor-specific. Reuse shaders
// between islands and newly opened menus, never the animated brushes.
pub(crate) type BlurCache = std::rc::Rc<std::cell::RefCell<Vec<(usize, u32, CompositionEffectFactory)>>>;
struct Ring<'a> {
    shrink: f32,
    cache: BlurCache,
    c: &'a Compositor,
    shape: &'a CompositionPropertySet,
    thick: CompositionPropertySet,
    amount: Amount,
}

impl Ring<'_> {
    fn expr(&self, e: impl Into<String>) -> Result<ExpressionAnimation> {
        let x = self.c.CreateExpressionAnimationWithExpression(&HSTRING::from(e.into()))?;
        x.SetReferenceParameter(h!("g"), self.shape)?;
        x.SetReferenceParameter(h!("b"), &self.thick)?;
        Ok(x)
    }
    fn clip(&self, from: f32) -> Result<CompositionGeometricClip> {
        let round = self.c.CreateRoundedRectangleGeometry()?;
        round.StartAnimation(h!("Offset"), &self.expr(format!("b.deep * {from}"))?)?;
        round.StartAnimation(h!("Size"), &self.expr(format!("(b.half - b.deep * {from}) * 2"))?)?;
        round.StartAnimation(h!("CornerRadius"), &self.expr(format!("Max(Vector2(b.r, b.r) - b.deep * {from}, Vector2(0, 0))"))?)?;
        self.c.CreateGeometricClipWithGeometry(&round)
    }
    fn stack(&self, cut: &Cut, clips: &[CompositionGeometricClip], background: &CompositionBrush, hue: &Hue, rings: Range<usize>) -> Result<ContainerVisual> {
        let stack = self.c.CreateContainerVisual()?;
        let shrink = self.shrink;
        let bends = hue.bends(self.amount);
        for i in rings.clone() {
            let middle = cut.middle(i);
            let (ring, seen) = (self.c.CreateContainerVisual()?, self.c.CreateSpriteVisual()?);
            ring.SetRelativeSizeAdjustment(WHOLE)?;
            seen.SetRelativeSizeAdjustment(WHOLE)?;
            seen.SetBrush(background)?;
            let f = format!("(b.half - {middle} * b.deep) / (b.half - {} * b.deep)", middle - bends * bend(middle));
            seen.StartAnimation(h!("Scale.XY"), &self.expr(format!("Vector2({shrink}, {shrink}) * {f}"))?)?;
            seen.StartAnimation(h!("Offset.XY"), &self.expr(format!("b.half + b.from * {f}"))?)?;
            ring.Children()?.InsertAtTop(&seen)?;
            if !i.is_multiple_of(COARSE) && i != rings.start && i < cut.rings {
                ring.StartAnimation(h!("Opacity"), &self.expr(format!("b.t < {FINE} ? 0 : 1"))?)?;
            }
            if i > 0 {
                ring.SetClip(&clips[i - 1])?;
            }
            stack.Children()?.InsertAtTop(&ring)?;
        }
        Ok(stack)
    }
    fn soft(&self, stacks: &[(&Hue, ContainerVisual)], unit: f32, soft: f32) -> Result<SpriteVisual> {
        let (c, spare) = (self.c, SPARE * unit * soft);
        let shrink = self.shrink;
        let size = self.expr(format!("Vector2(Ceil((g.w + {0}) / {shrink} / {STEP}) * {STEP}, Ceil((g.h + {0}) / {shrink} / {STEP}) * {STEP})", spare * 2.0))?;
        let radius = SOFTEN * unit * soft / shrink;
        let mut cache = self.cache.borrow_mut();
        let brush = if let Some((_, _, factory)) = cache.iter().find(|(n, r, _)| *n == stacks.len() && *r == radius.to_bits()) {
            factory.CreateBrush()?
        } else {
            let joined = match stacks {
                [one] => source(one.0.name)?,
                _ => Effect::sum(stacks.iter().map(|(h, _)| Effect::only(source(h.name)?, h.share, stacks.len()).cast()).collect::<Result<_>>()?).cast()?,
            };
            let factory = c.CreateEffectFactory(&Effect::blur(joined, radius))?;
            let brush = factory.CreateBrush()?;
            if cache.len() >= 6 {
                cache.remove(0);
            }
            cache.push((stacks.len(), radius.to_bits(), factory));
            brush
        };
        drop(cache);
        for (hue, rings) in stacks {
            rings.SetScale(Vector3 { X: 1.0 / shrink, Y: 1.0 / shrink, Z: 1.0 })?;
            rings.SetOffset(Vector3 { X: spare / shrink, Y: spare / shrink, Z: 0.0 })?;
            let room = c.CreateContainerVisual()?;
            room.Children()?.InsertAtTop(rings)?;
            room.StartAnimation(h!("Size"), &size)?;
            let bent = c.CreateVisualSurface()?;
            bent.SetSourceVisual(&room)?;
            bent.StartAnimation(h!("SourceSize"), &size)?;
            let source = c.CreateSurfaceBrushWithSurface(&bent)?;
            source.SetStretch(CompositionStretch::Fill)?;
            brush.SetSourceParameter(hue.name, &source)?;
        }
        let sheet = c.CreateSpriteVisual()?;
        sheet.SetBrush(&brush)?;
        sheet.SetScale(Vector3 { X: shrink, Y: shrink, Z: 1.0 })?;
        sheet.SetOffset(Vector3 { X: -spare, Y: -spare, Z: 0.0 })?;
        sheet.StartAnimation(h!("Size"), &size)?;
        Ok(sheet)
    }
}

impl Refraction {
    pub fn new(c: &Compositor, shape: &CompositionPropertySet, patch: Patch, unit: f32, amount: Amount) -> Result<Refraction> {
        let shrink = patch.shrink;
        let r = Ring { shrink, cache: patch.blur_cache.clone(), c, shape, thick: c.CreatePropertySet()?, amount };
        r.thick.InsertScalar(h!("t"), 1.0)?;
        r.thick.InsertScalar(h!("r"), 0.0)?;
        for name in [h!("half"), h!("deep"), h!("from")] {
            r.thick.InsertVector2(name, Vector2::default())?;
        }
        let [x, y] = &patch.origin;
        let thick = format!("Min(Min({unit}, Min(g.w, g.h) * {}) * g.k, Min(g.w, g.h) * {})", SHARE / BAND, MOST / BAND);
        let from = format!("Vector2({shrink} * {x} - g.px + g.w * (g.ax - 0.5), {shrink} * {y} - g.py + g.h * (g.ay - 0.5))");
        for (name, e) in [(h!("t"), thick.as_str()), (h!("r"), "Min(g.r, g.h / 2)"), (h!("half"), "Vector2(g.w / 2, g.h / 2)"), (h!("deep"), "Vector2(b.t, b.t)"), (h!("from"), &from)] {
            r.thick.StartAnimation(name, &r.expr(e)?)?;
        }

        let [w, h] = &patch.size;
        let size = r.expr(format!("Vector2({w}, {h})"))?;
        let mut cut = Cut::new(amount.bend);
        // No extra refraction slices for sub-pixel edges at lower resolutions.
        cut.rings = if amount.bend == 0. { 1 } else { ((cut.rings as f32 * SHRINK / shrink).round() as usize).max(6) };
        // The colour and wallpaper blend is identical for every slice and
        // colour channel. Keep one live compositor surface per glass, in
        // patch coordinates. No frame copies or CPU timers are involved.
        let shared = || -> Result<CompositionBrush> {
            let sheet = c.CreateSpriteVisual()?;
            sheet.SetBrush(&patch.clear)?;
            sheet.StartAnimation(h!("Size"), &size)?;
            let live = c.CreateVisualSurface()?;
            live.SetSourceVisual(&sheet)?;
            live.StartAnimation(h!("SourceSize"), &size)?;
            let brush = c.CreateSurfaceBrushWithSurface(&live)?;
            brush.SetStretch(CompositionStretch::Fill)?;
            brush.cast()
        };
        let background = if shrink > SHRINK && cut.rings > 1 { shared().or_else(|_| patch.clear.cast())? } else { patch.clear.cast()? };
        let clips = (1..=cut.rings).map(|i| r.clip(cut.edge(i))).collect::<Result<Vec<_>>>()?;
        let visual = c.CreateContainerVisual()?;
        visual.StartAnimation(h!("Offset"), &r.expr("Vector3(g.px - g.w * g.ax, g.py - g.h * g.ay, 0)")?)?;
        let inner = cut.crisp(amount.blur);
        for (hues, rings, soft) in [(hues(amount), 0..inner, SHARPEST), (&PLAIN, inner..cut.rings + 1, amount.blur)] {
            if rings.is_empty() {
                continue;
            }
            let mut stacks = vec![];
            for hue in hues {
                let stack = r.stack(&cut, &clips, &background, hue, rings.clone())?;
                stack.StartAnimation(h!("Size"), &size)?;
                stacks.push((hue, stack));
            }
            visual.Children()?.InsertAtTop(&r.soft(&stacks, unit, soft)?)?;
        }
        Ok(Refraction { visual, _thick: r.thick, _seen: patch.seen })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::{tests::*, Desktop};
    use crate::gfx::Gfx;
    use smooth_shapes::color::{rgb, Haze};
    use std::rc::Rc;

    const STRONGEST: f32 = 2.0;
    const LOOK: Amount = Amount { blur: 0.0, bend: 1.7, fringe: 1.6, flex: 0.0 };

    #[test]
    fn the_bend_ends_where_the_middle_begins() {
        assert_eq!((bend(0.0), bend(BAND)), (BEND, 0.0));
        assert!((0..440).all(|i| bend(i as f32 / 10.0) > bend(i as f32 / 10.0 + 0.1)));
        assert!(reach(1.0, 1.0) >= BEND * SWELL);
    }
    #[test]
    fn rings_fill_the_band_and_get_thinner_the_more_it_bends() {
        assert_eq!([0.0, 1.0, 1.25, STRONGEST].map(|b| Cut::new(b).rings), [FEW, FEW, 18, MANY]);
        for cut in [FEW, 18, MANY].map(|rings| Cut { rings }) {
            assert_eq!((cut.edge(0), cut.edge(cut.rings), cut.middle(cut.rings)), (0.0, BAND, BAND));
            assert!(cut.edge(1) < SHRINK * 1.1);
        }
    }
    #[test]
    fn the_sharp_edge_gets_wider_the_less_is_blurred() {
        for cut in [FEW, MANY].map(|rings| Cut { rings }) {
            let wide = |blur: f32| cut.edge(cut.crisp(blur));
            assert_eq!([0.0, SHARPEST].map(|b| cut.crisp(b)), [cut.rings + 1; 2]);
            assert!([1.0, 2.0].map(wide).iter().all(|w| (w - CRISP).abs() < cut.edge(1)));
            assert!((0..200).map(|i| i as f32 / 100.0).all(|b| wide(b) >= wide(b + 0.01)));
        }
    }
    #[test]
    fn the_colours_add_up_to_white() {
        for hues in [&PLAIN[..], &RAINBOW[..]] {
            for i in 0..3 {
                assert!((hues.iter().map(|h| h.share[i]).sum::<f32>() - 1.0).abs() < 1e-6);
            }
            assert_eq!(hues.iter().map(|h| h.side).sum::<f32>(), 0.0);
        }
        assert_eq!(hues(Amount { fringe: 0.0, ..LOOK }).len(), 1);
        assert_eq!(hues(Amount { bend: 0.0, ..LOOK }).len(), 1);
        assert_eq!(hues(LOOK).len(), RAINBOW.len());
    }
    #[test]
    fn the_strongest_edge_stays_within_reach() {
        const STEPS: usize = 440;
        for amount in [0.0, 0.5, 1.0, 1.5, STRONGEST] {
            for bends in RAINBOW.each_ref().map(|h| h.bends(Amount { bend: amount, fringe: STRONGEST, ..LOOK })) {
                let from = |i: usize| {
                    let depth = BAND * i as f32 / STEPS as f32;
                    (depth, depth - bends * bend(depth))
                };
                assert_eq!(from(STEPS), (BAND, BAND));
                for (depth, seen) in (0..=STEPS).map(from) {
                    assert!(seen <= depth && seen >= -reach(1.0, amount));
                    let half = BAND / MOST / 2.0;
                    let shrunk = (half - depth) / (half - seen);
                    assert!(shrunk > 0.0 && shrunk <= 1.0);
                }
                assert!((0..STEPS).map(|i| from(i + 1).1 - from(i).1).all(|d| d > 0.0));
            }
        }
    }

    fn line(gfx: &Rc<Gfx>, amount: Amount) -> Vec<[f32; 3]> {
        const SLOPE: f32 = 30.0;
        let c = &gfx.compositor;
        let mut d = Desktop::new(gfx, 0, SIZE, None, rgb(0), Haze::full(true)).unwrap();
        behind(&d, &sheet(gfx, 0x303030));
        let bar = sheet(gfx, 0xd0d0d0);
        bar.SetSize(Vector2 { X: 14.0, Y: 900.0 }).unwrap();
        bar.SetOffset(Vector3 { X: 493.0, Y: -200.0, Z: 0.0 }).unwrap();
        bar.SetCenterPoint(Vector3 { X: 7.0, Y: 450.0, Z: 0.0 }).unwrap();
        bar.SetRotationAngleInDegrees(SLOPE).unwrap();
        behind(&d, &bar);
        picture(&mut d);
        let shape = c.CreatePropertySet().unwrap();
        for (name, v) in [(h!("px"), 300.0), (h!("py"), 200.0), (h!("w"), 400.0), (h!("h"), 300.0), (h!("ax"), 0.0), (h!("ay"), 0.0), (h!("r"), 28.0), (h!("k"), 1.0)] {
            shape.InsertScalar(name, v).unwrap();
        }
        let expr = |e: &HSTRING| {
            let x = c.CreateExpressionAnimationWithExpression(e)?;
            x.SetReferenceParameter(h!("g"), &shape)?;
            Ok(x)
        };
        let patch = d.scene().patch(c, reach(1.0, amount.bend), expr).unwrap();
        let bent = Refraction::new(c, &shape, patch, 1.0, amount).unwrap();
        let held = c.CreateContainerVisual().unwrap();
        held.SetOffset(Vector3 { X: -300.0, Y: -200.0, Z: 0.0 }).unwrap();
        held.Children().unwrap().InsertAtTop(&bent.visual).unwrap();
        let px = photo(gfx, &held.cast().unwrap());
        let middle = |y: usize, colour: usize| {
            let row = |x: usize| px[(y * 400 + x) * 4 + colour] as f32;
            let dark = row(60).min(row(340));
            let (sum, at) = (60..340).map(|x| (x, (row(x) - dark - 12.0).max(0.0))).fold((0.0, 0.0), |(s, a), (x, v)| (s + v, a + v * x as f32));
            at / sum
        };
        (0..70).map(|y| [0, 1, 2].map(|colour| middle(y, colour))).collect()
    }
    #[test]
    fn a_line_bends_in_one_smooth_curve() {
        let (_queue, gfx) = stage();
        for blur in [0.0, 0.5, 1.0] {
            let at = line(&gfx, Amount { blur, ..LOOK });
            let jumps = at.windows(3).flat_map(|w| [0, 1, 2].map(|i| (w[0][i] - 2.0 * w[1][i] + w[2][i]).abs()));
            let most = jumps.fold(0.0, f32::max);
            assert!(most < 0.7, "{blur} {most} {at:?}");
        }
    }
    #[test]
    fn colours_part_at_the_edge_and_meet_inside() {
        let apart = |a: &[f32; 3]| (a[0] - a[2]).abs();
        let (_queue, gfx) = stage();
        let at = line(&gfx, LOOK);
        assert!(apart(&at[3]) > 1.0 && apart(&at[3]) > apart(&at[20]) && apart(&at[60]) < 0.1, "{at:?}");
        assert!((at[3][1] - at[3][0]) * (at[3][2] - at[3][1]) > 0.0);
        assert!(line(&gfx, Amount { fringe: 0.0, ..LOOK }).iter().all(|a| apart(a) < 0.1));
    }
}
