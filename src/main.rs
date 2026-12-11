// New4 Media Island — a GPUI "dynamic island" media controller (proof of concept).
// Talks to a small HTTP media backend (default 127.0.0.1:18746, override with NEW4_ISLAND_BACKEND).
use anyhow::Result;
use gpui::prelude::*;
use gpui::*;
use std::{borrow::Cow, sync::{Arc, OnceLock}, time::Duration};

const DEFAULT_BACKEND: &str = "http://127.0.0.1:18746";
fn base() -> &'static str {
    static B: OnceLock<String> = OnceLock::new();
    B.get_or_init(|| std::env::var("NEW4_ISLAND_BACKEND").ok().filter(|v| !v.is_empty()).unwrap_or_else(|| DEFAULT_BACKEND.to_string()).trim_end_matches('/').to_string())
}
fn env_f32(k: &str, d: f32) -> f32 { std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d) }
const CY: u32 = 0x00e5ff;
const MG: u32 = 0xff2bd6;

// ---------------- icons (24x24, drawn in black; colour comes from text_color) ----------------
fn icon(path: &str) -> Option<&'static str> {
    macro_rules! s { ($b:expr) => { Some(concat!("<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24'>", $b, "</svg>")) }; }
    match path {
        "i/prev" => s!("<path d='M17.5 6.2 L9.5 12 L17.5 17.8 Z' fill='#000' stroke='#000' stroke-width='2' stroke-linejoin='round'/><path d='M6.5 6.5V17.5' stroke='#000' stroke-width='2' stroke-linecap='round'/>"),
        "i/next" => s!("<path d='M6.5 6.2 L14.5 12 L6.5 17.8 Z' fill='#000' stroke='#000' stroke-width='2' stroke-linejoin='round'/><path d='M17.5 6.5V17.5' stroke='#000' stroke-width='2' stroke-linecap='round'/>"),
        "i/play" => s!("<path d='M8.8 5.6 L18.2 12 L8.8 18.4 Z' fill='#000' stroke='#000' stroke-width='2' stroke-linejoin='round'/>"),
        "i/pause" => s!("<path d='M8 5.8H10.4V18.2H8ZM13.6 5.8H16V18.2H13.6Z' fill='#000' stroke='#000' stroke-width='2' stroke-linejoin='round'/>"),
        "i/up" => s!("<path d='M7 14.5L12 9.5L17 14.5' fill='none' stroke='#000' stroke-width='2' stroke-linecap='round' stroke-linejoin='round'/>"),
        "i/down" => s!("<path d='M7 10L12 15L17 10' fill='none' stroke='#000' stroke-width='2.2' stroke-linecap='round' stroke-linejoin='round'/>"),
        "i/spk" => s!("<path d='M3.5 9.5H7L11.5 6V18L7 14.5H3.5Z' fill='#000' stroke='#000' stroke-width='1.6' stroke-linejoin='round'/>"),
        "i/w1" => s!("<path d='M14.5 9.6Q16.8 12 14.5 14.4' fill='none' stroke='#000' stroke-width='1.8' stroke-linecap='round'/>"),
        "i/w2" => s!("<path d='M17 7.2Q20.8 12 17 16.8' fill='none' stroke='#000' stroke-width='1.8' stroke-linecap='round'/>"),
        "i/w3" => s!("<path d='M19.4 4.9Q25 12 19.4 19.1' fill='none' stroke='#000' stroke-width='1.8' stroke-linecap='round'/>"),
        "i/x" => s!("<path d='M15 9.5L21 14.5M21 9.5L15 14.5' fill='none' stroke='#000' stroke-width='1.8' stroke-linecap='round'/>"),
        "i/bt" => s!("<path d='M7 8.5L16.5 15.5L12 19V5L16.5 8.5L7 15.5' fill='none' stroke='#000' stroke-width='1.8' stroke-linecap='round' stroke-linejoin='round'/>"),
        "i/note" => s!("<path d='M9 18V6L19 4V16M9 18A2.5 2.5 0 1 1 6.5 15.5A2.5 2.5 0 0 1 9 18M19 16A2.5 2.5 0 1 1 16.5 13.5A2.5 2.5 0 0 1 19 16' fill='none' stroke='#000' stroke-width='1.8' stroke-linecap='round' stroke-linejoin='round'/>"),
        _ => None,
    }
}
struct Assets;
impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> { Ok(icon(path).map(|s| Cow::Borrowed(s.as_bytes()))) }
    fn list(&self, _: &str) -> Result<Vec<SharedString>> { Ok(vec![]) }
}

// ---------------- backend ----------------
#[derive(Clone, Default)]
struct Snap { title: String, artist: String, playing: bool, position: f32, length: f32, volume: f32, sink: String, sinks: Vec<String>, art: String }

fn agent() -> ureq::Agent { ureq::AgentBuilder::new().timeout(Duration::from_secs(3)).build() }

fn fetch() -> Option<Snap> {
    let body = agent().get(&format!("{}/state", base())).call().ok()?.into_string().ok()?;
    let v: serde_json::Value = serde_json::from_str(&body).ok()?;
    let s = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let f = |k: &str| v.get(k).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32;
    Some(Snap {
        title: s("title"), artist: s("artist"), playing: s("status") == "Playing",
        position: f("position"), length: f("length"), volume: f("volume"), sink: s("sink"),
        sinks: v.get("sinks").and_then(|x| x.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default(),
        art: s("art"),
    })
}
fn enc(s: &str) -> String { s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect() }
fn act_blocking(cmd: &str, val: &str) {
    let mut u = format!("{}/action?cmd={}", base(), enc(cmd));
    if !val.is_empty() { u.push_str(&format!("&value={}", enc(val))); }
    let _ = agent().get(&u).call();
}
fn clean_title(t: &str) -> String {
    let mut s = t.trim();
    if s.starts_with('(') { if let Some(e) = s.find(')') { if e > 1 && s[1..e].chars().all(|c| c.is_ascii_digit()) { s = s[e + 1..].trim_start(); } } }
    for suf in [" - YouTube", " \u{2013} YouTube", " | YouTube"] { if let Some(x) = s.strip_suffix(suf) { s = x; break; } }
    if s.is_empty() { t.to_string() } else { s.to_string() }
}
fn sink_name(n: &str) -> &'static str { if n.contains("bluez") { "Bluetooth" } else if n.contains("hdmi") || n.contains("HDMI") { "HDMI" } else { "Built-in audio" } }
fn mmss(n: f32) -> String { let n = n.max(0.0) as u32; format!("{}:{:02}", n / 60, n % 60) }

fn load_art(url: &str) -> Option<Arc<RenderImage>> {
    let bytes: Vec<u8> = if let Some(p) = url.strip_prefix("file://") { std::fs::read(p).ok()? }
    else if url.starts_with("http") { let mut b = Vec::new(); std::io::Read::read_to_end(&mut std::io::Read::take(agent().get(url).call().ok()?.into_reader(), 8 << 20), &mut b).ok()?; b }
    else { return None };
    let img = image::load_from_memory(&bytes).ok()?.resize_to_fill(160, 160, image::imageops::FilterType::Triangle).to_rgba8();
    Some(bgra_image(img))
}
fn bgra_image(mut img: image::RgbaImage) -> Arc<RenderImage> {
    for p in img.chunks_exact_mut(4) { p.swap(0, 2); }
    Arc::new(RenderImage::new(vec![image::Frame::new(img)]))
}

// ---------------- neon rim (CPU raster of the same look as the v7 conic rings) ----------------
fn pal(t: f32) -> [f32; 3] {
    const S: [(f32, [f32; 3]); 5] = [(0.0, [0., 229., 255.]), (0.30, [124., 92., 255.]), (0.62, [255., 43., 214.]), (0.85, [255., 184., 77.]), (1.0, [0., 229., 255.])];
    let t = t.rem_euclid(1.0);
    for w in S.windows(2) { if t >= w[0].0 && t <= w[1].0 { let f = (t - w[0].0) / (w[1].0 - w[0].0); return [0, 1, 2].map(|i| w[0].1[i] + (w[1].1[i] - w[0].1[i]) * f); } }
    S[0].1
}
fn smooth(e0: f32, e1: f32, x: f32) -> f32 { let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }

fn rim_image(w: u32, h: u32, pr: f32, spin: f32, boost: f32, playing: bool) -> Arc<RenderImage> {
    let mut img = image::RgbaImage::new(w, h);
    let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
    let (hw, hh) = (w as f32 / 2.0 - 9.0, h as f32 / 2.0 - 9.0); // pill half extents
    let comet_a = if playing { 0.55 + 0.45 * boost } else { 0.18 };
    for y in 0..h { for x in 0..w {
        let (px_, py_) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
        // signed distance to the pill's rounded rect
        let (qx, qy) = (px_.abs() - (hw - pr), py_.abs() - (hh - pr));
        let d = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - pr;
        if d < -1.0 || d > 8.5 { continue; }
        let ang = px_.atan2(-py_); // clockwise from top
        let t = ang / std::f32::consts::TAU;
        let c = pal(t - spin / 360.0);
        // layered glow: core (to 2.6px), mid (to 5.5px), soft (to 8px)
        let core = 1.0 - smooth(2.1, 3.1, d);
        let mid = (1.0 - smooth(5.0, 6.0, d)) * 0.22;
        let soft = (1.0 - smooth(7.5, 8.5, d)) * 0.10;
        let a = (core * boost.min(1.0)).max(mid * boost).max(soft * boost) * smooth(-1.0, 0.0, d);
        // comet (white), rotating the other way
        let ct = (t + spin * 2.4 / 360.0).rem_euclid(1.0);
        let ca = if ct > 0.80 { if ct < 0.94 { (ct - 0.80) / 0.14 * 0.53 } else if ct < 0.985 { 0.53 + (ct - 0.94) / 0.045 * 0.47 } else { 1.0 - (ct - 0.985) / 0.015 } } else { 0.0 };
        let comet = ca * core * comet_a;
        let a_tot = a + comet * (1.0 - a);
        if a_tot <= 0.002 { continue; }
        let mix = |i: usize| (c[i] * a * (1.0 - comet) + 255.0 * comet) / a_tot.max(0.001);
        let (r, g, b) = (mix(0), mix(1), mix(2));
        // premultiplied BGRA
        img.put_pixel(x, y, image::Rgba([(b * a_tot) as u8, (g * a_tot) as u8, (r * a_tot) as u8, (a_tot * 255.0) as u8]));
    } }
    Arc::new(RenderImage::new(vec![image::Frame::new(img)]))
}

// ---------------- view ----------------
struct Island {
    s: Snap, expanded: bool, k: f32, spin: f32, rim: Arc<RenderImage>, art: Option<Arc<RenderImage>>, last_art: String,
    seek_drag: Option<f32>, vol_drag: Option<f32>, menu: bool, hover: bool, gen: u32,
}

fn rgbh(c: u32) -> Rgba { rgb(c) }
fn t(s: impl Into<SharedString>, size: f32, col: u32) -> Div {
    div().font_family("Adwaita Sans").text_size(px(size)).text_color(rgbh(col)).child(s.into())
}
fn ico(path: &'static str, size: f32, col: Rgba) -> Svg { svg().path(path).size(px(size)).text_color(col).flex_none() }

fn grad() -> Background { linear_gradient(90., linear_color_stop(rgbh(CY), 0.), linear_color_stop(rgbh(MG), 1.)) }

fn slider(id: &'static str, x: f32, y: f32, w: f32, frac: f32, hot: bool) -> Stateful<Div> {
    let h = if hot { 5.0 } else { 3.0 };
    div().id(id).absolute().left(px(x)).top(px(y)).w(px(w)).h(px(20.)).cursor_pointer()
        .child(div().absolute().top(px((20.0 - h) / 2.0)).w(px(w)).h(px(h)).rounded_full().bg(rgba(0xffffff26))
            .child(div().w(px(w * frac.clamp(0.0, 1.0))).h(px(h)).rounded_full().bg(grad())))
        .child(div().absolute().top(px(4.)).left(px(((w - 12.0) * frac.clamp(0.0, 1.0)).max(0.0))).size(px(12.)).rounded_full().bg(white()).opacity(if hot { 1.0 } else { 0.0 }))
}

impl Island {
    fn win_size(&self) -> Size<Pixels> { size(px(338.0 + 130.0 * self.k), px(76.0 + 198.0 * self.k)) }
    fn act(&self, cmd: &'static str, val: String, cx: &mut Context<Self>) {
        cx.background_executor().spawn(async move { act_blocking(cmd, &val) }).detach();
    }
    fn toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.expanded = !self.expanded; self.menu = false; self.gen += 1; let my = self.gen;
        cx.spawn_in(window, async move |this, cx| {
            loop {
                let done = this.update_in(cx, |s, window, cx| {
                    if s.gen != my { return true; }
                    let target = if s.expanded { 1.0 } else { 0.0 };
                    s.k += (target - s.k) * 0.30;
                    let done = (target - s.k).abs() < 0.01;
                    if done { s.k = target; }
                    window.resize(s.win_size()); cx.notify(); done
                }).unwrap_or(true);
                if done { break; }
                cx.background_executor().timer(Duration::from_millis(16)).await;
            }
        }).detach();
        cx.notify();
    }
    fn set_vol(&mut self, v: f32, commit: bool, cx: &mut Context<Self>) {
        let v = v.clamp(0.0, 100.0);
        self.s.volume = v;
        self.vol_drag = if commit { None } else { Some(v) };
        if commit { self.act("volume", format!("{}", v.round() as i32), cx); }
        cx.notify();
    }
    fn set_seek(&mut self, v: f32, commit: bool, cx: &mut Context<Self>) {
        let v = v.clamp(0.0, self.s.length.max(1.0));
        self.s.position = v;
        self.seek_drag = if commit { None } else { Some(v) };
        if commit { self.act("seek", format!("{}", v.round() as i32), cx); }
        cx.notify();
    }
}

impl Render for Island {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let k = self.k;
        let s = self.s.clone();
        let w = 338.0 + 130.0 * k;
        let h = 76.0 + 198.0 * k;
        let pw = w - 18.0; // pill width
        let pr = 27.0 + 3.0 * k;
        let rim = self.rim.clone();
        let art_size = 40.0 + 16.0 * k;
        let (ax, ay) = (10.0 + 10.0 * k, 9.0 + 11.0 * k);
        let tx = ax + art_size + 12.0;
        let tw = pw - tx - (if self.expanded { 62.0 } else { 74.0 });
        let progress = if s.length > 0.0 { (s.position / s.length).clamp(0.0, 1.0) } else { 0.0 };
        let hdr_h = 58.0 + 30.0 * k;

        // ---- artwork ----
        let art_box = div().absolute().left(px(ax)).top(px(ay)).size(px(art_size)).rounded(px(11.0 + 4.0 * k)).overflow_hidden()
            .bg(linear_gradient(160., linear_color_stop(rgbh(0x2b2140), 0.), linear_color_stop(rgbh(0x120f1d), 1.)))
            .border_1().border_color(rgba(0xffffff24))
            .map(|d| match &self.art {
                Some(a) => d.child(img(ImageSource::Render(a.clone())).size_full().object_fit(ObjectFit::Cover)),
                None => d.flex().items_center().justify_center().child(ico("i/note", 20.0 + 10.0 * k, rgbh(0x8c7ab8))),
            });

        // ---- collapsed: bars + hairline ----
        let bars = (0..7).map(|i| {
            let ph = self.spin / 360.0 * 40.0;
            let a = 0.5 + 0.5 * (ph + i as f32 * 1.65).sin();
            let b = (ph * 0.57 + i as f32 * 0.89).sin();
            let hh = if s.playing { (5.0 + 16.0 * a * (0.7 + 0.3 * b * b)).round() } else { 4.0 };
            let hue = (180.0 + i as f32 * 25.2) / 360.0;
            div().absolute().left(px(pw - 12.0 - 39.0 + i as f32 * 6.0)).top(px(20.0 + (22.0 - hh) / 2.0)).w(px(3.)).h(px(hh)).rounded(px(2.))
                .bg(hsla(hue, 0.95, 0.62, 1.0)).opacity(1.0 - k)
        });
        let hair = div().absolute().left(px(22.)).top(px(53.)).w(px(pw - 44.0)).h(px(2.)).rounded_full().bg(rgba(0xffffff26))
            .opacity((1.0 - k) * if s.length > 0.0 { 1.0 } else { 0.0 })
            .child(div().w(px((pw - 44.0) * progress)).h(px(2.)).rounded_full().bg(grad()));

        // ---- expanded body ----
        let seek_frac = if s.length > 0.0 { s.position / s.length } else { 0.0 };
        let vol_frac = s.volume / 100.0;
        let sw = pw - 124.0;
        let body = if k > 0.02 { Some(div().absolute().top(px(0.)).left(px(0.)).size_full().opacity(k)
            .child(t(mmss(s.position), 11.0, 0x9b9bab).absolute().left(px(20.)).top(px(94.)))
            .child(slider("seek", 62.0, 92.0, sw, seek_frac, self.seek_drag.is_some())
                .on_mouse_down(MouseButton::Left, cx.listener(move |this, e: &MouseDownEvent, _, cx| { let v = (f32::from(e.position.x) - 9.0 - 62.0) / sw * this.s.length; this.set_seek(v, false, cx); }))
                .on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, _, cx| { if this.seek_drag.is_some() && e.pressed_button == Some(MouseButton::Left) { let v = (f32::from(e.position.x) - 9.0 - 62.0) / sw * this.s.length; this.set_seek(v, false, cx); } }))
                .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, cx| { if let Some(v) = this.seek_drag { this.set_seek(v, true, cx); } }))
                .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, cx| { if let Some(v) = this.seek_drag { this.set_seek(v, true, cx); } })))
            .child(t(mmss(s.length), 11.0, 0x9b9bab).absolute().left(px(pw - 62.0)).w(px(42.)).flex().justify_end().top(px(94.)))
            // transport
            .child(rbtn("prev", pw / 2.0 - 104.0, 136.0, 40.0, false, ico("i/prev", 24.0, rgbh(0xf4f4f8)), cx.listener(|this, _, _, cx| this.act("previous", String::new(), cx))))
            .child(rbtn("pp", pw / 2.0 - 28.0, 128.0, 56.0, true, ico(if s.playing { "i/pause" } else { "i/play" }, 24.0, rgbh(0x0a0a0f)), cx.listener(|this, _, _, cx| this.act("play-pause", String::new(), cx))))
            .child(rbtn("next", pw / 2.0 + 64.0, 136.0, 40.0, false, ico("i/next", 24.0, rgbh(0xf4f4f8)), cx.listener(|this, _, _, cx| this.act("next", String::new(), cx))))
            // volume
            .child(div().id("spk").absolute().left(px(20.)).top(px(204.)).w(px(28.)).h(px(24.)).cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| this.act("mute", String::new(), cx)))
                .child(div().absolute().child(ico("i/spk", 24.0, rgbh(0xf4f4f8))))
                .child(div().absolute().opacity(if s.volume > 0.0 { 1.0 } else { 0.0 }).child(ico("i/w1", 24.0, rgbh(0xf4f4f8))))
                .child(div().absolute().opacity(if s.volume > 35.0 { 1.0 } else if s.volume > 0.0 { 0.3 } else { 0.0 }).child(ico("i/w2", 24.0, rgbh(0xf4f4f8))))
                .child(div().absolute().opacity(if s.volume > 70.0 { 1.0 } else if s.volume > 0.0 { 0.3 } else { 0.0 }).child(ico("i/w3", 24.0, rgbh(0xf4f4f8))))
                .child(div().absolute().opacity(if s.volume <= 0.0 { 1.0 } else { 0.0 }).child(ico("i/x", 24.0, rgbh(0xff7a8a)))))
            .child(slider("vol", 54.0, 202.0, 150.0, vol_frac, self.vol_drag.is_some())
                .on_mouse_down(MouseButton::Left, cx.listener(|this, e: &MouseDownEvent, _, cx| { let v = (f32::from(e.position.x) - 9.0 - 54.0) / 150.0 * 100.0; this.set_vol(v, false, cx); }))
                .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, cx| { if this.vol_drag.is_some() && e.pressed_button == Some(MouseButton::Left) { let v = (f32::from(e.position.x) - 9.0 - 54.0) / 150.0 * 100.0; this.set_vol(v, false, cx); } }))
                .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, cx| { if let Some(v) = this.vol_drag { this.set_vol(v, true, cx); } }))
                .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, cx| { if let Some(v) = this.vol_drag { this.set_vol(v, true, cx); } })))
            .child(t(format!("{}", s.volume.round() as i32), 11.0, 0x686877).absolute().left(px(212.)).top(px(206.)))
            // output chip
            .child(div().id("chip").absolute().left(px(pw - 20.0 - 128.0)).top(px(201.)).w(px(128.)).h(px(30.)).rounded_full()
                .bg(rgba(0xffffff0c)).hover(|d| d.bg(rgba(0xffffff16))).border_1().border_color(rgba(0xffffff26)).cursor_pointer()
                .flex().items_center().px(px(9.)).gap(px(5.))
                .on_click(cx.listener(|this, _, _, cx| { this.menu = !this.menu; cx.notify(); }))
                .child(ico("i/bt", 20.0, if s.sink.contains("bluez") { rgbh(CY) } else { rgbh(0x9b9bab) }))
                .child(t(sink_name(&s.sink), 12.0, 0xf4f4f8).flex_1().font_weight(FontWeight::MEDIUM))
                .child(ico("i/down", 18.0, rgbh(0x686877))))
            ) } else { None };

        let menu = if self.menu && k > 0.5 {
            let mut m = div().absolute().left(px(pw - 20.0 - 200.0)).top(px(201.0 - 6.0 - 40.0 * s.sinks.len().max(1) as f32)).w(px(200.)).p(px(6.)).rounded(px(14.)).bg(rgbh(0x0c0c11)).border_1().border_color(rgba(0xffffff26)).flex().flex_col();
            for (i, sk) in s.sinks.iter().enumerate() {
                let id = sk.clone(); let sel = *sk == s.sink;
                m = m.child(div().id(("sink", i)).h(px(34.)).px(px(10.)).rounded(px(9.)).flex().items_center().cursor_pointer().hover(|d| d.bg(rgba(0xffffff1c)))
                    .on_click(cx.listener(move |this, _, _, cx| { this.act("sink", id.clone(), cx); this.menu = false; cx.notify(); }))
                    .child(t(format!("{}{}", sink_name(sk), if sel { "   \u{2713}" } else { "" }), 12.0, 0xf4f4f8)));
            }
            Some(m)
        } else { None };

        div().size_full().relative()
            .on_scroll_wheel(cx.listener(|this, e: &ScrollWheelEvent, _, cx| {
                let dy = match e.delta { ScrollDelta::Pixels(p) => f32::from(p.y), ScrollDelta::Lines(l) => l.y };
                if dy.abs() > 0.0 { let v = this.s.volume + if dy > 0.0 { 4.0 } else { -4.0 }; this.set_vol(v, true, cx); }
            }))
            // neon rim (full window, under the pill)
            .child(canvas(|_, _, _| (), move |b, _, window, _| { let _ = window.paint_image(b, Corners::default(), rim.clone(), 0, false); }).absolute().size_full())
            .child(div().absolute().left(px(9.)).top(px(9.)).w(px(pw)).h(px(h - 18.0)).rounded(px(pr)).bg(rgbh(0x010103)).border_1().border_color(rgbh(0x14141a)).overflow_hidden()
                // header hit area
                .child(div().id("hdr").absolute().top(px(0.)).left(px(0.)).w(px(pw)).h(px(hdr_h)).cursor_pointer()
                    .on_click(cx.listener(|this, _, window, cx| this.toggle(window, cx))))
                .child(art_box)
                .child(div().absolute().left(px(tx)).top(px(12.0 + 12.0 * k)).w(px(tw)).overflow_hidden().whitespace_nowrap().text_ellipsis()
                    .font_family("Adwaita Sans").text_size(px(if self.expanded { 15.0 } else { 13.0 })).font_weight(FontWeight::SEMIBOLD).text_color(rgbh(0xf4f4f8))
                    .child(if s.title.is_empty() { "New4 Media".to_string() } else { clean_title(&s.title) }))
                .child(div().absolute().left(px(tx)).top(px(12.0 + 12.0 * k + if self.expanded { 21.0 } else { 18.0 })).w(px(tw)).overflow_hidden().whitespace_nowrap().text_ellipsis()
                    .font_family("Adwaita Sans").text_size(px(if self.expanded { 12.0 } else { 11.0 })).text_color(rgbh(0x9b9bab))
                    .child(if s.artist.is_empty() { "Ready".to_string() } else { s.artist.clone() }))
                .children(bars)
                .child(hair)
                // chevron
                .child(div().id("chev").absolute().left(px(pw - 20.0 - 30.0)).top(px(22.)).size(px(30.)).rounded_full().opacity(k).cursor_pointer()
                    .hover(|d| d.bg(rgba(0xffffff22))).flex().items_center().justify_center()
                    .on_click(cx.listener(|this, _, window, cx| if this.expanded { this.toggle(window, cx) }))
                    .child(ico("i/up", 24.0, rgbh(0x9b9bab))))
                .children(body)
                .children(menu))
    }
}

fn rbtn(id: &'static str, x: f32, y: f32, size: f32, primary: bool, icon: Svg, on: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Stateful<Div> {
    div().id(id).absolute().left(px(x)).top(px(y)).size(px(size)).rounded_full().cursor_pointer().flex().items_center().justify_center()
        .bg(if primary { rgbh(0xf6f6fa) } else { rgba(0xffffff00) })
        .hover(move |d| if primary { d.bg(rgbh(0xffffff)) } else { d.bg(rgba(0xffffff22)) })
        .on_click(on).child(icon)
}

fn main() {
    Application::new().with_assets(Assets).run(|cx: &mut App| {
        let opts = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds { origin: point(px(env_f32("NEW4_ISLAND_X", 791.)), px(env_f32("NEW4_ISLAND_Y", 46.))), size: size(px(338.), px(76.)) })),
            titlebar: Some(TitlebarOptions { title: Some("New4 Media Island".into()), appears_transparent: true, traffic_light_position: None }), kind: WindowKind::Floating, is_resizable: false, is_movable: false,
            window_background: WindowBackgroundAppearance::Transparent, window_decorations: Some(WindowDecorations::Client),
            app_id: Some("new4-island".into()), focus: false, ..Default::default()
        };
        cx.open_window(opts, |_, cx| {
            let view = cx.new(|_| Island { s: Snap::default(), expanded: false, k: 0.0, spin: 0.0, rim: rim_image(338, 76, 27.0, 0.0, 0.9, false), art: None, last_art: "\0".into(), seek_drag: None, vol_drag: None, menu: false, hover: false, gen: 0 });
            // poller
            let this = view.downgrade();
            cx.spawn(async move |cx| loop {
                let snap = cx.background_executor().spawn(async { fetch() }).await;
                if let Some(sn) = snap {
                    let art = { let url = sn.art.clone(); let changed = this.update(cx, |s, _| s.last_art != url).unwrap_or(false);
                        if changed && !url.is_empty() { Some(cx.background_executor().spawn(async move { load_art(&url) }).await) } else { None } };
                    if this.update(cx, |s, cx| {
                        let keep_seek = s.seek_drag; let keep_vol = s.vol_drag;
                        let url = sn.art.clone();
                        s.s = sn; if let Some(v) = keep_seek { s.s.position = v; } if let Some(v) = keep_vol { s.s.volume = v; }
                        if s.last_art != url { s.last_art = url.clone(); s.art = art.flatten(); if url.is_empty() { s.art = None; } }
                        cx.notify();
                    }).is_err() { break; }
                }
                cx.background_executor().timer(Duration::from_millis(1100)).await;
            }).detach();
            // animation clock: spin + local position tick + rim raster while playing
            let this = view.downgrade();
            cx.spawn(async move |cx| loop {
                cx.background_executor().timer(Duration::from_millis(50)).await;
                if this.update(cx, |s, cx| {
                    if s.s.playing {
                        s.spin = (s.spin + 4.5) % 360.0;
                        if s.seek_drag.is_none() { s.s.position = (s.s.position + 0.05).min(s.s.length.max(0.0)); }
                        let (w, h) = (338.0 + 130.0 * s.k, 76.0 + 198.0 * s.k);
                        s.rim = rim_image(w as u32, h as u32, 27.0 + 3.0 * s.k, s.spin, 0.9, true);
                        cx.notify();
                    }
                }).is_err() { break; }
            }).detach();
            view
        }).unwrap();
        cx.activate(false);
    });
}
