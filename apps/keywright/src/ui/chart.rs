//! Charts of a value over time, drawn the way the look says: an area under
//! a line, the line alone, or bars. A sample that got lost is a red bar.

use gpui_kit::prelude::*;
use gpui_kit::*;

use super::theme::{self, hex};

/// `data` from old to new; `None` is a lost sample. The newest is at the
/// right end and `slots` samples fill the width. `top` is the value at the
/// top of the scale.
pub fn draw(data: Vec<Option<f32>>, slots: usize, top: f32, cx: &App) -> Div {
    let l = theme::look(cx);
    let (from, to) = (hex(l.c.accent), hex(l.c.second));
    let bad = hex(l.c.bad);
    let style = l.cfg.charts.clone();
    let dark = l.c.dark;
    let picture = canvas(
        |_, _, _| (),
        move |b, (), window, _| {
            let slots = slots.max(2);
            let skip = data.len().saturating_sub(slots);
            let data = &data[skip..];
            let step = b.size.width / slots as f32;
            let first = slots - data.len();
            // Room for the thickness of the line at both ends of the scale.
            let (low, high) = (b.bottom() - px(1.5), b.top() + px(3.));
            let x = |i: usize| b.left() + step * ((first + i) as f32 + 0.5);
            let y = |v: f32| low - (low - high) * (v / top.max(0.001)).clamp(0., 1.);

            // What got lost lies behind the rest.
            for (i, v) in data.iter().enumerate() {
                if v.is_none() {
                    let w = (step * 0.7).clamp(px(1.5), px(6.));
                    let bar = Bounds::new(point(x(i) - w / 2., b.top()), size(w, b.size.height));
                    window.paint_quad(fill(bar, bad.opacity(0.75)).corner_radii(px(1.5)));
                }
            }
            if style == "bars" {
                let w = (step * 0.72).max(px(1.));
                for (i, v) in data.iter().enumerate() {
                    let Some(v) = *v else { continue };
                    let at = y(v).min(low - px(1.5));
                    let bar = Bounds::from_corners(
                        point(x(i) - w / 2., at),
                        point(x(i) + w / 2., b.bottom()),
                    );
                    window.paint_quad(fill(bar, from).corner_radii(px(2.)));
                }
                return;
            }
            // One line for each run without a gap.
            let mut run: Vec<Point<Pixels>> = Vec::new();
            let paint = |run: &mut Vec<Point<Pixels>>, window: &mut Window| {
                line(run, b.bottom(), style == "area", dark, (from, to), window);
                run.clear();
            };
            for (i, v) in data.iter().enumerate() {
                match v {
                    Some(v) => run.push(point(x(i), y(*v))),
                    None => paint(&mut run, window),
                }
            }
            paint(&mut run, window);
        },
    )
    .absolute()
    .inset_0();
    div().relative().w_full().child(picture)
}

/// A soft curve through the points, with the area under it if asked.
fn line(
    run: &[Point<Pixels>],
    bottom: Pixels,
    area: bool,
    dark: bool,
    (from, to): (Hsla, Hsla),
    window: &mut Window,
) {
    let (Some(first), Some(last)) = (run.first(), run.last()) else {
        return;
    };
    if run.len() == 1 {
        let dot = Bounds::centered_at(*first, size(px(4.), px(4.)));
        window.paint_quad(fill(dot, from).corner_radii(px(2.)));
        return;
    }
    let curve = |p: &mut PathBuilder| {
        for pair in run.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let half = (a.x + b.x) / 2.;
            p.cubic_bezier_to(b, point(half, a.y), point(half, b.y));
        }
    };
    if area {
        let mut p = PathBuilder::fill();
        p.move_to(point(first.x, bottom));
        p.line_to(*first);
        curve(&mut p);
        p.line_to(point(last.x, bottom));
        p.close();
        if let Ok(path) = p.build() {
            let strong = if dark { 0.50 } else { 0.38 };
            window.paint_path(
                path,
                linear_gradient(
                    0.,
                    linear_color_stop(from.opacity(0.03), 0.),
                    linear_color_stop(from.opacity(strong), 1.),
                ),
            );
        }
    }
    let mut p = PathBuilder::stroke(px(2.));
    p.move_to(*first);
    curve(&mut p);
    if let Ok(path) = p.build() {
        window.paint_path(
            path,
            linear_gradient(90., linear_color_stop(from, 0.), linear_color_stop(to, 1.)),
        );
    }
}

/// A round number at or above `v`, for the top of a scale.
pub fn nice(v: f32) -> f32 {
    // Nothing is below what is not a number: the search would never end.
    let v = if v.is_finite() { v } else { 0. };
    let mut unit = 1.;
    loop {
        for step in [1., 2., 5.] {
            if v <= step * unit {
                return f32::max(step * unit, 5.);
            }
        }
        unit *= 10.;
    }
}

/// A bar that fills to a share between 0 and 1.
pub fn meter(share: f32, height: f32, cx: &App) -> Div {
    let l = theme::look(cx);
    let share = share.clamp(0., 1.);
    div()
        .w_full()
        .h(px(height))
        .rounded_full()
        .bg(l.quiet())
        .child(
            div()
                .h_full()
                .w(relative(share))
                .when(share > 0., |d| d.min_w(px(height)))
                .rounded_full()
                .bg(l.gradient()),
        )
}

#[cfg(test)]
mod tests {
    use super::nice;

    #[test]
    fn scales_end_at_round_numbers() {
        assert_eq!(nice(0.), 5.);
        assert_eq!(nice(f32::NAN), 5.);
        assert_eq!(nice(7.), 10.);
        assert_eq!(nice(12.5), 20.);
        assert_eq!(nice(430.), 500.);
    }
}
