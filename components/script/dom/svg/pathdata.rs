/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! SVG path data parsing and serialization for the `getPathData` /
//! `setPathData` structured API. The parser preserves the original command
//! letters (including relative forms and H/V) and expands implicit
//! repetitions, per <https://svgwg.org/specs/paths/>.

/// One parsed path segment: the command letter as written and its values.
#[derive(Clone, Debug)]
pub(crate) struct PathSegment {
    pub(crate) command: char,
    pub(crate) values: Vec<f64>,
}

fn arity(command: char) -> Option<usize> {
    match command {
        'M' | 'm' | 'L' | 'l' | 'T' | 't' => Some(2),
        'H' | 'h' | 'V' | 'v' => Some(1),
        'C' | 'c' => Some(6),
        'S' | 's' | 'Q' | 'q' => Some(4),
        'A' | 'a' => Some(7),
        'Z' | 'z' => Some(0),
        _ => None,
    }
}

fn is_separator(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0c' | ',')
}

struct Scanner<'a> {
    chars: Vec<char>,
    pos: usize,
    _marker: std::marker::PhantomData<&'a ()>,
}

impl<'a> Scanner<'a> {
    fn new(text: &str) -> Scanner<'a> {
        Scanner {
            chars: text.chars().collect(),
            pos: 0,
            _marker: std::marker::PhantomData,
        }
    }

    fn skip_separators(&mut self) {
        while self.pos < self.chars.len() && is_separator(self.chars[self.pos]) {
            self.pos += 1;
        }
    }

    fn at_end(&mut self) -> bool {
        self.skip_separators();
        self.pos >= self.chars.len()
    }

    fn peek_command(&mut self) -> Option<char> {
        self.skip_separators();
        if self.pos < self.chars.len() && self.chars[self.pos].is_ascii_alphabetic() {
            Some(self.chars[self.pos])
        } else {
            None
        }
    }

    /// Read one number per the SVG path grammar. A sign or decimal point can
    /// begin a number with no preceding separator.
    fn read_number(&mut self) -> Option<f64> {
        self.skip_separators();
        let start = self.pos;
        if self.pos < self.chars.len() && matches!(self.chars[self.pos], '+' | '-') {
            self.pos += 1;
        }
        let mut digits_before = 0;
        while self.pos < self.chars.len() && self.chars[self.pos].is_ascii_digit() {
            self.pos += 1;
            digits_before += 1;
        }
        let mut digits_after = 0;
        let mut dot_seen = false;
        if self.pos < self.chars.len() && self.chars[self.pos] == '.' {
            dot_seen = true;
            self.pos += 1;
            while self.pos < self.chars.len() && self.chars[self.pos].is_ascii_digit() {
                self.pos += 1;
                digits_after += 1;
            }
        }
        if digits_before == 0 && digits_after == 0 {
            self.pos = start;
            return None;
        }
        if dot_seen && digits_after == 0 {
            // A trailing decimal point is out of grammar.
            self.pos = start;
            return None;
        }
        if self.pos < self.chars.len() && matches!(self.chars[self.pos], 'e' | 'E') {
            let save = self.pos;
            self.pos += 1;
            if self.pos < self.chars.len() && matches!(self.chars[self.pos], '+' | '-') {
                self.pos += 1;
            }
            let exp_start = self.pos;
            while self.pos < self.chars.len() && self.chars[self.pos].is_ascii_digit() {
                self.pos += 1;
            }
            if self.pos == exp_start {
                self.pos = save;
            }
        }
        let text: String = self.chars[start..self.pos].iter().collect();
        text.parse::<f64>().ok()
    }

    /// Arc flags are a single digit with no separator required.
    fn read_flag(&mut self) -> Option<f64> {
        self.skip_separators();
        if self.pos < self.chars.len() && matches!(self.chars[self.pos], '0' | '1') {
            let value = if self.chars[self.pos] == '1' { 1.0 } else { 0.0 };
            self.pos += 1;
            Some(value)
        } else {
            None
        }
    }
}

/// Parse a `d` attribute string into segments, expanding implicit
/// repetitions. Parsing stops at the first malformed input; the valid prefix
/// is returned along with whether the entire input parsed cleanly.
pub(crate) fn parse_path_data(text: &str) -> (Vec<PathSegment>, bool) {
    let mut scanner = Scanner::new(text);
    let mut segments = Vec::new();
    let mut complete = true;
    let mut command: Option<char> = None;
    // Whether the next implicit moveto pair becomes a lineto.
    let mut moveto_seen_for_current = false;

    loop {
        if scanner.at_end() {
            break;
        }
        if let Some(letter) = scanner.peek_command() {
            if arity(letter).is_none() {
                complete = false;
                break;
            }
            scanner.pos += 1;
            command = Some(letter);
            moveto_seen_for_current = false;
        }
        let Some(mut cmd) = command else {
            // Data without a leading command.
            complete = false;
            break;
        };
        if segments.is_empty() && !matches!(cmd, 'M' | 'm') {
            // A path must begin with a moveto.
            complete = false;
            break;
        }
        let mut count = arity(cmd).unwrap();
        if matches!(cmd, 'M' | 'm') && moveto_seen_for_current {
            cmd = if cmd == 'M' { 'L' } else { 'l' };
            count = 2;
        }
        if count == 0 {
            segments.push(PathSegment {
                command: cmd,
                values: Vec::new(),
            });
            continue;
        }
        let mut values = Vec::with_capacity(count);
        let mut ok = true;
        for i in 0..count {
            let value = if matches!(cmd, 'A' | 'a') && (i == 3 || i == 4) {
                scanner.read_flag()
            } else {
                scanner.read_number()
            };
            match value {
                Some(v) => values.push(v),
                None => {
                    ok = false;
                    break;
                },
            }
        }
        if !ok {
            complete = false;
            break;
        }
        if matches!(cmd, 'M' | 'm') {
            moveto_seen_for_current = true;
        }
        segments.push(PathSegment {
            command: cmd,
            values,
        });
    }
    (segments, complete)
}

fn format_number(value: f64) -> String {
    if value == value.trunc() && value.abs() < 1e15 {
        format!("{}", value as i64)
    } else {
        format!("{}", value)
    }
}

/// Serialize segments back to a `d` attribute string.
pub(crate) fn serialize_path_data(segments: &[PathSegment]) -> String {
    let mut out = String::new();
    for segment in segments {
        if !out.is_empty() {
            out.push(' ');
        }
        if matches!(segment.command, 'Z' | 'z') {
            out.push('Z');
        } else {
            out.push(segment.command);
        }
        for value in &segment.values {
            out.push(' ');
            out.push_str(&format_number(*value));
        }
    }
    out
}

/// Validate one structured segment per the setPathData rules: a single known
/// command letter, exact arity, finite values.
pub(crate) fn validate_segment(command: &str, values: &[f64]) -> Option<PathSegment> {
    let mut chars = command.chars();
    let letter = chars.next()?;
    if chars.next().is_some() {
        return None;
    }
    let count = arity(letter)?;
    if values.len() != count {
        return None;
    }
    if values.iter().any(|v| !v.is_finite()) {
        return None;
    }
    if matches!(letter, 'A' | 'a') && (values[3] != 0.0 && values[3] != 1.0 || values[4] != 0.0 && values[4] != 1.0) {
        return None;
    }
    Some(PathSegment {
        command: letter,
        values: values.to_vec(),
    })
}

/// Current point and subpath start tracking for normalization.
struct Cursor {
    x: f64,
    y: f64,
    start_x: f64,
    start_y: f64,
    // For smooth-curve reflection: the previous control point when the
    // previous segment was a curve of the matching kind.
    prev_cubic_control: Option<(f64, f64)>,
    prev_quadratic_control: Option<(f64, f64)>,
}

impl Cursor {
    fn new() -> Cursor {
        Cursor {
            x: 0.0,
            y: 0.0,
            start_x: 0.0,
            start_y: 0.0,
            prev_cubic_control: None,
            prev_quadratic_control: None,
        }
    }
}

/// Normalize segments to the absolute M/L/C/Z subset per the `normalize`
/// option of getPathData.
pub(crate) fn normalize_segments(segments: &[PathSegment]) -> Vec<PathSegment> {
    let mut out = Vec::new();
    let mut cursor = Cursor::new();
    for segment in segments {
        let cmd = segment.command;
        let v = &segment.values;
        let relative = cmd.is_ascii_lowercase();
        let upper = cmd.to_ascii_uppercase();
        let abs = |x: f64, y: f64| -> (f64, f64) {
            if relative {
                (x + cursor.x, y + cursor.y)
            } else {
                (x, y)
            }
        };
        let prev_cubic = cursor.prev_cubic_control;
        let prev_quadratic = cursor.prev_quadratic_control;
        cursor.prev_cubic_control = None;
        cursor.prev_quadratic_control = None;
        match upper {
            'M' => {
                let (x, y) = abs(v[0], v[1]);
                out.push(PathSegment {
                    command: 'M',
                    values: vec![x, y],
                });
                cursor.x = x;
                cursor.y = y;
                cursor.start_x = x;
                cursor.start_y = y;
            },
            'L' => {
                let (x, y) = abs(v[0], v[1]);
                out.push(PathSegment {
                    command: 'L',
                    values: vec![x, y],
                });
                cursor.x = x;
                cursor.y = y;
            },
            'H' => {
                let x = if relative { v[0] + cursor.x } else { v[0] };
                out.push(PathSegment {
                    command: 'L',
                    values: vec![x, cursor.y],
                });
                cursor.x = x;
            },
            'V' => {
                let y = if relative { v[0] + cursor.y } else { v[0] };
                out.push(PathSegment {
                    command: 'L',
                    values: vec![cursor.x, y],
                });
                cursor.y = y;
            },
            'C' => {
                let (x1, y1) = abs(v[0], v[1]);
                let (x2, y2) = abs(v[2], v[3]);
                let (x, y) = abs(v[4], v[5]);
                out.push(PathSegment {
                    command: 'C',
                    values: vec![x1, y1, x2, y2, x, y],
                });
                cursor.prev_cubic_control = Some((x2, y2));
                cursor.x = x;
                cursor.y = y;
            },
            'S' => {
                let (x2, y2) = abs(v[0], v[1]);
                let (x, y) = abs(v[2], v[3]);
                let (x1, y1) = match prev_cubic {
                    Some((cx, cy)) => (2.0 * cursor.x - cx, 2.0 * cursor.y - cy),
                    None => (cursor.x, cursor.y),
                };
                out.push(PathSegment {
                    command: 'C',
                    values: vec![x1, y1, x2, y2, x, y],
                });
                cursor.prev_cubic_control = Some((x2, y2));
                cursor.x = x;
                cursor.y = y;
            },
            'Q' => {
                let (x1, y1) = abs(v[0], v[1]);
                let (x, y) = abs(v[2], v[3]);
                // Quadratic to cubic elevation.
                let c1 = (
                    cursor.x + 2.0 / 3.0 * (x1 - cursor.x),
                    cursor.y + 2.0 / 3.0 * (y1 - cursor.y),
                );
                let c2 = (x + 2.0 / 3.0 * (x1 - x), y + 2.0 / 3.0 * (y1 - y));
                out.push(PathSegment {
                    command: 'C',
                    values: vec![c1.0, c1.1, c2.0, c2.1, x, y],
                });
                cursor.prev_quadratic_control = Some((x1, y1));
                cursor.x = x;
                cursor.y = y;
            },
            'T' => {
                let (x, y) = abs(v[0], v[1]);
                let (x1, y1) = match prev_quadratic {
                    Some((cx, cy)) => (2.0 * cursor.x - cx, 2.0 * cursor.y - cy),
                    None => (cursor.x, cursor.y),
                };
                let c1 = (
                    cursor.x + 2.0 / 3.0 * (x1 - cursor.x),
                    cursor.y + 2.0 / 3.0 * (y1 - cursor.y),
                );
                let c2 = (x + 2.0 / 3.0 * (x1 - x), y + 2.0 / 3.0 * (y1 - y));
                out.push(PathSegment {
                    command: 'C',
                    values: vec![c1.0, c1.1, c2.0, c2.1, x, y],
                });
                cursor.prev_quadratic_control = Some((x1, y1));
                cursor.x = x;
                cursor.y = y;
            },
            'A' => {
                let (x, y) = abs(v[5], v[6]);
                for cubic in arc_to_cubics(
                    cursor.x, cursor.y, v[0], v[1], v[2], v[3] != 0.0, v[4] != 0.0, x, y,
                ) {
                    out.push(PathSegment {
                        command: 'C',
                        values: cubic,
                    });
                }
                cursor.x = x;
                cursor.y = y;
            },
            'Z' => {
                out.push(PathSegment {
                    command: 'Z',
                    values: Vec::new(),
                });
                cursor.x = cursor.start_x;
                cursor.y = cursor.start_y;
            },
            _ => {},
        }
    }
    out
}

/// Endpoint-parameterization arc to center parameterization, then cubic
/// approximation per the SVG implementation notes.
fn arc_to_cubics(
    x1: f64,
    y1: f64,
    rx: f64,
    ry: f64,
    x_rotation: f64,
    large_arc: bool,
    sweep: bool,
    x2: f64,
    y2: f64,
) -> Vec<Vec<f64>> {
    let mut rx = rx.abs();
    let mut ry = ry.abs();
    if rx == 0.0 || ry == 0.0 {
        return vec![vec![x1, y1, x2, y2, x2, y2]];
    }
    let phi = x_rotation.to_radians();
    let (sin_phi, cos_phi) = phi.sin_cos();
    let dx = (x1 - x2) / 2.0;
    let dy = (y1 - y2) / 2.0;
    let x1p = cos_phi * dx + sin_phi * dy;
    let y1p = -sin_phi * dx + cos_phi * dy;
    let mut lambda = x1p * x1p / (rx * rx) + y1p * y1p / (ry * ry);
    if lambda > 1.0 {
        let scale = lambda.sqrt();
        rx *= scale;
        ry *= scale;
        lambda = 1.0;
    }
    let num = rx * rx * ry * ry - rx * rx * y1p * y1p - ry * ry * x1p * x1p;
    let den = rx * rx * y1p * y1p + ry * ry * x1p * x1p;
    let mut factor = if den == 0.0 { 0.0 } else { (num / den).max(0.0).sqrt() };
    if large_arc == sweep {
        factor = -factor;
    }
    let cxp = factor * rx * y1p / ry;
    let cyp = -factor * ry * x1p / rx;
    let cx = cos_phi * cxp - sin_phi * cyp + (x1 + x2) / 2.0;
    let cy = sin_phi * cxp + cos_phi * cyp + (y1 + y2) / 2.0;

    let angle = |ux: f64, uy: f64, vx: f64, vy: f64| -> f64 {
        let dot = ux * vx + uy * vy;
        let len = (ux * ux + uy * uy).sqrt() * (vx * vx + vy * vy).sqrt();
        let mut a = (dot / len).clamp(-1.0, 1.0).acos();
        if ux * vy - uy * vx < 0.0 {
            a = -a;
        }
        a
    };
    let theta1 = angle(1.0, 0.0, (x1p - cxp) / rx, (y1p - cyp) / ry);
    let mut delta = angle(
        (x1p - cxp) / rx,
        (y1p - cyp) / ry,
        (-x1p - cxp) / rx,
        (-y1p - cyp) / ry,
    );
    use std::f64::consts::PI;
    if !sweep && delta > 0.0 {
        delta -= 2.0 * PI;
    } else if sweep && delta < 0.0 {
        delta += 2.0 * PI;
    }
    let steps = (delta.abs() / (PI / 2.0)).ceil().max(1.0) as usize;
    let step = delta / steps as usize as f64;
    let mut result = Vec::with_capacity(steps);
    let point = |t: f64| -> (f64, f64) {
        (
            cx + rx * cos_phi * t.cos() - ry * sin_phi * t.sin(),
            cy + rx * sin_phi * t.cos() + ry * cos_phi * t.sin(),
        )
    };
    for i in 0..steps {
        let t1 = theta1 + step * i as f64;
        let t2 = t1 + step;
        let alpha = 4.0 / 3.0 * ((t2 - t1) / 4.0).tan();
        let (p1x, p1y) = point(t1);
        let (p2x, p2y) = point(t2);
        let d1 = (-rx * cos_phi * t1.sin() - ry * sin_phi * t1.cos(),
                  -rx * sin_phi * t1.sin() + ry * cos_phi * t1.cos());
        let d2 = (-rx * cos_phi * t2.sin() - ry * sin_phi * t2.cos(),
                  -rx * sin_phi * t2.sin() + ry * cos_phi * t2.cos());
        result.push(vec![
            p1x + alpha * d1.0,
            p1y + alpha * d1.1,
            p2x - alpha * d2.0,
            p2y - alpha * d2.1,
            p2x,
            p2y,
        ]);
    }
    result
}

/// A path evaluated for length queries: per-original-segment polylines in
/// absolute user units.
pub(crate) struct EvaluatedPath {
    pub(crate) total_length: f64,
    /// (original segment index, segment length, flattened polyline including
    /// both endpoints, absolute coordinates)
    pub(crate) pieces: Vec<(usize, f64, Vec<(f64, f64)>)>,
}

fn flatten_cubic(
    p0: (f64, f64),
    p1: (f64, f64),
    p2: (f64, f64),
    p3: (f64, f64),
    steps: usize,
) -> Vec<(f64, f64)> {
    let mut points = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let t = i as f64 / steps as f64;
        let mt = 1.0 - t;
        let x = mt * mt * mt * p0.0 + 3.0 * mt * mt * t * p1.0 + 3.0 * mt * t * t * p2.0 + t * t * t * p3.0;
        let y = mt * mt * mt * p0.1 + 3.0 * mt * mt * t * p1.1 + 3.0 * mt * t * t * p2.1 + t * t * t * p3.1;
        points.push((x, y));
    }
    points
}

fn flatten_quadratic(
    p0: (f64, f64),
    p1: (f64, f64),
    p2: (f64, f64),
    steps: usize,
) -> Vec<(f64, f64)> {
    let mut points = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let t = i as f64 / steps as f64;
        let mt = 1.0 - t;
        let x = mt * mt * p0.0 + 2.0 * mt * t * p1.0 + t * t * p2.0;
        let y = mt * mt * p0.1 + 2.0 * mt * t * p1.1 + t * t * p2.1;
        points.push((x, y));
    }
    points
}

fn polyline_length(points: &[(f64, f64)]) -> f64 {
    points
        .windows(2)
        .map(|w| ((w[1].0 - w[0].0).powi(2) + (w[1].1 - w[0].1).powi(2)).sqrt())
        .sum()
}

const CURVE_STEPS: usize = 64;

/// Evaluate segments for length queries, preserving original segment indices.
pub(crate) fn evaluate_path(segments: &[PathSegment]) -> EvaluatedPath {
    let mut pieces = Vec::new();
    let mut cursor = Cursor::new();
    let mut total = 0.0;
    for (index, segment) in segments.iter().enumerate() {
        let cmd = segment.command;
        let v = &segment.values;
        let relative = cmd.is_ascii_lowercase();
        let upper = cmd.to_ascii_uppercase();
        let abs = |x: f64, y: f64| -> (f64, f64) {
            if relative {
                (x + cursor.x, y + cursor.y)
            } else {
                (x, y)
            }
        };
        let prev_cubic = cursor.prev_cubic_control;
        let prev_quadratic = cursor.prev_quadratic_control;
        cursor.prev_cubic_control = None;
        cursor.prev_quadratic_control = None;
        let start = (cursor.x, cursor.y);
        let mut polyline: Vec<(f64, f64)> = Vec::new();
        match upper {
            'M' => {
                let (x, y) = abs(v[0], v[1]);
                cursor.x = x;
                cursor.y = y;
                cursor.start_x = x;
                cursor.start_y = y;
                pieces.push((index, 0.0, vec![(x, y)]));
                continue;
            },
            'L' => {
                let (x, y) = abs(v[0], v[1]);
                polyline = vec![start, (x, y)];
                cursor.x = x;
                cursor.y = y;
            },
            'H' => {
                let x = if relative { v[0] + cursor.x } else { v[0] };
                polyline = vec![start, (x, cursor.y)];
                cursor.x = x;
            },
            'V' => {
                let y = if relative { v[0] + cursor.y } else { v[0] };
                polyline = vec![start, (cursor.x, y)];
                cursor.y = y;
            },
            'C' => {
                let p1 = abs(v[0], v[1]);
                let p2 = abs(v[2], v[3]);
                let p3 = abs(v[4], v[5]);
                polyline = flatten_cubic(start, p1, p2, p3, CURVE_STEPS);
                cursor.prev_cubic_control = Some(p2);
                cursor.x = p3.0;
                cursor.y = p3.1;
            },
            'S' => {
                let p1 = match prev_cubic {
                    Some((cx, cy)) => (2.0 * cursor.x - cx, 2.0 * cursor.y - cy),
                    None => start,
                };
                let p2 = abs(v[0], v[1]);
                let p3 = abs(v[2], v[3]);
                polyline = flatten_cubic(start, p1, p2, p3, CURVE_STEPS);
                cursor.prev_cubic_control = Some(p2);
                cursor.x = p3.0;
                cursor.y = p3.1;
            },
            'Q' => {
                let p1 = abs(v[0], v[1]);
                let p2 = abs(v[2], v[3]);
                polyline = flatten_quadratic(start, p1, p2, CURVE_STEPS);
                cursor.prev_quadratic_control = Some(p1);
                cursor.x = p2.0;
                cursor.y = p2.1;
            },
            'T' => {
                let p1 = match prev_quadratic {
                    Some((cx, cy)) => (2.0 * cursor.x - cx, 2.0 * cursor.y - cy),
                    None => start,
                };
                let p2 = abs(v[0], v[1]);
                polyline = flatten_quadratic(start, p1, p2, CURVE_STEPS);
                cursor.prev_quadratic_control = Some(p1);
                cursor.x = p2.0;
                cursor.y = p2.1;
            },
            'A' => {
                let end = abs(v[5], v[6]);
                let mut points = vec![start];
                for cubic in arc_to_cubics(
                    cursor.x, cursor.y, v[0], v[1], v[2], v[3] != 0.0, v[4] != 0.0, end.0, end.1,
                ) {
                    let flat = flatten_cubic(
                        *points.last().unwrap(),
                        (cubic[0], cubic[1]),
                        (cubic[2], cubic[3]),
                        (cubic[4], cubic[5]),
                        CURVE_STEPS / 4 + 1,
                    );
                    points.extend(flat.into_iter().skip(1));
                }
                polyline = points;
                cursor.x = end.0;
                cursor.y = end.1;
            },
            'Z' => {
                polyline = vec![start, (cursor.start_x, cursor.start_y)];
                cursor.x = cursor.start_x;
                cursor.y = cursor.start_y;
            },
            _ => {},
        }
        let length = polyline_length(&polyline);
        total += length;
        pieces.push((index, length, polyline));
    }
    EvaluatedPath {
        total_length: total,
        pieces,
    }
}

/// Point at distance along the evaluated path; distance clamped to [0, total].
pub(crate) fn point_at_length(evaluated: &EvaluatedPath, distance: f64) -> (f64, f64) {
    let d = distance.clamp(0.0, evaluated.total_length);
    let mut walked = 0.0;
    let mut last_point = (0.0, 0.0);
    for (_, length, polyline) in &evaluated.pieces {
        if let Some(first) = polyline.first() {
            last_point = *first;
        }
        if *length == 0.0 {
            continue;
        }
        if walked + length >= d {
            // Within this piece: walk its polyline.
            let mut remaining = d - walked;
            for w in polyline.windows(2) {
                let seg_len = ((w[1].0 - w[0].0).powi(2) + (w[1].1 - w[0].1).powi(2)).sqrt();
                if seg_len == 0.0 {
                    continue;
                }
                if remaining <= seg_len {
                    let t = remaining / seg_len;
                    return (w[0].0 + t * (w[1].0 - w[0].0), w[0].1 + t * (w[1].1 - w[0].1));
                }
                remaining -= seg_len;
            }
            if let Some(last) = polyline.last() {
                return *last;
            }
        }
        walked += length;
        if let Some(last) = polyline.last() {
            last_point = *last;
        }
    }
    last_point
}

/// Original index of the segment containing the point at distance.
/// Distance 0 yields the first segment; an exact boundary yields the segment
/// ending there; beyond-total clamps to the final segment.
pub(crate) fn segment_index_at_length(evaluated: &EvaluatedPath, distance: f64) -> Option<usize> {
    if evaluated.pieces.is_empty() {
        return None;
    }
    let d = distance.clamp(0.0, evaluated.total_length);
    if d == 0.0 {
        return Some(evaluated.pieces[0].0);
    }
    let mut walked = 0.0;
    let mut last_index = evaluated.pieces[0].0;
    for (index, length, _) in &evaluated.pieces {
        if *length == 0.0 {
            continue;
        }
        if walked + length >= d {
            return Some(*index);
        }
        walked += length;
        last_index = *index;
    }
    Some(last_index)
}
