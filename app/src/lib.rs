//! Everything that moves on sagniknath.in: scrolling moves the sun, and the sun moves the rest.
mod demos;
mod scene;

use demos::{clock, Road, Rooftop};
use scene::{Frame, Scene};
use std::{cell::RefCell, rc::Rc};
use wasm_bindgen::{prelude::*, JsCast};
use web_sys::{Document, Element, HtmlCanvasElement, HtmlElement, IntersectionObserver, IntersectionObserverEntry, PointerEvent, Window};

fn window() -> Window {
    web_sys::window().unwrap()
}

fn document() -> Document {
    window().document().unwrap()
}

pub(crate) fn all<T: JsCast>(css: &str) -> Vec<T> {
    let list = document().query_selector_all(css).unwrap();
    (0..list.length()).filter_map(|i| list.item(i)?.dyn_into().ok()).collect()
}

pub(crate) fn one<T: JsCast>(css: &str) -> T {
    document().query_selector(css).unwrap().unwrap().dyn_into().ok().unwrap()
}

pub(crate) fn set_text(css: &str, text: &str) {
    let e: Element = one(css);
    if e.text_content().as_deref() != Some(text) {
        e.set_text_content(Some(text));
    }
}

fn matches(query: &str) -> bool {
    window().match_media(query).ok().flatten().is_some_and(|m| m.matches())
}

/// Runs `f` on each event, for as long as the page is open.
fn on<E: JsCast + wasm_bindgen::convert::FromWasmAbi + 'static>(target: &web_sys::EventTarget, event: &str, f: impl FnMut(E) + 'static) {
    let f = Closure::<dyn FnMut(E)>::new(f).into_js_value();
    target.add_event_listener_with_callback(event, f.unchecked_ref()).unwrap();
}

/// A value that glides to its target and arrives without overshoot.
#[derive(Clone, Copy)]
struct Glide {
    at: f64,
    speed: f64,
}

impl Glide {
    fn go(&mut self, to: f64, dt: f64, pace: f64) {
        // critically damped spring, solved exactly, so it looks the same at any frame rate
        let (off, e) = (self.at - to, (-pace * dt).exp());
        let push = (self.speed + pace * off) * dt;
        self.at = to + (off + push) * e;
        self.speed = (self.speed - pace * push) * e;
    }
}

/// What a section asks of the scene: part of the day (0 sunrise, 1 sunset), where the sun stands
/// across the screen, camera tilt, how much to darken, and power on the lines.
type Mood = [f64; 5];

struct Section {
    link: Option<HtmlElement>,
    name: String,
    top: f64,
    mood: Mood,
}

struct Page {
    scene: Option<Scene>,
    sections: Vec<Section>,
    day: f64,
    light: (f64, f64),
    now: [Glide; 5],
    pointer: ([f64; 2], [Glide; 2]),
    still: bool,
    rooftop: Rooftop,
    road: Road,
    last: f64,
    began: f64,
    height: f64,
    measured: (i32, i32),
    accent: String,
    /// Frame times since the last look at the speed.
    pace: Vec<f64>,
    skip: bool,
    current: usize,
}

impl Page {
    /// Section positions change when fonts arrive or the window changes.
    fn measure(&mut self) {
        let root = document().document_element().unwrap();
        let size = (root.scroll_height(), root.client_width());
        if size == self.measured {
            return;
        }
        self.measured = size;
        self.height = window().inner_height().unwrap().as_f64().unwrap();
        let scroll = window().scroll_y().unwrap();
        for (section, e) in self.sections.iter_mut().zip(all::<HtmlElement>("[data-day]")) {
            section.top = e.get_bounding_client_rect().top() + scroll;
        }
    }

    fn hour(&self, part: f64) -> f64 {
        self.light.0 + (self.light.1 - self.light.0) * part
    }

    fn wanted(&self, scroll: f64) -> (Mood, usize) {
        let eye = scroll + self.height * 0.62;
        let last = self.sections.len() - 1;
        let i = self.sections.iter().rposition(|s| s.top <= eye).unwrap_or(0);
        let here = &self.sections[i];
        let mut mood = here.mood;
        if i < last {
            // the day moves with every pixel
            let next = &self.sections[i + 1];
            // the page opens exactly at the first section's hour
            let from = here.top.max(self.height * 0.62);
            let t = ((eye - from) / (next.top - from)).clamp(0.0, 1.0);
            mood[0] += (next.mood[0] - here.mood[0]) * t;
        }
        if i > 0 {
            // the camera settles into a section as it arrives
            let t = ((eye - here.top) / (self.height * 0.5)).clamp(0.0, 1.0);
            let t = t * t * (3.0 - 2.0 * t);
            for k in 1..5 {
                mood[k] = self.sections[i - 1].mood[k] + (here.mood[k] - self.sections[i - 1].mood[k]) * t;
            }
        }
        (mood, i)
    }

    fn frame(&mut self, ms: f64) {
        let dt = ((ms - self.last) / 1000.0).clamp(0.001, 0.1);
        self.measure();
        let scroll = window().scroll_y().unwrap();
        let (mood, current) = self.wanted(scroll);
        let before = self.now;
        // the first sunrise takes its time
        let opening = scroll < self.height * 0.25 && ms - self.began < 6000.0;
        for (glide, to) in self.now.iter_mut().zip(mood) {
            if self.still {
                *glide = Glide { at: to, speed: 0.0 };
            } else {
                glide.go(to, dt, if opening { 1.1 } else { 5.5 });
            }
        }
        for (glide, to) in self.pointer.1.iter_mut().zip(self.pointer.0) {
            glide.go(if self.still { 0.0 } else { to }, dt, 3.0);
        }
        let moving = self.now.iter().zip(&before).any(|(a, b)| (a.at - b.at).abs() > 2e-5) || self.pointer.1.iter().any(|g| g.speed.abs() > 0.004);

        let hour = self.hour(self.now[0].at);
        let sun = sun::position(self.day, hour);
        let ratio = window().device_pixel_ratio();

        // at rest only the clouds drift, and half the frames are enough for that
        self.skip = !moving && !self.skip;
        if !self.skip && !(self.still && !moving && self.last > self.began) {
            self.dress(hour, &sun, current);
            if let Some(scene) = &self.scene {
                let canvas = one::<HtmlElement>("#scene");
                let aspect = canvas.client_width() as f32 / canvas.client_height().max(1) as f32;
                scene.draw(
                    &Frame {
                        sun,
                        yaw: scene::yaw_for(self.bearing(), self.now[1].at as f32, aspect) + self.pointer.1[0].at as f32 * 1.6,
                        // on a tall screen look up while reading, so that the text lies on sky
                        pitch: self.now[2].at as f32 + if aspect < 0.8 { self.now[3].at as f32 * 11.0 } else { 0.0 } - self.pointer.1[1].at as f32 * 0.7,
                        quiet: self.now[3].at as f32,
                        grid: self.now[4].at as f32,
                        time: if self.still { 40.0 } else { (ms / 1000.0) as f32 },
                    },
                    ratio.min(2.0),
                );
            }
        }
        if moving {
            self.watch_speed(ms - self.last);
        }
        if demos::seen("#rooftop", self.height) {
            self.rooftop.frame(if self.still { 9.0 } else { dt }, ratio, &self.accent);
        }
        if demos::seen("#road", self.height) {
            self.road.frame(dt, ratio, &self.accent);
        }
        self.last = ms;
    }

    /// The camera turns from sunrise to sunset; it does not chase a sun that passes overhead.
    fn bearing(&self) -> f32 {
        let part = self.now[0].at.clamp(0.0, 1.0);
        let ends = [self.light.0, self.light.1].map(|h| sun::position(self.day, h).azimuth());
        let real = sun::position(self.day, self.hour(part));
        let even = ends[0] + (ends[1] - ends[0]) * part;
        // low sun: follow it exactly; high sun: turn evenly
        let high = ((real.altitude() - 15.0) / 25.0).clamp(0.0, 1.0);
        (real.azimuth() + (even - real.azimuth()) * high) as f32
    }

    /// Gives the page the colour of the light, and moves the small sun along its curve.
    fn dress(&mut self, hour: f64, sun: &sun::Sun, current: usize) {
        let [r, g, b] = scene::accent(sun.altitude());
        let accent = format!("#{r:02x}{g:02x}{b:02x}");
        if accent != self.accent {
            one::<HtmlElement>("html").style().set_property("--sun", &accent).unwrap();
            self.accent = accent;
        }
        let (x, y) = self.arc(hour);
        one::<Element>("#arc-sun").set_attribute("transform", &format!("translate({x:.1} {y:.1})")).unwrap();
        let light = sun::global(sun);
        // out of the way while there is text to read
        one::<Element>(".arc").class_list().toggle_with_force("small", self.now[3].at > 0.5).unwrap();
        set_text("#arc-time", &clock(hour));
        set_text("#arc-light", &if light > 0.0 { format!("{light:.0} W/m²") } else if hour < 12.0 { "before sunrise".into() } else { "after sunset".into() });
        if current != self.current {
            self.current = current;
            for (i, s) in self.sections.iter().enumerate() {
                if let Some(link) = &s.link {
                    if i == current { link.set_attribute("aria-current", "true").unwrap() } else { link.remove_attribute("aria-current").unwrap() }
                }
            }
            set_text("#arc-name", &self.sections[current].name);
        }
    }

    /// A point of the day curve, in the units of its drawing (240 by 80).
    fn arc(&self, hour: f64) -> (f64, f64) {
        let (from, to) = (self.light.0 - 1.4, self.light.1 + 2.1);
        let x = 10.0 + (hour - from) / (to - from) * 220.0;
        (x, 56.0 - 46.0 * sun::position(self.day, hour).u / sun::position(self.day, (self.light.0 + self.light.1) / 2.0).u)
    }

    fn draw_arc(&self) {
        let (from, to) = (self.light.0 - 1.4, self.light.1 + 2.1);
        let path: String = (0..=60).map(|i| {
            let (x, y) = self.arc(from + (to - from) * i as f64 / 60.0);
            format!("{}{x:.1} {y:.1}", if i == 0 { 'M' } else { 'L' })
        }).collect();
        one::<Element>("#arc-path").set_attribute("d", &path).unwrap();
        for s in &self.sections {
            if let Some(link) = &s.link {
                let (x, y) = self.arc(self.hour(s.mood[0]));
                link.style().set_property("left", &format!("{:.2}%", x / 2.4)).unwrap();
                link.style().set_property("top", &format!("{:.2}%", y / 0.8)).unwrap();
            }
        }
    }

    /// Fewer pixels for a slower graphics card, so that the motion stays smooth.
    fn watch_speed(&mut self, ms: f64) {
        // the first moments belong to loading, not to drawing
        if self.last - self.began < 1500.0 {
            return;
        }
        self.pace.push(ms);
        if self.pace.len() == 45 {
            self.pace.sort_by(f64::total_cmp);
            if let Some(scene) = &mut self.scene {
                if self.pace[22] > 21.0 {
                    scene.scale = (scene.scale * 0.82).max(0.4);
                }
            }
            self.pace.clear();
        }
    }
}

/// Shows things as they come into view.
fn reveal() {
    let seen = Closure::<dyn FnMut(js_sys::Array, IntersectionObserver)>::new(|entries: js_sys::Array, eye: IntersectionObserver| {
        for entry in entries.iter() {
            let entry: IntersectionObserverEntry = entry.unchecked_into();
            if entry.is_intersecting() {
                entry.target().class_list().add_1("in").unwrap();
                eye.unobserve(&entry.target());
            }
        }
    }).into_js_value();
    let options = js_sys::Object::new();
    js_sys::Reflect::set(&options, &"rootMargin".into(), &"0px 0px -12% 0px".into()).unwrap();
    let eye = js_sys::Function::new_with_args("f,o", "return new IntersectionObserver(f,o)").call2(&JsValue::NULL, &seen, &options).unwrap();
    let eye: IntersectionObserver = eye.unchecked_into();
    for e in all::<Element>(".rise,.bus") {
        eye.observe(&e);
    }
}

#[wasm_bindgen(start)]
fn start() {
    let today = js_sys::Date::new_0();
    // the day of the year in India
    let india = js_sys::Date::new(&(today.get_time() + 5.5 * 3_600_000.0).into());
    let first = js_sys::Date::utc(india.get_utc_full_year() as f64, 0.0);
    let day = ((india.get_time() - first) / 86_400_000.0).floor() + 1.0;

    let canvas: HtmlCanvasElement = one("#scene");
    let scene = Scene::new(canvas.clone(), day).map_err(|e| web_sys_log(&e)).ok();
    if scene.is_some() {
        canvas.class_list().add_1("on").unwrap();
    }
    let sections = all::<HtmlElement>("[data-day]").iter().map(|e| {
        let numbers: Vec<f64> = e.get_attribute("data-day").unwrap().split(' ').map(|n| n.parse().unwrap()).collect();
        let link = document().query_selector(&format!(".arc a[href='#{}']", e.id())).unwrap().map(|l| l.unchecked_into());
        Section { link, name: e.get_attribute("data-name").unwrap_or_default(), top: 0.0, mood: numbers.try_into().unwrap() }
    }).collect();
    let still = matches("(prefers-reduced-motion:reduce)");
    let now = window().performance().unwrap().now();
    let mut page = Page {
        scene,
        sections,
        day,
        light: sun::daylight(day),
        now: [Glide { at: 0.0, speed: 0.0 }; 5],
        pointer: ([0.0; 2], [Glide { at: 0.0, speed: 0.0 }; 2]),
        still,
        rooftop: Rooftop::new(day),
        road: Road::new(!still),
        last: now,
        began: now,
        height: 1.0,
        measured: (0, 0),
        accent: String::new(),
        pace: Vec::new(),
        skip: false,
        current: usize::MAX,
    };
    page.measure();
    let scroll = window().scroll_y().unwrap();
    let (mood, _) = page.wanted(scroll);
    page.now = mood.map(|at| Glide { at, speed: 0.0 });
    if scroll < page.height * 0.25 && !still {
        page.now[0].at = -0.05; // before dawn
        page.now[2].at += 5.0;
    }
    page.draw_arc();
    if !still {
        one::<Element>("html").class_list().add_1("live").unwrap();
        reveal();
    }

    let page = Rc::new(RefCell::new(page));
    // a browser may take the graphics card away and give it back; meanwhile the page's own colours show
    let (p, gone) = (page.clone(), canvas.clone());
    on(&canvas, "webglcontextlost", move |e: web_sys::Event| {
        e.prevent_default();
        gone.class_list().remove_1("on").unwrap();
        p.borrow_mut().scene = None;
    });
    let (p, back) = (page.clone(), canvas.clone());
    on(&canvas, "webglcontextrestored", move |_: web_sys::Event| {
        if let Ok(scene) = Scene::new(back.clone(), day) {
            p.borrow_mut().scene = Some(scene);
            back.class_list().add_1("on").unwrap();
        }
    });
    let p = page.clone();
    on(&window(), "pointermove", move |e: PointerEvent| {
        if e.pointer_type() == "mouse" {
            let w = window();
            let part = |at: i32, of: JsValue| at as f64 / of.as_f64().unwrap() * 2.0 - 1.0;
            p.borrow_mut().pointer.0 = [part(e.client_x(), w.inner_width().unwrap()), part(e.client_y(), w.inner_height().unwrap())];
        }
    });
    let p = page.clone();
    on(&window(), "resize", move |_: web_sys::Event| p.borrow_mut().measured = (0, 0));
    let p = page.clone();
    on(&one::<HtmlElement>("#brake"), "click", move |_: web_sys::Event| p.borrow_mut().road.brake());
    let p = page.clone();
    on(&one::<HtmlElement>("#lead"), "input", move |_: web_sys::Event| p.borrow_mut().road.running = true);

    let again: Rc<RefCell<Option<Closure<dyn FnMut(f64)>>>> = Rc::default();
    let next = again.clone();
    *again.borrow_mut() = Some(Closure::new(move |ms: f64| {
        page.borrow_mut().frame(ms);
        window().request_animation_frame(next.borrow().as_ref().unwrap().as_ref().unchecked_ref()).unwrap();
    }));
    window().request_animation_frame(again.borrow().as_ref().unwrap().as_ref().unchecked_ref()).unwrap();
}

fn web_sys_log(e: &JsValue) {
    if let Ok(console) = js_sys::Reflect::get(&js_sys::global(), &"console".into()) {
        if let Ok(warn) = js_sys::Reflect::get(&console, &"warn".into()) {
            let _ = warn.unchecked_into::<js_sys::Function>().call1(&console, e);
        }
    }
}
