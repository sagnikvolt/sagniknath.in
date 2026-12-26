//! The two working project figures: a day on the 2.75 kWp array, and the cruise controller.
use crate::{all, one, set_text};
use std::{collections::VecDeque, f64::consts::PI};
use sun::Cruise;
use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement, HtmlElement, HtmlInputElement};

const FONT: &str = "'Mona Sans',system-ui,sans-serif";

/// Sizes the canvas for the screen and clears it. Gives its size in CSS pixels.
fn sheet(canvas: &HtmlCanvasElement, ratio: f64) -> (CanvasRenderingContext2d, f64, f64) {
    let (w, h) = (canvas.client_width() as f64, canvas.client_height() as f64);
    let (pw, ph) = ((w * ratio) as u32, (h * ratio) as u32);
    if canvas.width() != pw || canvas.height() != ph {
        canvas.set_width(pw);
        canvas.set_height(ph);
    }
    let c: CanvasRenderingContext2d = canvas.get_context("2d").unwrap().unwrap().unchecked_into();
    c.set_transform(ratio, 0.0, 0.0, ratio, 0.0, 0.0).unwrap();
    c.clear_rect(0.0, 0.0, w, h);
    (c, w, h)
}

fn line(c: &CanvasRenderingContext2d, points: impl Iterator<Item = (f64, f64)>) {
    c.begin_path();
    for (x, y) in points {
        c.line_to(x, y);
    }
}

fn text(c: &CanvasRenderingContext2d, s: &str, x: f64, y: f64, align: &str, colour: &str) {
    c.set_font(&format!("500 13px {FONT}"));
    c.set_text_align(align);
    c.set_fill_style_str(colour);
    c.fill_text(s, x, y).unwrap();
}

pub fn clock(hour: f64) -> String {
    let minutes = (hour.rem_euclid(24.0) * 60.0).round() as i32 % 1440;
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

/// The rooftop array: drag through the hours of today's clear-sky day.
pub struct Rooftop {
    canvas: HtmlCanvasElement,
    input: HtmlInputElement,
    day: f64,
    shown: f64,
    drawn: (f64, f64, String),
}

impl Rooftop {
    const KWP: f64 = 2.75;
    /// As in the design study.
    const TILT: f64 = 28.0;

    pub fn new(day: f64) -> Self {
        let input: HtmlInputElement = one("#hour");
        Rooftop { canvas: one("#rooftop"), day, shown: 6.0, input, drawn: (0.0, 0.0, String::new()) }
    }

    fn kw(&self, hour: f64) -> f64 {
        sun::array_kw(Self::KWP, &sun::position(self.day, hour), Self::TILT)
    }

    pub fn frame(&mut self, dt: f64, ratio: f64, accent: &str) {
        let asked = self.input.value_as_number();
        self.shown += (asked - self.shown) * (1.0 - (-dt * 11.0).exp());
        if (asked - self.shown).abs() < 0.002 {
            self.shown = asked;
        }
        let key = (self.shown, self.canvas.client_width() as f64, accent.to_string());
        if key == self.drawn {
            return;
        }
        self.drawn = key;
        let (c, w, h) = sheet(&self.canvas, ratio);
        let (from, to, base, top) = (5.0, 19.0, h - 34.0, 54.0);
        // the thumb of the slider on top is 32 px wide, so its middle travels from 16 to w - 16
        let x = |hour: f64| 16.0 + (hour - from) / (to - from) * (w - 32.0);
        let y = |kw: f64| base - kw / 2.6 * (base - top);
        for hour in [6, 9, 12, 15, 18] {
            let at = x(hour as f64);
            c.set_fill_style_str("rgba(255,255,255,.10)");
            c.fill_rect(at, top - 20.0, 1.0, base - top + 20.0);
            text(&c, &format!("{hour:02}:00"), at, h - 12.0, "center", "rgba(255,255,255,.72)");
        }
        let curve = |a: f64, b: f64| (0..=160).map(move |i| a + (b - a) * i as f64 / 160.0);
        line(&c, curve(from, to).map(|t| (x(t), y(self.kw(t)))));
        c.set_line_width(1.5);
        c.set_stroke_style_str("rgba(255,255,255,.45)");
        c.stroke();
        // energy so far
        line(&c, std::iter::once((x(from), base)).chain(curve(from, self.shown).map(|t| (x(t), y(self.kw(t))))).chain([(x(self.shown), base)]));
        let fill = c.create_linear_gradient(0.0, top, 0.0, base);
        fill.add_color_stop(0.0, &format!("{accent}b0")).unwrap();
        fill.add_color_stop(1.0, &format!("{accent}18")).unwrap();
        c.set_fill_style_canvas_gradient(&fill);
        c.fill();
        line(&c, curve(from, self.shown).map(|t| (x(t), y(self.kw(t)))));
        c.set_line_width(3.0);
        c.set_stroke_style_str(accent);
        c.stroke();
        let (px, py) = (x(self.shown), y(self.kw(self.shown)));
        c.set_fill_style_str("rgba(255,255,255,.35)");
        c.fill_rect(px - 0.5, py, 1.0, base - py);
        for (r, colour) in [(22.0, format!("{accent}22")), (14.0, format!("{accent}44")), (7.5, "#fff".into())] {
            c.begin_path();
            c.arc(px, py, r, 0.0, PI * 2.0).unwrap();
            c.set_fill_style_str(&colour);
            c.fill();
        }
        let so_far: f64 = (0..200).map(|i| self.kw(from + (self.shown - from) * (i as f64 + 0.5) / 200.0)).sum::<f64>() * (self.shown - from) / 200.0;
        let (time, now) = (clock(self.shown), self.kw(self.shown));
        set_text("#rooftop-time", &time);
        set_text("#rooftop-now", &format!("{now:.2} kW"));
        set_text("#rooftop-sum", &format!("{so_far:.1} kWh"));
        self.input.set_attribute("aria-valuetext", &format!("{time}, {now:.2} kilowatts, {so_far:.1} kilowatt hours so far")).unwrap();
    }
}

/// The controller at work on a road.
pub struct Road {
    canvas: HtmlCanvasElement,
    input: HtmlInputElement,
    car: Cruise,
    past: VecDeque<[f64; 3]>,
    travelled: f64,
    left: f64,
    clock: f64,
    braking: f64,
    pub running: bool,
}

impl Road {
    const STEP: f64 = 0.05;
    const KEPT: usize = 600;

    pub fn new(running: bool) -> Self {
        let mut road = Road {
            canvas: one("#road"),
            input: one("#lead"),
            car: Cruise::new(14.0),
            past: VecDeque::new(),
            travelled: 0.0,
            left: 0.0,
            clock: 0.0,
            braking: 0.0,
            running,
        };
        // some history, so that the charts do not start empty
        for i in 0..Self::KEPT {
            road.step(if i < 330 { 14.0 } else { 19.4 });
        }
        road
    }

    pub fn brake(&mut self) {
        self.braking = 4.0;
        self.running = true;
    }

    fn step(&mut self, target: f64) {
        let brake = self.braking > 0.0;
        self.braking -= Self::STEP;
        self.car.step(Self::STEP, if brake { 0.0 } else { target }, brake);
        self.travelled += self.car.speed * Self::STEP;
        self.past.push_back([self.car.lead, self.car.speed, self.car.power()]);
        if self.past.len() > Self::KEPT {
            self.past.pop_front();
        }
    }

    pub fn frame(&mut self, dt: f64, ratio: f64, accent: &str) {
        let target = self.input.value_as_number() / 3.6;
        if self.running {
            self.left += dt.min(0.1);
            while self.left >= Self::STEP {
                self.left -= Self::STEP;
                self.step(target);
            }
        }
        // between two steps the road still moves, or it would judder
        let ahead = self.travelled + self.car.speed * self.left;
        let gap = self.car.gap + (self.car.lead - self.car.speed) * self.left;
        self.clock += dt;

        let (c, w, h) = sheet(&self.canvas, ratio);
        let scale = ((w - 40.0) / 78.0).min(9.0);
        let (lane, own) = (62.0, 16.0 + 4.6 * scale);
        c.set_fill_style_str("rgba(255,255,255,.05)");
        c.fill_rect(0.0, lane - 30.0, w, 60.0);
        c.set_fill_style_str("rgba(255,255,255,.34)");
        let dash = 9.0 * scale;
        let shift = (ahead * scale) % dash;
        for i in 0..(w / dash) as i32 + 2 {
            for y in [lane - 30.0, lane + 29.0] {
                c.fill_rect(i as f64 * dash - shift, y, dash * 0.4, 1.0);
            }
        }
        let front = own + gap * scale;
        let wanted = own + Cruise::wanted(self.car.speed) * scale;
        // the gap the controller wants, and the one it has
        c.set_fill_style_str(&format!("{accent}30"));
        c.fill_rect(own, lane - 7.0, (wanted - own).max(0.0), 14.0);
        c.set_fill_style_str("#fff");
        c.fill_rect(own + 2.0, lane - 0.5, (front - own - 4.0).max(0.0), 1.0);
        let car = |x: f64, colour: &str, stopping: bool| {
            let (long, wide) = (4.6 * scale, 2.0 * scale);
            c.begin_path();
            c.round_rect_with_f64(x - long, lane - wide / 2.0, long, wide, wide * 0.34).unwrap();
            c.set_fill_style_str(colour);
            c.fill();
            c.begin_path();
            c.round_rect_with_f64(x - long * 0.76, lane - wide * 0.37, long * 0.46, wide * 0.74, wide * 0.18).unwrap();
            c.set_fill_style_str("rgba(6,12,30,.72)");
            c.fill();
            if stopping {
                c.set_fill_style_str("#ff5a4a");
                for y in [-0.42, 0.22] {
                    c.fill_rect(x - long - 1.0, lane + wide * y, 3.0, wide * 0.2);
                }
            }
        };
        car(own, accent, self.car.accel < -0.6);
        car(front + 4.6 * scale, "#fff", self.braking > 0.0);

        // speeds, then battery power
        let (top, middle, bottom) = (122.0, 122.0 + (h - 160.0) * 0.52, h - 12.0);
        let x = |i: usize| i as f64 / (Self::KEPT - 1) as f64 * w;
        let speed = |v: f64| middle - v * 3.6 / 110.0 * (middle - top);
        for (column, colour, width) in [(0, "rgba(255,255,255,.85)", 1.5), (1, accent, 2.5)] {
            line(&c, self.past.iter().enumerate().map(|(i, p)| (x(i), speed(p[column]))));
            c.set_stroke_style_str(colour);
            c.set_line_width(width);
            c.stroke();
        }
        let zero = middle + 34.0 + (bottom - middle - 34.0) * 0.58;
        let power = |kw: f64| zero - kw / 50.0 * (bottom - middle - 34.0) * 0.56;
        for limit in [Cruise::DISCHARGE, -Cruise::CHARGE] {
            c.set_fill_style_str("rgba(255,255,255,.4)");
            for i in 0..(w / 8.0) as i32 {
                c.fill_rect(i as f64 * 8.0, power(limit), 4.0, 1.0);
            }
        }
        line(&c, std::iter::once((0.0, zero)).chain(self.past.iter().enumerate().map(|(i, p)| (x(i), power(p[2])))).chain([(w, zero)]));
        c.set_fill_style_str(&format!("{accent}66"));
        c.fill();
        let soft = "rgba(255,255,255,.78)";
        text(&c, "Speed, last 30 seconds", 0.0, top - 8.0, "left", soft);
        text(&c, "Battery power, between its limits", 0.0, middle + 26.0, "left", soft);

        if self.clock > 0.12 {
            self.clock = 0.0;
            set_text("#road-lead", &format!("{:.0} km/h", self.car.lead * 3.6));
            set_text("#road-own", &format!("{:.0} km/h", self.car.speed * 3.6));
            set_text("#road-gap", &format!("{:.0} m", self.car.gap));
            set_text("#road-power", &format!("{:.0} kW", self.car.power()).replace("-0 ", "0 ").replace('-', "\u{2212}"));
        }
    }
}

/// Is this figure on the screen?
pub fn seen(canvas: &str, height: f64) -> bool {
    all::<HtmlElement>(canvas).first().is_some_and(|c| {
        let r = c.get_bounding_client_rect();
        r.bottom() > 0.0 && r.top() < height
    })
}
