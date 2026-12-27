//! Shapes the compositor has no geometry of its own for.
use crate::gfx::Gfx;
use windows::core::*;
use windows::Graphics::{IGeometrySource2D, IGeometrySource2D_Impl};
use windows::Win32::Foundation::E_NOTIMPL;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::System::WinRT::Graphics::Direct2D::*;
use windows::UI::Composition::{CompositionPath, CompositionPathGeometry};
use windows_numerics::Vector2;

#[implement(IGeometrySource2D, IGeometrySource2DInterop)]
struct Source(ID2D1Geometry);
impl IGeometrySource2D_Impl for Source_Impl {}
impl IGeometrySource2DInterop_Impl for Source_Impl {
    fn GetGeometry(&self) -> Result<ID2D1Geometry> {
        Ok(self.0.clone())
    }
    fn TryGetGeometryUsingFactory(&self, _: Ref<ID2D1Factory>) -> Result<ID2D1Geometry> {
        Err(E_NOTIMPL.into())
    }
}

/// The edge of a piece of glass swinging out into a tip and back, in one line. Both sides stand at 45°.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Swing {
    /// Half as wide as the tip would be with sharp corners.
    pub half: f32,
    /// Radius at the point.
    pub round: f32,
    /// Radius where it leaves the edge.
    pub flare: f32,
}
/// tan 22.5°: how far from a corner of 45° its rounding begins, for a radius of one.
const TAN: f32 = std::f32::consts::SQRT_2 - 1.0;
const DIAG: f32 = std::f32::consts::FRAC_1_SQRT_2;

impl Swing {
    /// Whole pixels it stands out from the edge.
    pub fn depth(&self) -> f32 {
        (self.half - self.round * TAN).ceil()
    }
    /// Whole pixels to both sides of the middle before the edge is straight again.
    pub fn reach(&self) -> f32 {
        (self.half + self.flare * TAN).ceil() + 1.0
    }
    /// How far around it the live backdrop has to be looked at. The compositor blurs only what is within
    /// the bounds of the clip, so a tip on its own would be of another colour than the glass it is on.
    pub fn around(&self) -> f32 {
        (self.half * 8.0).ceil()
    }
    /// The left half from the edge to the point, `inset` inside the glass: where the first rounding
    /// begins and ends and where that of the point begins. From the middle, and down from the edge.
    fn half_line(&self, inset: f32) -> [(f32, f32); 3] {
        let (flare, round) = (self.flare + inset, (self.round - inset).max(0.1));
        // Both roundings keep their centres, so a line inside runs at the same distance everywhere.
        let (ax, ay) = (-self.half - self.flare * TAN, self.flare);
        let ty = self.half - self.round / DIAG;
        [(ax, ay - flare), (ax + flare * DIAG, ay - flare * DIAG), (-round * DIAG, ty + round * DIAG)]
    }
    /// In a box of `reach * 2` by `depth + 1`, one pixel of which lies on the glass. Closed it is a
    /// surface, open only the line.
    pub fn geometry(&self, gfx: &Gfx, inset: f32, up: bool, closed: bool) -> Result<CompositionPathGeometry> {
        let (middle, tall) = (self.reach(), self.depth() + 1.0);
        let at = |x: f32, y: f32| Vector2 { X: middle + x, Y: if up { tall - 1.0 - y } else { 1.0 + y } };
        let arc = |to: (f32, f32), r: f32, clockwise: bool| D2D1_ARC_SEGMENT {
            point: at(to.0, to.1),
            size: D2D_SIZE_F { width: r, height: r },
            rotationAngle: 0.0,
            sweepDirection: if clockwise != up { D2D1_SWEEP_DIRECTION_CLOCKWISE } else { D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE },
            arcSize: D2D1_ARC_SIZE_SMALL,
        };
        let [a, b, c] = self.half_line(inset);
        let over = |p: (f32, f32)| (-p.0, p.1);
        let (flare, round) = (self.flare + inset, (self.round - inset).max(0.1));
        unsafe {
            let g = gfx.factory.CreatePathGeometry()?;
            let s = g.Open()?;
            s.BeginFigure(at(-middle, a.1), if closed { D2D1_FIGURE_BEGIN_FILLED } else { D2D1_FIGURE_BEGIN_HOLLOW });
            s.AddLine(at(a.0, a.1));
            s.AddArc(&arc(b, flare, true));
            s.AddLine(at(c.0, c.1));
            s.AddArc(&arc(over(c), round, false));
            s.AddLine(at(-b.0, b.1));
            s.AddArc(&arc(over(a), flare, true));
            s.AddLine(at(middle, a.1));
            if closed {
                s.AddLine(at(middle, -1.0));
                s.AddLine(at(-middle, -1.0));
            }
            s.EndFigure(if closed { D2D1_FIGURE_END_CLOSED } else { D2D1_FIGURE_END_OPEN });
            if closed {
                // Two specks far too small to be seen, on the glass: they widen the bounds.
                let (x, y) = (middle + self.around(), -self.around());
                for side in [-1.0, 1.0] {
                    s.BeginFigure(at(x * side, y), D2D1_FIGURE_BEGIN_FILLED);
                    s.AddLine(at((x - 0.1) * side, y));
                    s.AddLine(at(x * side, y + 0.1));
                    s.EndFigure(D2D1_FIGURE_END_CLOSED);
                }
            }
            s.Close()?;
            let source: IGeometrySource2D = Source(g.cast()?).into();
            gfx.compositor.CreatePathGeometryWithPath(&CompositionPath::Create(&source)?)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_swing_leaves_the_edge_without_a_corner_and_fits_its_box() {
        for s in [Swing { half: 13.0, round: 3.5, flare: 8.0 }, Swing { half: 8.75, round: 2.5, flare: 5.0 }] {
            for inset in [0.0, 0.5] {
                let [a, b, c] = s.half_line(inset);
                assert!((a.1 + inset).abs() < 1e-4, "starts on the line of the edge");
                assert!(-a.0 <= s.reach() - 1.0);
                // Between the roundings it is a straight line at 45°, and there is something of it left.
                assert!(c.0 > b.0 && ((c.0 - b.0) - (c.1 - b.1)).abs() < 1e-3, "{b:?} {c:?}");
            }
            let lowest = s.half - s.round / DIAG + s.round;
            assert!(lowest <= s.depth() && lowest > s.depth() - 1.0);
        }
    }
}
