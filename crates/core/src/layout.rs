//! Window rectangle math (Rectangle Pro style named layouts, grids, zones).

use crate::config::ZoneLayout;
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rect { x, y, w, h }
    }
    pub fn right(&self) -> i32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }
    pub fn contains(&self, px: i32, py: i32) -> bool {
        px >= self.x && px < self.right() && py >= self.y && py < self.bottom()
    }
    pub fn union(&self, o: &Rect) -> Rect {
        let x = self.x.min(o.x);
        let y = self.y.min(o.y);
        Rect {
            x,
            y,
            w: self.right().max(o.right()) - x,
            h: self.bottom().max(o.bottom()) - y,
        }
    }
    pub fn center(&self) -> (i32, i32) {
        (self.x + self.w / 2, self.y + self.h / 2)
    }
    pub fn approx_eq(&self, o: &Rect, tol: i32) -> bool {
        (self.x - o.x).abs() <= tol && (self.y - o.y).abs() <= tol && (self.w - o.w).abs() <= tol && (self.h - o.h).abs() <= tol
    }
    /// Shrink by `gap/2` on every side (gaps between windows add up to `gap`).
    pub fn inset(&self, gap: i32) -> Rect {
        if gap <= 0 {
            return *self;
        }
        let g = gap / 2;
        Rect {
            x: self.x + g,
            y: self.y + g,
            w: (self.w - 2 * g).max(1),
            h: (self.h - 2 * g).max(1),
        }
    }
}

/// Fractional rect of the work area.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frac {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

pub fn frac(x: f64, y: f64, w: f64, h: f64) -> Frac {
    Frac { x, y, w, h }
}

pub fn apply_frac(work: Rect, f: Frac, gap: i32) -> Rect {
    // outer gap on the work-area edge as well
    let area = if gap > 0 {
        Rect {
            x: work.x + gap / 2,
            y: work.y + gap / 2,
            w: work.w - gap,
            h: work.h - gap,
        }
    } else {
        work
    };
    let x0 = area.x as f64 + area.w as f64 * f.x;
    let y0 = area.y as f64 + area.h as f64 * f.y;
    let x1 = area.x as f64 + area.w as f64 * (f.x + f.w);
    let y1 = area.y as f64 + area.h as f64 * (f.y + f.h);
    let r = Rect {
        x: x0.round() as i32,
        y: y0.round() as i32,
        w: (x1 - x0).round() as i32,
        h: (y1 - y0).round() as i32,
    };
    r.inset(gap)
}

const T: f64 = 1.0 / 3.0;

/// Named layouts. Returns the fraction of the work area.
pub fn named(layout: &str) -> Option<Frac> {
    let f = match layout {
        "leftHalf" => frac(0.0, 0.0, 0.5, 1.0),
        "rightHalf" => frac(0.5, 0.0, 0.5, 1.0),
        "topHalf" => frac(0.0, 0.0, 1.0, 0.5),
        "bottomHalf" => frac(0.0, 0.5, 1.0, 0.5),
        "centerHalf" => frac(0.25, 0.0, 0.5, 1.0),
        "topLeft" => frac(0.0, 0.0, 0.5, 0.5),
        "topRight" => frac(0.5, 0.0, 0.5, 0.5),
        "bottomLeft" => frac(0.0, 0.5, 0.5, 0.5),
        "bottomRight" => frac(0.5, 0.5, 0.5, 0.5),
        "leftThird" => frac(0.0, 0.0, T, 1.0),
        "centerThird" => frac(T, 0.0, T, 1.0),
        "rightThird" => frac(2.0 * T, 0.0, T, 1.0),
        "leftTwoThirds" => frac(0.0, 0.0, 2.0 * T, 1.0),
        "centerTwoThirds" => frac(T / 2.0, 0.0, 2.0 * T, 1.0),
        "rightTwoThirds" => frac(T, 0.0, 2.0 * T, 1.0),
        "leftQuarter" => frac(0.0, 0.0, 0.25, 1.0),
        "rightQuarter" => frac(0.75, 0.0, 0.25, 1.0),
        "leftThreeQuarters" => frac(0.0, 0.0, 0.75, 1.0),
        "rightThreeQuarters" => frac(0.25, 0.0, 0.75, 1.0),
        "topLeftSixth" => frac(0.0, 0.0, T, 0.5),
        "topCenterSixth" => frac(T, 0.0, T, 0.5),
        "topRightSixth" => frac(2.0 * T, 0.0, T, 0.5),
        "bottomLeftSixth" => frac(0.0, 0.5, T, 0.5),
        "bottomCenterSixth" => frac(T, 0.5, T, 0.5),
        "bottomRightSixth" => frac(2.0 * T, 0.5, T, 0.5),
        "topFirstEighth" => frac(0.0, 0.0, 0.25, 0.5),
        "topSecondEighth" => frac(0.25, 0.0, 0.25, 0.5),
        "topThirdEighth" => frac(0.5, 0.0, 0.25, 0.5),
        "topFourthEighth" => frac(0.75, 0.0, 0.25, 0.5),
        "bottomFirstEighth" => frac(0.0, 0.5, 0.25, 0.5),
        "bottomSecondEighth" => frac(0.25, 0.5, 0.25, 0.5),
        "bottomThirdEighth" => frac(0.5, 0.5, 0.25, 0.5),
        "bottomFourthEighth" => frac(0.75, 0.5, 0.25, 0.5),
        "maximize" => frac(0.0, 0.0, 1.0, 1.0),
        _ => return None,
    };
    Some(f)
}

/// All named layouts with English titles (for the command palette).
pub const NAMED: &[(&str, &str)] = &[
    ("leftHalf", "Left Half"),
    ("rightHalf", "Right Half"),
    ("topHalf", "Top Half"),
    ("bottomHalf", "Bottom Half"),
    ("centerHalf", "Center Half"),
    ("topLeft", "Top Left Quarter"),
    ("topRight", "Top Right Quarter"),
    ("bottomLeft", "Bottom Left Quarter"),
    ("bottomRight", "Bottom Right Quarter"),
    ("leftThird", "Left Third"),
    ("centerThird", "Center Third"),
    ("rightThird", "Right Third"),
    ("leftTwoThirds", "Left Two Thirds"),
    ("centerTwoThirds", "Center Two Thirds"),
    ("rightTwoThirds", "Right Two Thirds"),
    ("leftQuarter", "Left Fourth"),
    ("rightQuarter", "Right Fourth"),
    ("leftThreeQuarters", "Left Three Fourths"),
    ("rightThreeQuarters", "Right Three Fourths"),
    ("topLeftSixth", "Top Left Sixth"),
    ("topCenterSixth", "Top Center Sixth"),
    ("topRightSixth", "Top Right Sixth"),
    ("bottomLeftSixth", "Bottom Left Sixth"),
    ("bottomCenterSixth", "Bottom Center Sixth"),
    ("bottomRightSixth", "Bottom Right Sixth"),
    ("topFirstEighth", "Top First Eighth"),
    ("topSecondEighth", "Top Second Eighth"),
    ("topThirdEighth", "Top Third Eighth"),
    ("topFourthEighth", "Top Fourth Eighth"),
    ("bottomFirstEighth", "Bottom First Eighth"),
    ("bottomSecondEighth", "Bottom Second Eighth"),
    ("bottomThirdEighth", "Bottom Third Eighth"),
    ("bottomFourthEighth", "Bottom Fourth Eighth"),
];

/// Rectangle-style cycling for halves: 1/2 -> 2/3 -> 1/3.
pub fn cycle_variants(layout: &str) -> Vec<Frac> {
    match layout {
        "leftHalf" => vec![frac(0.0, 0.0, 0.5, 1.0), frac(0.0, 0.0, 2.0 * T, 1.0), frac(0.0, 0.0, T, 1.0)],
        "rightHalf" => vec![frac(0.5, 0.0, 0.5, 1.0), frac(T, 0.0, 2.0 * T, 1.0), frac(2.0 * T, 0.0, T, 1.0)],
        "topHalf" => vec![frac(0.0, 0.0, 1.0, 0.5), frac(0.0, 0.0, 1.0, 2.0 * T), frac(0.0, 0.0, 1.0, T)],
        "bottomHalf" => vec![frac(0.0, 0.5, 1.0, 0.5), frac(0.0, T, 1.0, 2.0 * T), frac(0.0, 2.0 * T, 1.0, T)],
        other => named(other).into_iter().collect(),
    }
}

pub fn grid_frac(cols: u32, rows: u32, x: u32, y: u32, w: u32, h: u32) -> Frac {
    let cols = cols.max(1) as f64;
    let rows = rows.max(1) as f64;
    frac(x as f64 / cols, y as f64 / rows, w.max(1) as f64 / cols, h.max(1) as f64 / rows)
}

pub fn centered(work: Rect, w: i32, h: i32) -> Rect {
    let w = w.min(work.w);
    let h = h.min(work.h);
    Rect {
        x: work.x + (work.w - w) / 2,
        y: work.y + (work.h - h) / 2,
        w,
        h,
    }
}

pub fn zone_rects(layout: &ZoneLayout, work: Rect, gap: i32) -> Vec<Rect> {
    let fr: Vec<Frac> = match layout {
        ZoneLayout::Columns { ratios } => {
            let total: f64 = ratios.iter().sum::<f64>().max(1e-9);
            let mut x = 0.0;
            ratios
                .iter()
                .map(|r| {
                    let f = frac(x, 0.0, r / total, 1.0);
                    x += r / total;
                    f
                })
                .collect()
        }
        ZoneLayout::Rows { ratios } => {
            let total: f64 = ratios.iter().sum::<f64>().max(1e-9);
            let mut y = 0.0;
            ratios
                .iter()
                .map(|r| {
                    let f = frac(0.0, y, 1.0, r / total);
                    y += r / total;
                    f
                })
                .collect()
        }
        ZoneLayout::Grid { cols, rows } => {
            let mut v = vec![];
            for yy in 0..*rows.max(&1) {
                for xx in 0..*cols.max(&1) {
                    v.push(grid_frac(*cols, *rows, xx, yy, 1, 1));
                }
            }
            v
        }
        ZoneLayout::Custom { zones } => zones.iter().map(|z| frac(z.x, z.y, z.w, z.h)).collect(),
    };
    fr.into_iter().map(|f| apply_frac(work, f, gap)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halves_and_gaps() {
        let work = Rect::new(0, 0, 1920, 1040);
        assert_eq!(apply_frac(work, named("leftHalf").unwrap(), 0), Rect::new(0, 0, 960, 1040));
        assert_eq!(
            apply_frac(work, named("bottomRightSixth").unwrap(), 0),
            Rect::new(1280, 520, 640, 520)
        );
        let g = apply_frac(work, named("leftHalf").unwrap(), 10);
        assert_eq!(g, Rect::new(10, 10, 945, 1020));
        let zones = zone_rects(
            &ZoneLayout::Columns {
                ratios: vec![1.0, 2.0, 1.0],
            },
            work,
            0,
        );
        assert_eq!(zones[1], Rect::new(480, 0, 960, 1040));
        for (n, _) in NAMED {
            assert!(named(n).is_some(), "{n}");
        }
    }
}
