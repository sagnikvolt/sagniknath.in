//! Builds sagniknath.in: `cargo run` writes index.html, app.js and app_bg.wasm next to this
//! folder, where GitHub Pages serves them. `cargo run -- serve` also shows it on this computer.
//!
//! The email address on the page comes from the environment variable CONTACT_EMAIL.
use std::hash::{DefaultHasher, Hash, Hasher};
use std::{env, error::Error, fs, io::{BufRead, BufReader, Write}, net::TcpListener, path::Path, process::Command};

const SITE: &str = "https://sagniknath.in/";
/// Change this when the page changes.
const UPDATED: &str = "2026-12-26";
const LINKEDIN: &str = "https://www.linkedin.com/in/sagnikkumarnath/";
const GITHUB: &str = "https://github.com/sagnikvolt";
const CV: &str = "Sagnik_Kumar_Nath_CV.pdf";

/// when, role, place, what
const JOBS: [(&str, &str, &str, [&str; 2]); 2] = [
    ("Sep 2026", "Engineering Intern, Electrical Laboratory", "National Test House (ER), Govt. of India, Kolkata", [
        "Rotated through NABL-accredited Electro-Technical Calibration, Thermal Calibration and Electrical Testing labs.",
        "Observed test and calibration procedures for electrical instruments against national standards, including EV and battery-cell testing at the Alipore facility.",
    ]),
    ("May to Jun 2026", "Industrial Trainee", "ONGC, MBA Basin, Kolkata", [
        "Reviewed DGMS and OISD safety and regulatory documentation and flagged citation inconsistencies.",
        "Prepared compliance reports with cross-functional engineering teams.",
    ]),
];

/// name, what it is, links
const MORE: [(&str, &str, &[(&str, &str)]); 4] = [
    ("5 MWp solar power plant",
     "A student design study for Kolkata’s climate: 8,840 modules, string and row design, a PVsyst simulation with an independent cross-check, electrical design, drawings and a cost estimate. About 6,900 MWh a year at the 33 kV point.",
     &[("See the study", "https://github.com/sagnikvolt/solar-pv-plant-5mwp-wb")]),
    ("307 kWp rooftop plant and RESCO model",
     "A design study on an assumed warehouse roof in Hooghly: layout, single-line diagram, PVsyst yield, West Bengal grid connection and a 25-year financial model with its own calculator.",
     &[("Open the report", "https://rooftop.sagniknath.in"), ("Code", "https://github.com/sagnikvolt/rooftop-ci-solar-resco")]),
    ("Physics-guided random forest for rooftop PV",
     "Paper with six co-authors, accepted at IEMRE 2027 and to appear in Springer LNEE. It estimates hourly PV output under monsoon conditions from open satellite data, by learning the performance factor that is usually held constant.",
     &[("Code and data", "https://github.com/sagnikvolt/physics-guided-rf-rooftop-pv")]),
    ("SAGE, animated wallpapers for Windows",
     "Scenes drawn live by small GPU shaders behind the desktop icons, light on memory. Written in Rust and HLSL, free and open source.",
     &[("Get SAGE", "https://sage.sagniknath.in"), ("Code", "https://github.com/sagnikvolt/SAGE")]),
];

const SKILLS: [(&str, &[&str]); 3] = [
    ("Power &amp; electrical", &[
        "Power system fundamentals: per-unit, load flow, faults",
        "Transformers, machines, motor control",
        "Switchgear and protection: relays, CT/PT, breakers",
        "Generation and distribution",
        "Earthing",
        "Electrical testing and calibration",
    ]),
    ("Solar &amp; renewables", &[
        "PV system sizing, yield and payback (PVGIS)",
        "Grid-connected rooftop systems",
        "Net metering",
        "PM Surya Ghar scheme",
        "ALMM / DCR policy awareness",
    ]),
    ("Tools", &["MATLAB / Simulink", "AutoCAD (basic 2D)", "MS Excel, Word, PowerPoint", "LaTeX (Overleaf)", "Git"]),
];

const CERTIFICATES: [(&str, &str); 9] = [
    ("Basics of Electrical Protection System", "L&amp;T EduTech, Coursera, Sep 2026"),
    ("Power Plant Electrical Systems &amp; Generator Fundamentals", "L&amp;T EduTech, Coursera, Sep 2026"),
    ("Electrical Power Generation – An Industrial Outlook", "L&amp;T EduTech, Coursera, Sep 2026"),
    ("Electrical Power Distribution", "L&amp;T EduTech, Coursera, Sep 2026"),
    ("Motors and Motor Control Circuits", "University of Colorado Boulder, Coursera"),
    ("Solar Energy Basics", "SUNY, Coursera"),
    ("AutoCAD for Beginners", "Coursera project"),
    ("CAEV Program", "JSW MG Motor, Skill-Lync"),
    ("Solar Photovoltaic System Design", "NPTEL, IIT Roorkee, exam Oct 2026"),
];

const ACTIVITIES: [(&str, &str, &str); 4] = [
    ("2027", "GATE, Electrical Engineering", "Registered"),
    ("Oct 2026", "Team lead, SunSense", "WeMakeDevs × AWS Environmental Hacks, Waste &amp; Energy track"),
    ("Aug 2026", "Co-organiser, Aarambh 2.0", "IEEE Student Branch, IEM Kolkata. IEEE Student Member and IEEE IAS member"),
    ("2025", "Participant, Bharatiya Antariksh Hackathon", "ISRO"),
];

fn each<T>(items: &[T], html: impl Fn(usize, &T) -> String) -> String {
    items.iter().enumerate().map(|(i, x)| html(i, x)).collect()
}

/// Words that light up one after another as the paragraph is read.
fn words(text: &str) -> String {
    let count = text.split(' ').count() as f64;
    let lit: Vec<String> = text.split(' ').enumerate().map(|(i, w)| format!(r#"<i style="--i:{:.2}">{w}</i>"#, i as f64 / count)).collect();
    lit.join(" ")
}

fn page() -> String {
    let jobs = each(&JOBS, |_, (when, role, place, did)| {
        let did = each(did, |_, d| format!("<li>{d}</li>"));
        format!(r#"<article class="job rise"><div><h3>{role}</h3><p>{place}<br><span class="soft">{when}</span></p></div><ul>{did}</ul></article>"#)
    });
    let more = each(&MORE, |_, (name, what, links)| {
        let links = each(links, |_, (label, to)| format!(r#"<a href="{to}" target="_blank" rel="noopener" aria-label="{label}: {name}">{label}</a>"#));
        format!(r#"<article class="job rise"><h3>{name}</h3><div><p>{what}</p><div class="acts">{links}</div></div></article>"#)
    });
    let skills = each(&SKILLS, |n, (name, items)| {
        let items = each(items, |_, i| format!("<li>{i}</li>"));
        // a breaker between the busbar and its feeder
        format!(r#"<div class="feeder" style="--n:{n}"><svg viewBox="0 0 64 150" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" aria-hidden="true"><path d="M32 0V42"/><path d="M27 37l10 10M37 37l-10 10"/><path class="arm" d="M32 84V46"/><circle cx="32" cy="84" r="3.5" fill="currentColor"/><path class="down" d="M32 84V144M24 136l8 9 8-9"/></svg><h3>{name}</h3><ul>{items}</ul></div>"#)
    });
    let certificates = each(&CERTIFICATES, |_, (name, by)| format!(r#"<li class="rise"><b>{name}</b><span class="soft">{by}</span></li>"#));
    let activities = each(&ACTIVITIES, |_, (when, what, at)| format!(r#"<li class="when rise"><span>{when}</span><b>{what}</b><span class="soft">{at}</span></li>"#));
    let say = words("I’m a final-year B.Tech Electrical Engineering student at the Institute of Engineering &amp; Management (IEM), Kolkata, with a CGPA of 8.76, graduating in 2027. I’m building toward a career in solar and power systems, from module plants and grid-connected PV to electrical design.");
    // with an address the page leads with it, without one it leads with LinkedIn
    let (email, reach) = match env::var("CONTACT_EMAIL").ok().filter(|m| m.contains('@')) {
        Some(m) => (format!(r#"<a href="mailto:{m}">Email</a>"#), format!(r#"<a class="mail rise" href="mailto:{m}">{m}</a>"#)),
        None => {
            println!("CONTACT_EMAIL is not set: the page has no email address");
            (String::new(), format!(r#"<a class="mail rise" href="{LINKEDIN}" target="_blank" rel="noopener">Message me on LinkedIn</a>"#))
        }
    };
    let style = include_str!("style.css");
    format!(
        r##"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">
<title>Sagnik Kumar Nath · Electrical Engineer</title>
<meta name="description" content="Sagnik Kumar Nath: Electrical Engineer (B.Tech 2027, IEM Kolkata) focused on power systems and solar PV. Open to Graduate Engineer Trainee roles.">
<meta name="author" content="Sagnik Kumar Nath">
<meta name="theme-color" content="#101d40">
<meta property="og:title" content="Sagnik Kumar Nath · Electrical Engineer">
<meta property="og:description" content="Electrical Engineer (B.Tech 2027) · Power Systems &amp; Solar PV · Kolkata">
<meta property="og:url" content="{SITE}">
<meta property="og:type" content="profile">
<meta property="og:image" content="{SITE}share.jpg">
<meta name="twitter:card" content="summary_large_image">
<link rel="canonical" href="{SITE}">
<link rel="icon" href="data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 64 64'%3E%3Crect width='64' height='64' rx='14' fill='%23122450'/%3E%3Ccircle cx='32' cy='38' r='15' fill='%23ffb45e'/%3E%3Cpath d='M0 40h64v10a14 14 0 0 1-14 14H14A14 14 0 0 1 0 50z' fill='%230a1533'/%3E%3Cpath d='M10 47h44M4 55h56' stroke='%23ffb45e' stroke-width='2.5'/%3E%3C/svg%3E">
<link rel="preload" href="mona-sans.woff2" as="font" type="font/woff2" crossorigin>
<link rel="preload" href="app_bg.wasm" as="fetch" type="application/wasm" crossorigin>
<style>
{style}</style>
<script type="module">import start from "./app.js"; start({{module_or_path:"app_bg.wasm"}});</script>
</head>
<body>
<a class="skip" href="#about">Skip to content</a>
<canvas id="scene" aria-hidden="true"></canvas>

<header class="top"><div class="wrap">
<a href="#top">Sagnik Kumar Nath</a>
<nav aria-label="Main"><a href="#experience">Experience</a><a href="#projects">Projects</a><a href="#skills">Skills</a><a href="#contact">Contact</a></nav>
</div></header>

<nav class="arc" aria-label="Through the day">
<div class="sky"><svg viewBox="0 0 240 80" fill="none" aria-hidden="true"><path d="M0 56H240" stroke="#fff" stroke-opacity=".4"/><path id="arc-path" stroke="#fff" stroke-opacity=".7" stroke-width="1.5"/><g id="arc-sun"><circle r="13" fill="var(--sun)" opacity=".28"/><circle r="6.5" fill="var(--sun)"/></g></svg>
<a href="#top"><span>Start</span></a><a href="#about"><span>About</span></a><a href="#experience"><span>Experience</span></a><a href="#projects"><span>Projects</span></a><a href="#skills"><span>Skills</span></a><a href="#certifications"><span>Certifications</span></a><a href="#activities"><span>Activities</span></a><a href="#contact"><span>Contact</span></a></div>
<p aria-hidden="true"><span id="arc-name">Start</span><span><span id="arc-time"></span><span class="light">, <span id="arc-light"></span></span></span></p>
</nav>

<main>
<div class="hero" id="top" data-name="Start" data-day="0.034 0.46 6 0.28 0">
<div class="wrap">
<h1><span>Sagnik</span> <span>Kumar Nath</span></h1>
<p class="role">Electrical Engineer (B.Tech 2027)<br>Power systems &amp; solar PV, Kolkata</p>
<div class="acts"><a class="btn" href="{CV}" download>Download CV</a>{email}<a href="{LINKEDIN}" target="_blank" rel="noopener">LinkedIn</a><a href="{GITHUB}" target="_blank" rel="noopener">GitHub</a></div>
</div>
<div class="wrap foot"><p>Open to Graduate Engineer Trainee roles in solar, renewables and power systems.<br>Scroll, and the sun over Kolkata moves with you.</p></div>
</div>

<div class="pause"></div>

<section class="about" id="about" data-name="About" data-day="0.17 0.72 15 0.9 0"><div class="wrap">
<p class="say">{say}</p>
<picture class="rise"><source srcset="sagnik.webp" type="image/webp"><img src="sagnik.jpg" width="336" height="336" alt="Portrait of Sagnik Kumar Nath"></picture>
</div></section>

<section id="experience" data-name="Experience" data-day="0.27 0.8 15 0.92 0"><div class="wrap">
<h2 class="rise">Experience</h2>
{jobs}
</div></section>

<section id="projects" data-name="Projects" data-day="0.38 0.7 17 0.95 0"><div class="wrap">
<h2 class="rise">Projects</h2>

<article class="work first">
<a class="shot rise" href="https://sunsense.sagniknath.in/" target="_blank" rel="noopener"><img src="sunsense.webp" width="812" height="457" loading="lazy" alt="SunSense: a search box for any address in India beside a 3D globe"></a>
<div class="rise">
<p class="kind">WeMakeDevs × AWS Environmental Hacks, Oct 2026</p>
<h3>SunSense: rooftop solar sizing and payback calculator</h3>
<p>Enter a location, monthly units or bill, and roof area. SunSense returns the system size in kW, yearly generation, cost before and after the PM Surya Ghar subsidy, savings, payback and CO₂ saved, for any home in India.</p>
<ul>
<li>Roof-specific simulation using PVGIS and NASA POWER solar data; results cross-checked against the official PVGIS tool.</li>
<li>State electricity tariffs from official board orders, plus a 25-year grid-versus-solar comparison.</li>
<li>Serverless backend on AWS Lambda, API Gateway and S3, in Python. Led a 4-person team; built the app and AWS backend.</li>
</ul>
<div class="acts"><a class="btn" href="https://sunsense.sagniknath.in/" target="_blank" rel="noopener">Open SunSense</a><a href="https://github.com/sagnikvolt/SunSense" target="_blank" rel="noopener">See the code</a></div>
</div>
</article>

<article class="work">
<div class="rise">
<p class="kind">Solar PV design</p>
<h3>Rooftop solar PV system: 2.75 kWp, grid-connected</h3>
<p>System sizing with a yield of about 3,900 kWh per year (PVGIS), plus shading, irradiation and payback analysis.</p>
</div>
<figure class="fig rise">
<dl class="nums"><div><dt>Time</dt><dd id="rooftop-time">12:00</dd></div><div><dt>Output</dt><dd id="rooftop-now">–</dd></div><div><dt>Energy so far</dt><dd id="rooftop-sum">–</dd></div></dl>
<div class="drag"><canvas id="rooftop"></canvas><input id="hour" type="range" min="5" max="19" step="0.05" value="13.2" aria-label="Hour of the day"></div>
<figcaption>Drag through today. A clear-sky estimate for 2.75 kWp in Kolkata, facing south at 28°, with 14% system losses, worked out in your browser.</figcaption>
</figure>
</article>

<article class="work first">
<a class="shot rise" href="https://ev.sagniknath.in/" target="_blank" rel="noopener"><img src="ev.webp" width="1008" height="567" loading="lazy" alt="The EV research demo: a teal electric car on a dark road"></a>
<div class="rise">
<p class="kind">Control systems research, paper in preparation</p>
<h3>Battery-constrained MPC for adaptive cruise control in EVs</h3>
<p>Model Predictive Control with battery-degradation constraints and Kalman-filter state estimation in MATLAB, with a web-based simulation platform.</p>
<ul>
<li>Tested on real recorded traffic (OpenACC) with a BMW i3 battery model.</li>
<li>1.89% less energy than the recorded cars at a similar gap: the median of 79 test drives.</li>
<li>Run it in your browser on recorded traffic or your own speed trace. Code and data are open.</li>
</ul>
<div class="acts"><a class="btn" href="https://ev.sagniknath.in/" target="_blank" rel="noopener">Try the research demo</a><a href="https://github.com/sagnikvolt/ev-mpc-acc" target="_blank" rel="noopener">Code and data</a></div>
</div>
</article>

<div class="more">{more}</div>

<div class="others">
<article class="rise"><h3>Real-time anaesthesia monitoring system</h3><p>Sensor-based vital-sign monitoring with alerts.</p></article>
<article class="rise"><h3>Wi-Fi controlled mecanum-wheel robot</h3><p>An embedded robotics build.</p></article>
</div>
</div></section>

<section id="skills" data-name="Skills" data-day="0.68 0.8 15 0.92 0"><div class="wrap">
<h2 class="rise">Skills</h2>
<div class="bus">{skills}</div>
</div></section>

<section id="certifications" data-name="Certifications" data-day="0.8 0.9 13 1 0"><div class="wrap">
<h2 class="rise">Certifications</h2>
<ul class="rows">{certificates}</ul>
</div></section>

<section id="activities" data-name="Activities" data-day="0.9 0.93 11 1 0"><div class="wrap">
<h2 class="rise">Activities</h2>
<ul class="rows">{activities}</ul>
</div></section>

<div class="pause" data-day="0.93 0.3 5.5 0 0"></div>
<div class="pause short" data-day="0.985 0.25 5 0 0.35"></div>

<section class="last" id="contact" data-name="Contact" data-day="1.14 0.1 9 0.12 1"><div class="wrap">
<h2 class="rise">Hiring for solar, renewables or power roles?</h2>
<p class="rise">Based in Kolkata, West Bengal. Open to relocation for GET roles.</p>
{reach}
<div class="acts rise"><a class="btn" href="{CV}" download>Download CV</a><a href="{LINKEDIN}" target="_blank" rel="noopener">LinkedIn</a><a href="{GITHUB}" target="_blank" rel="noopener">GitHub</a></div>
</div>
<footer class="wrap"><span>© 2026 Sagnik Kumar Nath</span><span>Built in Rust. The sun is where it really is over Kolkata today.</span></footer></section>
</main>
</body>
</html>
"##
    )
}

fn build(root: &Path) -> Result<(), Box<dyn Error>> {
    let done = Command::new("cargo").current_dir(root).args(["build", "--release", "-p", "app", "--target", "wasm32-unknown-unknown"]).status()?;
    if !done.success() {
        return Err("the browser part did not build".into());
    }
    wasm_bindgen_cli_support::Bindgen::new()
        .input_path(root.join("target/wasm32-unknown-unknown/release/app.wasm"))
        .web(true)?
        .typescript(false)
        .remove_name_section(true)
        .remove_producers_section(true)
        .generate(root)?;
    // a stamp of the two files, so that a browser never runs an old copy of one with a new page
    let mut hash = DefaultHasher::new();
    for name in ["app.js", "app_bg.wasm"] {
        fs::read(root.join(name))?.hash(&mut hash);
    }
    let stamp = format!("{:x}", hash.finish());
    fs::write(root.join("index.html"), page().replace("app.js\"", &format!("app.js?{stamp}\"")).replace("app_bg.wasm\"", &format!("app_bg.wasm?{stamp}\"")))?;
    fs::write(root.join("robots.txt"), format!("User-agent: *\nAllow: /\n\nSitemap: {SITE}sitemap.xml\n"))?;
    fs::write(root.join("sitemap.xml"), format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n  <url><loc>{SITE}</loc><lastmod>{UPDATED}</lastmod></url>\n</urlset>\n"
    ))?;
    println!("Built {}", root.display());
    Ok(())
}

/// Shows the page at http://localhost:8099, for this computer only.
fn serve(root: &Path) -> Result<(), Box<dyn Error>> {
    let listener = TcpListener::bind("127.0.0.1:8099")?;
    println!("http://localhost:8099");
    for stream in listener.incoming() {
        let Ok(mut stream) = stream else { continue };
        let mut request = String::new();
        if BufReader::new(&stream).read_line(&mut request).is_err() {
            continue;
        }
        let path = request.split(' ').nth(1).unwrap_or("/").split('?').next().unwrap().trim_start_matches('/');
        let name = if path.is_empty() { "index.html" } else { path };
        // only files that lie directly in this folder
        let body = if name.contains(['/', '\\', ':', '%']) { None } else { fs::read(root.join(name)).ok() };
        let kind = match name.rsplit('.').next().unwrap_or("") {
            "html" => "text/html; charset=utf-8",
            "js" => "text/javascript",
            "wasm" => "application/wasm",
            "webp" => "image/webp",
            "jpg" => "image/jpeg",
            "pdf" => "application/pdf",
            _ => "text/plain",
        };
        let status = if body.is_some() { "200 OK" } else { "404 Not Found" };
        let body = body.unwrap_or_default();
        let head = format!("HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n", body.len());
        let _ = stream.write_all(head.as_bytes()).and_then(|_| stream.write_all(&body));
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    if env::args().any(|a| a == "only-serve") {
        return serve(root);
    }
    build(root)?;
    if env::args().any(|a| a == "serve") {
        serve(root)?;
    }
    Ok(())
}
