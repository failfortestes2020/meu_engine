use std::{env, fs};
use fontdue::{Font, FontSettings};
use minifb::{Key, KeyRepeat, Window, WindowOptions};

#[derive(Debug, Clone)]
enum Node { Text(String), Element { tag: String, style: String, children: Vec<Node> } }

fn parse_html(source: &str) -> Node {
    let mut pos = 0;
    Node::Element { tag: "document".into(), style: String::new(), children: parse_nodes(source, &mut pos, None) }
}
fn parse_nodes(src: &str, pos: &mut usize, closing: Option<&str>) -> Vec<Node> {
    let b = src.as_bytes();
    let mut nodes = Vec::new();
    while *pos < b.len() {
        if b[*pos..].starts_with(b"<!--") {
            *pos += 4;
            while *pos < b.len() && !b[*pos..].starts_with(b"-->") { *pos += 1; }
            *pos = (*pos + 3).min(b.len());
            continue;
        }
        if b[*pos..].starts_with(b"</") {
            *pos += 2;
            let start = *pos;
            while *pos < b.len() && is_name(b[*pos]) { *pos += 1; }
            let tag = src[start..*pos].to_ascii_lowercase();
            while *pos < b.len() && b[*pos] != b'>' { *pos += 1; }
            if *pos < b.len() { *pos += 1; }
            if closing == Some(tag.as_str()) { break; }
            continue;
        }
        if b[*pos] == b'<' {
            *pos += 1;
            if *pos >= b.len() { break; }
            if b[*pos] == b'!' || b[*pos] == b'?' {
                while *pos < b.len() && b[*pos] != b'>' { *pos += 1; }
                if *pos < b.len() { *pos += 1; }
                continue;
            }
            let start = *pos;
            while *pos < b.len() && is_name(b[*pos]) { *pos += 1; }
            if start == *pos { while *pos < b.len() && b[*pos] != 62 { *pos += 1; } if *pos < b.len() { *pos += 1; } continue; }
            let tag = src[start..*pos].to_ascii_lowercase();
            let attr_start = *pos;
            let mut quote = None;
            while *pos < b.len() {
                let c = b[*pos];
                if let Some(q) = quote { if c == q { quote = None; } }
                else if c == b'\'' || c == b'"' { quote = Some(c); }
                else if c == b'>' { break; }
                *pos += 1;
            }
            let attrs = &src[attr_start..*pos];
            let style = extract_style(attrs);
            let self_close = attrs.trim_end().ends_with('/');
            if *pos < b.len() { *pos += 1; }
            let void = matches!(tag.as_str(), "br" | "hr" | "img" | "meta" | "link" | "input" | "wbr");
            let children = if self_close || void { vec![] } else { parse_nodes(src, pos, Some(&tag)) };
            nodes.push(Node::Element { tag, style, children });
        } else {
            let start = *pos;
            while *pos < b.len() && b[*pos] != b'<' { *pos += 1; }
            if let Some(t) = src.get(start..*pos) { if !t.trim().is_empty() { nodes.push(Node::Text(decode_entities(t))); } }
        }
    }
    nodes
}
fn extract_style(attrs: &str) -> String {
    let lower = attrs.to_ascii_lowercase();
    if let Some(p) = lower.find("style=") {
        let rest = attrs[p + 6..].trim_start();
        if let Some(q) = rest.chars().next() {
            if q == '\'' || q == '"' { return rest[1..].split(q).next().unwrap_or("").to_string(); }
        }
    }
    String::new()
}
fn is_name(c: u8) -> bool { c.is_ascii_alphanumeric() || c == b'-' || c == b':' }
fn decode_entities(t: &str) -> String { t.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&amp;", "&").replace("&nbsp;", " ") }
fn color(s: &str) -> Option<u32> {
    let v = s.trim().to_ascii_lowercase();
    match v.as_str() {
        "white" => Some(0xffffff), "black" => Some(0), "red" => Some(0xff5555),
        "blue" => Some(0x4488ff), "green" => Some(0x33cc88), "yellow" => Some(0xffff55),
        _ if v.starts_with('#') && v.len() == 7 => u32::from_str_radix(&v[1..], 16).ok(),
        _ if v.starts_with('#') && v.len() == 4 => {
            let h: Vec<char> = v[1..].chars().collect();
            let full = format!("{}{}{}{}{}{}", h[0], h[0], h[1], h[1], h[2], h[2]);
            u32::from_str_radix(&full, 16).ok()
        }
        _ => None,
    }
}
fn css_value<'a>(style: &'a str, name: &str) -> Option<&'a str> {
    style.split(';').filter_map(|part| part.split_once(':'))
        .find(|(key, _)| key.trim().eq_ignore_ascii_case(name)).map(|(_, v)| v.trim())
}
fn css_px(style: &str, name: &str) -> Option<i32> {
    css_value(style, name).and_then(|v| v.trim_end_matches("px").parse::<f32>().ok()).map(|v| v as i32)
}
#[derive(Clone, Copy)]
struct TextStyle { size: i32, color: u32, bold: bool }
struct Renderer { width: usize, height: usize, pixels: Vec<u32>, y: i32, scroll: i32, bottom: i32 }
impl Renderer {
    fn new(width: usize, height: usize, scroll: i32) -> Self {
        Self { width, height, pixels: vec![0x0b1120; width * height], y: 35, scroll, bottom: 0 }
    }
    fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: u32) {
        let x0 = x.max(0) as usize;
        let y0 = (y - self.scroll).max(0) as usize;
        let x1 = (x + w).max(0).min(self.width as i32) as usize;
        let y1 = (y + h - self.scroll).max(0).min(self.height as i32) as usize;
        for py in y0..y1 { for px in x0..x1 { self.pixels[py * self.width + px] = c; } }
    }
    fn glyph(&mut self, font: &Font, x: i32, y: i32, ch: char, size: f32, color: u32) -> i32 {
        let (m, bitmap) = font.rasterize(ch, size);
        let left = x + m.xmin;
        let top = y + (size * 0.85) as i32 - m.ymin - m.height as i32;
        for py in 0..m.height {
            for px in 0..m.width {
                let alpha = bitmap[py * m.width + px] as u32;
                if alpha == 0 { continue; }
                let sx = left + px as i32;
                let sy = top + py as i32 - self.scroll;
                if sx < 0 || sy < 0 || sx >= self.width as i32 || sy >= self.height as i32 { continue; }
                let idx = sy as usize * self.width + sx as usize;
                let bg = self.pixels[idx];
                let blend = |shift: u32| {
                    let fg = (color >> shift) & 255;
                    let back = (bg >> shift) & 255;
                    (fg * alpha + back * (255 - alpha)) / 255
                };
                self.pixels[idx] = (blend(16) << 16) | (blend(8) << 8) | blend(0);
            }
        }
        m.advance_width.ceil() as i32
    }
    fn text(&mut self, font: &Font, text: &str, x: i32, style: TextStyle) {
        let size = style.size.max(10) as f32;
        let line_height = (size * 1.5).ceil() as i32;
        let max_x = self.width as i32 - 40;
        let mut cursor = x;
        for word in text.split_whitespace() {
            let word_width: i32 = word.chars().map(|ch| font.metrics(ch, size).advance_width.ceil() as i32).sum();
            if cursor > x && cursor + word_width > max_x { self.y += line_height; cursor = x; }
            for ch in word.chars() {
                let advance = font.metrics(ch, size).advance_width.ceil() as i32;
                if cursor > x && cursor + advance > max_x { self.y += line_height; cursor = x; }
                self.glyph(font, cursor, self.y, ch, size, style.color);
                if style.bold { self.glyph(font, cursor + 1, self.y, ch, size, style.color); }
                cursor += advance;
            }
            cursor += font.metrics(' ', size).advance_width.ceil() as i32;
        }
        self.y += line_height;
        self.bottom = self.bottom.max(self.y);
    }
    fn paint(&mut self, font: &Font, node: &Node, inherited: TextStyle, hidden: bool, depth: usize) {
        match node {
            Node::Text(t) if !hidden => self.text(font, t, 40 + (depth.min(3) as i32 * 10), inherited),
            Node::Text(_) => (),
            Node::Element { tag, style, children } => {
                if hidden || matches!(tag.as_str(), "head" | "script" | "style" | "title" | "meta") { return; }
                if tag == "br" { self.y += 20; return; }
                if tag == "hr" { self.rect(40, self.y + 8, self.width as i32 - 80, 1, 0x334155); self.y += 25; return; }
                let mut s = inherited;
                match tag.as_str() {
                    "h1" => { s.size = 32; s.bold = true; s.color = 0xf8fafc; },
                    "h2" => { s.size = 24; s.bold = true; s.color = 0xf8fafc; },
                    "h3" => { s.size = 16; s.bold = true; s.color = 0xf8fafc; },
                    "strong" | "b" => s.bold = true,
                    "a" => s.color = 0x60a5fa,
                    _ => (),
                }
                if let Some(v) = css_value(style, "color").and_then(color) { s.color = v; }
                if let Some(v) = css_px(style, "font-size") { s.size = v.clamp(8, 80); }
                if css_value(style, "font-weight") == Some("bold") { s.bold = true; }
                if css_value(style, "display") == Some("none") { return; }
                let block = matches!(tag.as_str(), "p" | "div" | "section" | "article" | "h1" | "h2" | "h3" | "ul" | "li");
                if block { self.y += css_px(style, "margin-top").unwrap_or(6).clamp(0, 100); }
                if let Some(bg) = css_value(style, "background-color").and_then(color) {
                    self.rect(30, self.y, self.width as i32 - 60, 35, bg);
                }
                let next_depth = if matches!(tag.as_str(), "ul" | "li") { depth + 1 } else { depth };
                for child in children { self.paint(font, child, s, false, next_depth); }
                if block { self.y += css_px(style, "margin-bottom").unwrap_or(5).clamp(0, 100); }
                self.bottom = self.bottom.max(self.y);
            }
        }
    }
}
#[cfg(windows)]
mod win {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetSystemMetrics(index: i32) -> i32;
        fn SetProcessDPIAware() -> i32;
        fn FindWindowW(class: *const u16, title: *const u16) -> *mut std::ffi::c_void;
        fn ShowWindow(hwnd: *mut std::ffi::c_void, cmd: i32) -> i32;
    }
    pub fn dpi_awareness() { unsafe { SetProcessDPIAware(); } }
    pub fn screen() -> (usize, usize) { unsafe { (GetSystemMetrics(0) as usize, GetSystemMetrics(1) as usize) } }
    pub fn maximize() {
        let title: Vec<u16> = "TODIOX Engine 0.2\0".encode_utf16().collect();
        unsafe { let hwnd = FindWindowW(std::ptr::null(), title.as_ptr()); if !hwnd.is_null() { ShowWindow(hwnd, 3); } }
    }
}
#[cfg(not(windows))]
mod win {
    pub fn dpi_awareness() {}
    pub fn screen() -> (usize, usize) { (1280, 720) }
    pub fn maximize() {}
}
fn make_window(fullscreen: bool) -> Result<Window, minifb::Error> {
    let (sw, sh) = win::screen();
    let opts = WindowOptions { resize: !fullscreen, borderless: fullscreen, ..WindowOptions::default() };
    let mut window = Window::new("TODIOX Engine 0.2", sw, sh, opts)?;
    window.set_target_fps(60);
    // Create the minifb backing surface at full display resolution before maximizing.
    // Resizing a smaller native window with Win32 ShowWindow left the backing surface stale.
    if !fullscreen { win::maximize(); }
    Ok(window)
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    win::dpi_awareness();
    let font_bytes = fs::read(r"C:\Windows\Fonts\segoeui.ttf")
        .or_else(|_| fs::read("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"))?;
    let font = Font::from_bytes(font_bytes, FontSettings::default())?;
    let input = env::args().nth(1).unwrap_or_else(|| "examples/welcome.html".into());
    let html = fs::read_to_string(&input)?;
    let dom = parse_html(&html);
    let mut fullscreen = false;
    let mut window = make_window(fullscreen)?;
    let mut scroll = 0_i32;
    while window.is_open() && !window.is_key_down(Key::Escape) {
        if window.is_key_pressed(Key::F11, KeyRepeat::No) {
            fullscreen = !fullscreen;
            drop(window);
            window = make_window(fullscreen)?;
        }
        let (w, h) = window.get_size();
        if w == 0 || h == 0 { window.update(); continue; }
        let mut renderer = Renderer::new(w, h, scroll);
        renderer.paint(&font, &dom, TextStyle { size: 16, color: 0xcbd5e1, bold: false }, false, 0);
        let max_scroll = (renderer.bottom + 60 - h as i32).max(0);
        let wheel = window.get_scroll_wheel().map(|(_, y)| y).unwrap_or(0.0);
        if wheel != 0.0 { scroll -= (wheel * 65.0) as i32; }
        if window.is_key_down(Key::Down) || window.is_key_down(Key::PageDown) { scroll += 18; }
        if window.is_key_down(Key::Up) || window.is_key_down(Key::PageUp) { scroll -= 18; }
        if window.is_key_pressed(Key::Home, KeyRepeat::No) { scroll = 0; }
        if window.is_key_pressed(Key::End, KeyRepeat::No) { scroll = max_scroll; }
        scroll = scroll.clamp(0, max_scroll);
        if max_scroll > 0 {
            let bar_h = ((h as f32 * h as f32 / (max_scroll + h as i32) as f32) as i32).max(30);
            let bar_y = ((h as i32 - bar_h) as f32 * scroll as f32 / max_scroll as f32) as i32;
            renderer.rect(w as i32 - 6, scroll + bar_y, 4, bar_h, 0x475569);
        }
        window.update_with_buffer(&renderer.pixels, w, h)?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn nested_html() { let d = parse_html("<h1>Ola</h1><p>Mundo</p>"); assert!(format!("{d:?}").contains("Mundo")); }
    #[test] fn entities() { assert_eq!(decode_entities("A &amp; B"), "A & B"); }
    #[test] fn styles() { assert_eq!(extract_style("class='x' style=\"color: red\""), "color: red"); }
}
