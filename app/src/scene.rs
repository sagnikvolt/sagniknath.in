//! The solar farm behind the page, drawn with WebGL 2.
use std::f32::consts::PI;
use sun::Sun;
use wasm_bindgen::{prelude::*, JsCast};
use web_sys::{HtmlCanvasElement, WebGl2RenderingContext as Gl, WebGlProgram, WebGlUniformLocation, WebGlVertexArrayObject};

type V3 = [f32; 3];

/// Metres: distance between rows, width of a table, its length, the height of its axis.
const PITCH: f32 = 9.0;
const WIDTH: f32 = 4.4;
const LENGTH: f32 = 33.0;
const HEIGHT: f32 = 2.3;
const EYE: V3 = [4.5, 7.0, 0.0];

/// What the camera and the day are doing in one frame.
#[derive(Clone, Copy)]
pub struct Frame {
    pub sun: Sun,
    /// Camera direction, degrees from north, and tilt above the horizon.
    pub yaw: f32,
    pub pitch: f32,
    /// 0 shows the scene in full, 1 darkens it for reading.
    pub quiet: f32,
    /// How strongly the lines carry their pulses.
    pub grid: f32,
    pub time: f32,
}

struct Pass {
    program: WebGlProgram,
    uniforms: Vec<(&'static str, Option<WebGlUniformLocation>)>,
}

impl Pass {
    fn at(&self, name: &str) -> Option<&WebGlUniformLocation> {
        self.uniforms.iter().find(|u| u.0 == name).and_then(|u| u.1.as_ref())
    }
}

pub struct Scene {
    gl: Gl,
    canvas: HtmlCanvasElement,
    sky: Pass,
    stars: Pass,
    ground: Pass,
    panels: Pass,
    beams: Pass,
    empty: WebGlVertexArrayObject,
    star_mesh: (WebGlVertexArrayObject, i32),
    panel_mesh: (WebGlVertexArrayObject, i32),
    beam_mesh: (WebGlVertexArrayObject, i32),
    pub scale: f64,
}

const UNIFORMS: [&str; 17] = [
    "uSun", "uZen", "uHor", "uGlow", "uBeam", "uEye", "uNight", "uTime", "uQuiet", "uHaze", "uView", "uRight", "uUp",
    "uFront", "uTilt", "uPixel", "uGrid",
];

const SKY_V: &str = "uniform vec3 uRight,uUp,uFront; out vec3 vDir;
void main(){ vec2 p=vec2(gl_VertexID==1?3.:-1., gl_VertexID==2?3.:-1.); vDir=uFront+uRight*p.x+uUp*p.y; gl_Position=vec4(p,1.,1.); }";

const SKY_F: &str = "in vec3 vDir; out vec4 o;
void main(){
  vec3 d=normalize(vDir), c=sky(d);
  float y=max(d.y,0.);
  // high, thin cloud, stretched by the wind
  vec2 q=d.xz/(y+.16);
  float wisps=fbm(vec2(q.x*.55+q.y*.2,q.y*1.5-q.x*.35)+vec2(uTime*.006,uTime*.002)+fbm(q*.8)*.9);
  float cloud=smoothstep(.46,.88,wisps)*smoothstep(.02,.22,y)*(1.-uNight*.8);
  float m=max(dot(d,uSun),0.);
  vec3 lit=mix(uHor*1.15,uGlow,.55*exp(-y*2.))+uBeam*(.10+.5*pow(m,10.));
  c=mix(c,lit,cloud*.55);
  // the sun itself
  c=mix(c,mix(vec3(1.),uBeam/max(uBeam.r,.01),.42)*1.3,smoothstep(.99972,.99984,dot(d,uSun))*step(.01,uBeam.r));
  // a line of trees, and at night the lights of a town
  float az=atan(d.x,-d.z);
  float trees=.004+.011*fbm(vec2(az*38.,1.))+.006*noise(vec2(az*160.,4.));
  float edge=fwidth(d.y)+1e-5;
  vec3 wood=mix(uHor*.16+uZen*.10,sky(normalize(vec3(d.x,.02,d.z))),.34);
  c=mix(c,wood,1.-smoothstep(trees-edge,trees+edge,d.y));
  float cell=az*150., id=floor(cell), on=step(.42,hash(vec2(id,3.)));
  float town=smoothstep(.12,.95,noise(vec2(az*3.1,9.)));
  vec2 at=vec2((fract(cell)-.2-.6*hash(vec2(id,5.)))/150., d.y-.002-.009*hash(vec2(id,8.)));
  float lamp=exp(-dot(at,at)*9e5)+.10*exp(-dot(at,at)*5e4);
  c+=mix(vec3(1.,.62,.28),vec3(.8,.9,1.),step(.75,hash(vec2(id,2.))))*lamp*on*town*uNight*(.8+.2*sin(uTime*.7+id));
  c+=vec3(.55,.28,.12)*.16*town*exp(-y*26.)*uNight;
  o=finish(c,1.);
}";

const STARS_V: &str = "layout(location=0) in vec3 aDir; layout(location=1) in vec2 aStar;
uniform mat4 uView; out float vGlow;
void main(){ gl_Position=(uView*vec4(uEye+aDir*900.,1.)).xyww; gl_PointSize=aStar.x*uHaze;
  vGlow=(.72+.28*sin(uTime*(.6+aStar.y)+aStar.y*40.))*smoothstep(.03,.22,aDir.y)*uNight; }";
const STARS_F: &str = "in float vGlow; out vec4 o;
void main(){ vec2 p=gl_PointCoord*2.-1.; float a=exp(-dot(p,p)*4.)*vGlow*mix(1.,.45,uQuiet); o=vec4(vec3(.86,.92,1.)*a,a); }";

const GROUND_V: &str = "uniform mat4 uView; out vec3 vAt;
void main(){ vec2 p=vec2(gl_VertexID%2, gl_VertexID/2)*2.-1.; vAt=vec3(p.x*2600.,0.,p.y*2600.)+vec3(uEye.x,0.,uEye.z); gl_Position=uView*vec4(vAt,1.); }";
const GROUND_F: &str = "in vec3 vAt; out vec4 o; uniform float uTilt;
void main(){
  float far=length(vAt-uEye);
  float grain=mix(noise(vAt.xz*7.),.5,smoothstep(15.,70.,far))*.5+noise(vAt.xz*.35)*.5;
  vec3 soil=mix(vec3(.050,.075,.026),vec3(.17,.155,.075),grain*.75+.25*noise(vAt.xz*.03));
  // the shadow of the rows
  float lit=1.;
  if(uSun.y>.01){
    float slope=uSun.x/uSun.y, x=vAt.x+HEIGHT*slope;
    float off=abs(x-PITCH*round(x/PITCH)), wide=.5*WIDTH*abs(cos(uTilt)+sin(uTilt)*slope);
    float soft=.12+fwidth(vAt.x)*1.5;
    lit=smoothstep(-soft,soft,off-wide);
    lit=mix(lit,1.-clamp(2.*wide/PITCH,0.,1.),smoothstep(1.5,5.,soft));
    lit=mix(1.,lit,smoothstep(330.,250.,abs(vAt.z-uEye.z))*smoothstep(400.,300.,abs(vAt.x-uEye.x)));
  }
  vec3 c=soil*(uHor*.42+uZen*.35+uBeam*1.5*max(uSun.y,0.)*lit);
  o=finish(air(c,vAt),1.);
}";

const PANELS_V: &str = "layout(location=0) in vec3 aAt; layout(location=1) in vec3 aNormal; layout(location=2) in vec3 aTable;
uniform mat4 uView; uniform float uTilt; out vec3 vAt,vNormal,vLocal; flat out float vSeed; flat out float vFace;
void main(){
  float c=cos(uTilt), s=sin(uTilt);
  mat3 turn=mat3(c,-s,0., s,c,0., 0.,0.,1.);
  vLocal=aAt*vec3(WIDTH,.07,LENGTH);
  vAt=turn*vLocal+vec3(aTable.x,HEIGHT,aTable.y);
  vNormal=turn*aNormal; vSeed=aTable.z; vFace=aNormal.y;
  gl_Position=uView*vec4(vAt,1.);
}";
const PANELS_F: &str = "in vec3 vAt,vNormal,vLocal; flat in float vSeed; flat in float vFace; out vec4 o;
float lines(vec2 u,float w){
  vec2 f=.5-abs(fract(u)-.5), e=fwidth(u);
  vec2 a=mix(1.-smoothstep(vec2(w),w+e*1.4,f),vec2(2.*w),clamp(e*2.2-.2,0.,1.));
  return max(a.x,a.y);
}
void main(){
  vec3 n=normalize(vNormal), v=normalize(uEye-vAt);
  vec3 soft=uHor*.5+uZen*.4;
  vec3 c;
  if(vFace>.5){
    vec2 module=vec2(vLocal.x/2.2,(vLocal.z+16.5)/1.1);
    vec2 id=floor(module)+vSeed*57.;
    vec3 m=normalize(n+(vec3(hash(id),0.,hash(id+9.))-.5)*.011);
    float frame=lines(module,.016), cells=lines(vec2(module.x*12.,module.y*6.),.035);
    vec3 glass=mix(vec3(.006,.013,.040),vec3(.010,.022,.062),hash(id+3.));
    glass=mix(glass,vec3(.10,.13,.18),cells*.55);
    glass=mix(glass,vec3(.42,.45,.50),frame*.8);
    c=glass*(soft*1.6+uBeam*2.*max(dot(m,uSun),0.));
    vec3 r=reflect(-v,m); r.y=abs(r.y);
    float shine=.045+.955*pow(1.-max(dot(m,v),0.),5.);
    c+=(sky(r)+uBeam*pow(max(dot(r,uSun),0.),2200.)*14.)*shine*(1.-frame*.6);
  } else if(vFace<-.5){
    float frame=lines(vec2(vLocal.x/2.2,(vLocal.z+16.5)/1.1),.02);
    c=mix(vec3(.20,.21,.23),vec3(.34),frame)*(soft*.55+uBeam*.16*max(uSun.y,0.));
  } else c=vec3(.34,.36,.40)*(soft+uBeam*max(dot(n,uSun),0.));
  o=finish(air(c,vAt),1.);
}";

/* posts, towers and wires: ribbons that face the eye and never get thinner than a pixel */
const BEAMS_V: &str = "layout(location=0) in vec3 aFrom; layout(location=1) in vec3 aTo; layout(location=2) in vec3 aBeam;
uniform mat4 uView; uniform float uPixel,uGrid; out vec3 vAt; out float vFade,vAcross,vAlong;
void main(){
  float along=float(gl_VertexID/2), across=float(gl_VertexID%2)*2.-1.;
  vec3 p=mix(aFrom,aTo,along), v=p-uEye;
  float px=length(v)*uPixel, real=aBeam.x, wide=max(real,px*1.15);
  if(uGrid>=0.) wide=aBeam.y<0.?0.:max(.55,px*7.);
  vFade=clamp(real/wide,.0,1.); vAcross=across; vAlong=mix(aBeam.y,aBeam.z,along);
  vAt=p+normalize(cross(aTo-aFrom,v))*across*wide*.5;
  gl_Position=uView*vec4(vAt,1.);
}";
const BEAMS_F: &str = "in vec3 vAt; in float vFade,vAcross,vAlong; out vec4 o; uniform float uGrid;
void main(){
  if(uGrid<0.){
    vec3 c=vec3(.16,.17,.19)*(uHor*.7+uZen*.4+uBeam*.35*max(uSun.y+.1,0.));
    o=finish(air(c,vAt),1.); o.a=pow(vFade,.7); o.rgb*=o.a; return;
  }
  float f=fract(vAlong-uTime*.16);
  float pulse=(pow(f,26.)+.05*pow(f,4.))*smoothstep(1.,.965,f)+.02;
  float far=exp(-length(vAt-uEye)*.0011);
  float glow=exp(-vAcross*vAcross*9.)+.0;
  vec3 c=mix(vec3(.35,.65,1.),vec3(1.,.93,.78),smoothstep(.1,.9,pow(f,26.)));
  o=vec4(c*pulse*glow*1.7*uGrid*far*mix(1.,.6,uQuiet),0.);
}";

fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn mix(a: V3, b: V3, t: f32) -> V3 {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

fn times(a: V3, k: f32) -> V3 {
    a.map(|x| x * k)
}

/// A level direction from a compass bearing in degrees.
fn heading(bearing: f32) -> V3 {
    let (s, c) = bearing.to_radians().sin_cos();
    [s, 0.0, -c]
}

fn random(seed: &mut u32) -> f32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 17;
    *seed ^= *seed << 5;
    (*seed >> 8) as f32 / (1 << 24) as f32
}

fn linear(hex: u32) -> V3 {
    [16, 8, 0].map(|s| ((hex >> s & 255) as f32 / 255.0).powf(2.2))
}

/// Sun height, then colours: overhead, horizon, glow around the sun, sunlight and its strength.
const DAY: [(f32, u32, u32, u32, u32, f32); 8] = [
    (-14.0, 0x040714, 0x0c1530, 0x101a38, 0x000000, 0.0),
    (-6.0, 0x0a1233, 0x26284f, 0x74405a, 0x000000, 0.0),
    (-1.5, 0x10245a, 0x543f70, 0xe2683a, 0xff7a3a, 0.5),
    (3.5, 0x123072, 0x7c5a80, 0xff8f3e, 0xff9444, 1.0),
    (10.0, 0x154790, 0x9a95b4, 0xffc682, 0xffbe74, 1.1),
    (20.0, 0x124a98, 0x87add2, 0xdbe3e6, 0xffe6bd, 1.0),
    (45.0, 0x0e4594, 0x76a9da, 0xb9d6ec, 0xfff2dc, 1.0),
    (90.0, 0x0d4392, 0x74a8da, 0xa9cdea, 0xfff6e6, 1.0),
];

fn colours(altitude: f32) -> [V3; 4] {
    let a = altitude.clamp(DAY[0].0, 90.0);
    let i = DAY.windows(2).position(|w| a <= w[1].0).unwrap_or(DAY.len() - 2);
    let (p, q) = (DAY[i], DAY[i + 1]);
    let t = (a - p.0) / (q.0 - p.0);
    let beam = mix(times(linear(p.4), p.5), times(linear(q.4), q.5), t);
    [mix(linear(p.1), linear(q.1), t), mix(linear(p.2), linear(q.2), t), mix(linear(p.3), linear(q.3), t), beam]
}

/// The accent colour the page takes from the sky.
pub fn accent(altitude: f64) -> [u8; 3] {
    const KEYS: [(f32, u32); 5] = [(-8.0, 0xa9c8ff), (-2.0, 0xffb08a), (3.0, 0xffb45e), (14.0, 0xffd27a), (30.0, 0xffe39a)];
    let a = (altitude as f32).clamp(-8.0, 30.0);
    let i = KEYS.windows(2).position(|w| a <= w[1].0).unwrap_or(3);
    let t = (a - KEYS[i].0) / (KEYS[i + 1].0 - KEYS[i].0);
    let part = |hex: u32, s: u32| (hex >> s & 255) as f32;
    [16, 8, 0].map(|s| (part(KEYS[i].1, s) + (part(KEYS[i + 1].1, s) - part(KEYS[i].1, s)) * t) as u8)
}

/// A lattice tower at `at`, its arms along `side`; gives back where its seven wires hang.
fn tower(beams: &mut Vec<f32>, at: V3, side: V3) -> [V3; 7] {
    let ahead = [-side[2], 0.0, side[0]];
    let point = |s: f32, y: f32, a: f32| [at[0] + side[0] * s + ahead[0] * a, y, at[2] + side[2] * s + ahead[2] * a];
    let mut beam = |a: V3, b: V3, w: f32| {
        beams.extend(a);
        beams.extend(b);
        beams.extend([w, -1.0, -1.0]);
    };
    let levels = [(0.0, 4.2), (9.0, 3.1), (17.0, 2.2), (24.0, 1.4), (30.0, 1.0), (36.0, 0.9), (42.0, 0.8), (47.0, 0.05)];
    for pair in levels.windows(2) {
        let ((y0, r0), (y1, r1)) = (pair[0], pair[1]);
        let corners = [(1.0, 1.0), (1.0, -1.0), (-1.0, -1.0), (-1.0, 1.0)];
        for i in 0..4 {
            let ((s, a), (t, b)) = (corners[i], corners[(i + 1) % 4]);
            beam(point(s * r0, y0, a * r0), point(s * r1, y1, a * r1), 0.26);
            beam(point(s * r0, y0, a * r0), point(t * r1, y1, b * r1), 0.13);
            beam(point(t * r0, y0, b * r0), point(s * r1, y1, a * r1), 0.13);
        }
    }
    let mut hang = [point(0.0, 47.0, 0.0); 7];
    for (i, (y, reach)) in [(30.0, 8.0), (36.0, 6.6), (42.0, 5.4)].into_iter().enumerate() {
        for (j, s) in [1.0f32, -1.0].into_iter().enumerate() {
            for a in [0.9, -0.9] {
                beam(point(s * 0.9, y, a), point(s * reach, y + 0.3, 0.0), 0.18);
                beam(point(s * 0.9, y + 2.0, a), point(s * reach, y + 0.3, 0.0), 0.12);
            }
            hang[i * 2 + j] = point(s * reach, y - 2.6, 0.0);
            beam(point(s * reach, y + 0.3, 0.0), hang[i * 2 + j], 0.2);
        }
    }
    hang
}

/// Towers from `start` every `span` metres along `bearing`, with wires hanging between them.
fn power_line(beams: &mut Vec<f32>, start: V3, bearing: f32, span: f32, count: usize) {
    let (go, side) = (heading(bearing), heading(bearing + 90.0));
    let mut last: Option<[V3; 7]> = None;
    for i in 0..count {
        let far = span * i as f32;
        let hang = tower(beams, [start[0] + go[0] * far, 0.0, start[2] + go[2] * far], side);
        if let Some(from) = last {
            for wire in 0..7 {
                const PARTS: usize = 22;
                // a catenary, scaled to its sag at mid-span
                let shape = |t: f32| ((2.0 * t - 1.0).cosh() - 1f32.cosh()) / (1f32.cosh() - 1.0);
                let at = |k: usize| {
                    let t = k as f32 / PARTS as f32;
                    let mut p = mix(from[wire], hang[wire], t);
                    p[1] += shape(t) * if wire == 6 { 4.0 } else { 7.5 };
                    p
                };
                for k in 0..PARTS {
                    let along = |k: usize| (i as f32 - 1.0 + k as f32 / PARTS as f32) * 0.5 + wire as f32 * 0.37 + 1.0;
                    beams.extend(at(k));
                    beams.extend(at(k + 1));
                    beams.extend([0.05, along(k), along(k + 1)]);
                }
            }
        }
        last = Some(hang);
    }
}

/// The night sky. Look long enough and some of the stars spell something.
fn stars(bearing: f32) -> Vec<f32> {
    const HIDDEN: [&[(f32, f32)]; 6] = [
        &[(3.0, 6.0), (1.0, 6.2), (0.0, 4.8), (1.5, 3.3), (3.0, 2.0), (2.0, 0.2), (0.0, 0.4)],
        &[(0.0, 0.0), (0.8, 3.0), (1.6, 6.2), (2.4, 3.1), (3.2, 0.0)],
        &[(3.0, 5.6), (1.2, 6.2), (0.0, 3.4), (1.0, 0.2), (3.1, 0.6), (3.0, 2.8), (1.9, 2.8)],
        &[(0.0, 0.0), (0.1, 3.0), (0.0, 6.0), (1.6, 3.1), (3.1, 0.0), (3.0, 3.0), (3.2, 6.1)],
        &[(0.4, 0.0), (0.5, 3.1), (0.4, 6.0)],
        &[(0.0, 0.0), (0.1, 3.0), (0.0, 6.1), (1.5, 4.5), (3.0, 6.0), (1.6, 1.6), (3.1, 0.0)],
    ];
    let mut out = Vec::new();
    let mut put = |az: f32, up: f32, size: f32, phase: f32| {
        let h = heading(az);
        let (s, c) = up.to_radians().sin_cos();
        out.extend([h[0] * c, s, h[2] * c, size, phase]);
    };
    let mut seed = 20270u32;
    for _ in 0..1900 {
        let (az, up) = (random(&mut seed) * 360.0, random(&mut seed).asin().to_degrees());
        let bright = random(&mut seed).powi(5);
        put(az, up, 2.6 + bright * 6.0, random(&mut seed));
    }
    let mut x = 0.0;
    for letter in HIDDEN {
        for (dx, dy) in letter {
            put(bearing + (x + dx * 0.62) * 1.55, 16.0 + dy * 0.98 + x * 0.16, 3.2 + random(&mut seed) * 2.6, random(&mut seed));
        }
        x += if letter.len() == 3 { 2.0 } else { 3.6 };
    }
    out
}

impl Scene {
    pub fn new(canvas: HtmlCanvasElement, day: f64) -> Result<Scene, JsValue> {
        let options = js_sys::Object::new();
        for (key, value) in [("alpha", false.into()), ("antialias", true.into()), ("powerPreference", "high-performance".into())] {
            js_sys::Reflect::set(&options, &key.into(), &value)?;
        }
        let gl: Gl = canvas.get_context_with_context_options("webgl2", &options)?.ok_or("no WebGL 2")?.dyn_into()?;
        let pass = |vertex: &str, fragment: &str| -> Result<Pass, JsValue> {
            let program = gl.create_program().ok_or("program")?;
            let head = format!(
                "#version 300 es\nprecision highp float;\n#define PITCH {PITCH:.1}\n#define WIDTH {WIDTH:.1}\n#define LENGTH {LENGTH:.1}\n#define HEIGHT {HEIGHT:.1}\n"
            );
            // gl_FragCoord does not exist in a vertex shader
            let common = include_str!("common.glsl");
            for (kind, text) in [(Gl::VERTEX_SHADER, vertex), (Gl::FRAGMENT_SHADER, fragment)] {
                let shared = if kind == Gl::VERTEX_SHADER { common.split("\n\n").next().unwrap() } else { common };
                let shader = gl.create_shader(kind).ok_or("shader")?;
                gl.shader_source(&shader, &format!("{head}{shared}\n{text}"));
                gl.compile_shader(&shader);
                if !gl.get_shader_parameter(&shader, Gl::COMPILE_STATUS).is_truthy() {
                    return Err(gl.get_shader_info_log(&shader).unwrap_or_default().into());
                }
                gl.attach_shader(&program, &shader);
            }
            gl.link_program(&program);
            if !gl.get_program_parameter(&program, Gl::LINK_STATUS).is_truthy() {
                return Err(gl.get_program_info_log(&program).unwrap_or_default().into());
            }
            let uniforms = UNIFORMS.iter().map(|n| (*n, gl.get_uniform_location(&program, n))).collect();
            Ok(Pass { program, uniforms })
        };
        // buffers of (data, sizes of its attributes, 1 if per instance)
        let mesh = |parts: &[(&[f32], &[i32], u32)]| -> Result<WebGlVertexArrayObject, JsValue> {
            let vao = gl.create_vertex_array().ok_or("vertex array")?;
            gl.bind_vertex_array(Some(&vao));
            let mut slot = 0;
            for (data, sizes, each) in parts {
                gl.bind_buffer(Gl::ARRAY_BUFFER, Some(&gl.create_buffer().ok_or("buffer")?));
                gl.buffer_data_with_array_buffer_view(Gl::ARRAY_BUFFER, &js_sys::Float32Array::from(*data), Gl::STATIC_DRAW);
                let stride = sizes.iter().sum::<i32>() * 4;
                let mut offset = 0;
                for size in *sizes {
                    gl.enable_vertex_attrib_array(slot);
                    gl.vertex_attrib_pointer_with_i32(slot, *size, Gl::FLOAT, false, stride, offset);
                    gl.vertex_attrib_divisor(slot, *each);
                    offset += size * 4;
                    slot += 1;
                }
            }
            Ok(vao)
        };

        let mut cube = Vec::new();
        for axis in 0..3 {
            for sign in [-0.5f32, 0.5] {
                for (a, b) in [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)] {
                    let (mut p, mut n) = ([0f32; 3], [0f32; 3]);
                    (p[axis], p[(axis + 1) % 3], p[(axis + 2) % 3]) = (sign, a, b);
                    n[axis] = sign * 2.0;
                    cube.extend(p);
                    cube.extend(n);
                }
            }
        }
        let mut seed = 77u32;
        let (mut tables, mut beams) = (Vec::new(), Vec::new());
        for row in -42..=42i32 {
            for part in -9..=9i32 {
                let (x, z) = (row as f32 * PITCH, part as f32 * (LENGTH + 1.4));
                tables.extend([x, z, random(&mut seed)]);
                if row.abs() < 15 && part.abs() < 5 {
                    for k in -2..=2 {
                        let z = z + k as f32 * 7.4;
                        beams.extend([x, 0.0, z, x, HEIGHT, z, 0.17, -1.0, -1.0]);
                    }
                }
            }
        }
        let (rise, set) = sun::daylight(day);
        let bearing = |hour: f64| sun::position(day, hour).azimuth() as f32;
        // one line crosses in front of the sunrise, the other leaves towards the sunset
        let (dawn, dusk) = (heading(bearing(rise)), bearing(set));
        let across = heading(bearing(rise) + 74.0);
        power_line(&mut beams, [0, 1, 2].map(|i| dawn[i] * 520.0 - across[i] * 860.0), bearing(rise) + 74.0, 215.0, 9);
        let right = heading(dusk + 90.0);
        let behind = heading(dusk);
        power_line(&mut beams, [0, 1, 2].map(|i| right[i] * 62.0 + behind[i] * 40.0), dusk - 7.0, 170.0, 11);
        let night = stars(dusk - 3.0);

        Ok(Scene {
            sky: pass(SKY_V, SKY_F)?,
            stars: pass(STARS_V, STARS_F)?,
            ground: pass(GROUND_V, GROUND_F)?,
            panels: pass(PANELS_V, PANELS_F)?,
            beams: pass(BEAMS_V, BEAMS_F)?,
            empty: gl.create_vertex_array().ok_or("vertex array")?,
            star_mesh: (mesh(&[(&night, &[3, 2], 0)])?, night.len() as i32 / 5),
            panel_mesh: (mesh(&[(&cube, &[3, 3], 0), (&tables, &[3], 1)])?, tables.len() as i32 / 3),
            beam_mesh: (mesh(&[(&beams, &[3, 3, 3], 1)])?, beams.len() as i32 / 9),
            gl,
            canvas,
            scale: 1.0,
        })
    }

    pub fn draw(&self, f: &Frame, ratio: f64) {
        let gl = &self.gl;
        let size = |css: i32| ((css as f64 * ratio * self.scale) as u32).max(1);
        let (w, h) = (size(self.canvas.client_width()), size(self.canvas.client_height()));
        if self.canvas.width() != w || self.canvas.height() != h {
            self.canvas.set_width(w);
            self.canvas.set_height(h);
        }
        gl.viewport(0, 0, w as i32, h as i32);

        let aspect = w as f32 / h as f32;
        let half = (if aspect < 0.8 { 31f32 } else { 24.0 }).to_radians().tan();
        let (sp, cp) = f.pitch.to_radians().sin_cos();
        let level = heading(f.yaw);
        let front = [level[0] * cp, sp, level[2] * cp];
        let right = heading(f.yaw + 90.0);
        let up = cross(right, front);
        let (near, far) = (0.3f32, 4000.0f32);
        let (x, y) = (1.0 / (half * aspect), 1.0 / half);
        let (a, b) = ((far + near) / (near - far), 2.0 * far * near / (near - far));
        // view times projection, in columns
        let mut view = [0f32; 16];
        for i in 0..3 {
            view[i * 4..i * 4 + 4].copy_from_slice(&[right[i] * x, up[i] * y, -front[i] * a, front[i]]);
        }
        view[12..].copy_from_slice(&[-dot(right, EYE) * x, -dot(up, EYE) * y, dot(front, EYE) * a + b, -dot(front, EYE)]);

        let altitude = f.sun.altitude() as f32;
        let [zenith, horizon, glow, beam] = colours(altitude);
        let night = ((-altitude - 3.0) / 8.0).clamp(0.0, 1.0);
        let tilt = sun::tracker(&f.sun, (WIDTH / PITCH) as f64) as f32;
        let pixel = 2.0 * half / h as f32;
        let low = 1.0 - (altitude / 25.0).clamp(0.0, 1.0);
        let haze = 0.0011 + 0.0012 * low;

        let begin = |pass: &Pass, grid: f32, haze: f32| {
            gl.use_program(Some(&pass.program));
            let v = |name: &str, v: V3| gl.uniform3f(pass.at(name), v[0], v[1], v[2]);
            let s = |name: &str, x: f32| gl.uniform1f(pass.at(name), x);
            v("uSun", [f.sun.e as f32, f.sun.u as f32, -f.sun.n as f32]);
            v("uZen", zenith);
            v("uHor", horizon);
            v("uGlow", glow);
            v("uBeam", beam);
            v("uEye", EYE);
            v("uRight", times(right, half * aspect));
            v("uUp", times(up, half));
            v("uFront", front);
            s("uNight", night);
            s("uTime", f.time % 3600.0);
            s("uQuiet", f.quiet);
            s("uHaze", haze);
            s("uTilt", tilt);
            s("uPixel", pixel);
            s("uGrid", grid);
            gl.uniform_matrix4fv_with_f32_array(pass.at("uView"), false, &view);
        };

        gl.disable(Gl::BLEND);
        gl.disable(Gl::DEPTH_TEST);
        gl.clear(Gl::DEPTH_BUFFER_BIT);
        begin(&self.sky, 0.0, haze);
        gl.bind_vertex_array(Some(&self.empty));
        gl.draw_arrays(Gl::TRIANGLES, 0, 3);
        if night > 0.0 {
            gl.enable(Gl::BLEND);
            gl.blend_func(Gl::ONE, Gl::ONE);
            begin(&self.stars, 0.0, (ratio * self.scale) as f32);
            gl.bind_vertex_array(Some(&self.star_mesh.0));
            gl.draw_arrays(Gl::POINTS, 0, self.star_mesh.1);
            gl.disable(Gl::BLEND);
        }
        gl.enable(Gl::DEPTH_TEST);
        begin(&self.panels, 0.0, haze);
        gl.bind_vertex_array(Some(&self.panel_mesh.0));
        gl.draw_arrays_instanced(Gl::TRIANGLES, 0, 36, self.panel_mesh.1);
        begin(&self.ground, 0.0, haze);
        gl.bind_vertex_array(Some(&self.empty));
        gl.draw_arrays(Gl::TRIANGLE_STRIP, 0, 4);

        gl.enable(Gl::BLEND);
        gl.blend_func(Gl::ONE, Gl::ONE_MINUS_SRC_ALPHA);
        gl.depth_mask(false);
        gl.bind_vertex_array(Some(&self.beam_mesh.0));
        begin(&self.beams, -1.0, haze);
        gl.draw_arrays_instanced(Gl::TRIANGLE_STRIP, 0, 4, self.beam_mesh.1);
        if f.grid > 0.01 {
            begin(&self.beams, f.grid, haze);
            gl.draw_arrays_instanced(Gl::TRIANGLE_STRIP, 0, 4, self.beam_mesh.1);
        }
        gl.depth_mask(true);
    }
}

/// Where the camera should look so that the sun stands `aside` of centre (-1 left edge, 1 right edge).
pub fn yaw_for(sun_bearing: f32, aside: f32, aspect: f32) -> f32 {
    let half = (if aspect < 0.8 { 31f32 } else { 24.0 }).to_radians().tan() * aspect;
    sun_bearing - (aside * half).atan() * 180.0 / PI
}
