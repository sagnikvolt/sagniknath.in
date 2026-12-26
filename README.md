# sagniknath.in

Personal portfolio of Sagnik Kumar Nath: Electrical Engineer (B.Tech 2027), power systems and solar PV.

Live at **https://sagniknath.in**, hosted on GitHub Pages.

Scrolling moves the sun over a solar farm. The sun follows its real path over Kolkata for today's date, and the panels track it. Everything is written in Rust: the scene and the demos run in the browser as WebAssembly, and the page itself is written by a Rust program.

## Folders

- `sun`: solar position, panel tracking, the battery and cruise-control models, and their tests
- `app`: the part that runs in the browser (WebGL 2 scene, scrolling, demos)
- `page`: the text, the styles and the builder

The builder writes `index.html`, `app.js`, `app_bg.wasm`, `robots.txt` and `sitemap.xml` to this folder, which GitHub Pages serves. Change the sources, not those files.

The font, `mona-sans.woff2`, is [Mona Sans](https://github.com/github/mona-sans) by GitHub, under the SIL Open Font License 1.1.

## Build

Needs Rust with the `wasm32-unknown-unknown` target.

```
cargo run            # build the site
cargo run -- serve   # build it and open it at http://localhost:8099
cargo test -p sun    # check the maths
```

Set the `CONTACT_EMAIL` environment variable before building to show an email address in the contact section. Without it, the section points to LinkedIn.

© 2026 Sagnik Kumar Nath. All rights reserved.
