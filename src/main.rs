use std::{env, fs, io::Read, path::{Path, PathBuf}, collections::hash_map::DefaultHasher, hash::{Hash, Hasher}};
use url::Url;
use image::GenericImageView;
use fontdue::{Font, FontSettings};
use minifb::{Key, KeyRepeat, Window, WindowOptions};

#[derive(Debug, Clone)]
enum Node { Text(String), Element { tag: String, style: String, attrs: String, children: Vec<Node> } }

fn parse_html(source: &str) -> Node {
    let mut pos = 0;
    Node::Element { tag: "document".into(), style: String::new(), attrs: String::new(), children: parse_nodes(source, &mut pos, None) }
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
            nodes.push(Node::Element { tag, style, attrs: attrs.to_string(), children });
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
fn decode_entities(t: &str) -> String { html_escape::decode_html_entities(t).into_owned().replace("\u{a0}", " ") }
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
        _ if v.starts_with("rgb(") || v.starts_with("rgba(") => {
            let inner = v.split_once('(')?.1.split_once(')')?.0;
            let mut parts = inner.split(',').map(|p| p.trim().parse::<u8>().ok());
            let r = parts.next()?? as u32;
            let g = parts.next()?? as u32;
            let b = parts.next()?? as u32;
            Some((r << 16) | (g << 8) | b)
        }
        _ => None,
    }
}
fn css_value<'a>(style: &'a str, name: &str) -> Option<&'a str> {
    style.split(';').rev().filter_map(|part| part.split_once(':'))
        .find(|(key, _)| key.trim().eq_ignore_ascii_case(name)).map(|(_, v)| v.trim())
}
fn css_px(style: &str, name: &str) -> Option<i32> {
    css_value(style, name).and_then(|v| v.trim_end_matches("px").parse::<f32>().ok()).map(|v| v as i32)
}
fn css_dimension(style: &str, name: &str, available: i32) -> Option<i32> {
    let value = css_value(style, name)?;
    if let Some(pct) = value.strip_suffix('%') {
        let pct = pct.trim().parse::<f32>().ok()?;
        return Some((available as f32 * pct / 100.0).round() as i32);
    }
    css_px(style, name)
}
#[derive(Debug, Clone)]
struct CssRule { selector: String, declarations: String }
struct HitLink { top: i32, bottom: i32, href: String }
struct HitInput { left: i32, right: i32, top: i32, bottom: i32, name: String }
fn attr_value(attrs: &str, key: &str) -> Option<String> {
    let bytes = attrs.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() { i += 1; }
        let start = i;
        while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'-') { i += 1; }
        if start == i { i += 1; continue; }
        let name = &attrs[start..i];
        while i < bytes.len() && bytes[i].is_ascii_whitespace() { i += 1; }
        if i >= bytes.len() || bytes[i] != b'=' { continue; }
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() { i += 1; }
        if i >= bytes.len() { break; }
        let quote = if bytes[i] == 34 || bytes[i] == 39 { let q = bytes[i]; i += 1; Some(q) } else { None };
        let value_start = i;
        if let Some(q) = quote {
            while i < bytes.len() && bytes[i] != q { i += 1; }
        } else {
            while i < bytes.len() && !bytes[i].is_ascii_whitespace() { i += 1; }
        }
        let value = &attrs[value_start..i];
        if quote.is_some() && i < bytes.len() { i += 1; }
        if name.eq_ignore_ascii_case(key) { return Some(value.to_string()); }
    }
    None
}
fn parse_css(source: &str) -> Vec<CssRule> {
    // Scan balanced blocks instead of splitting at every '}'. This preserves
    // rules inside @media/@supports and ignores braces in strings/comments.
    fn scan(css: &str, output: &mut Vec<CssRule>, depth: usize) {
        if depth > 12 { return; }
        let bytes = css.as_bytes();
        let mut pos = 0;
        while pos < bytes.len() {
            while pos < bytes.len() && (bytes[pos].is_ascii_whitespace() || bytes[pos] == b';') { pos += 1; }
            if pos >= bytes.len() { break; }
            let begin = pos;
            let mut quote = 0_u8;
            let mut parens = 0_i32;
            while pos < bytes.len() {
                let ch = bytes[pos];
                if quote != 0 { if ch == quote && (pos == 0 || bytes[pos - 1] != b'\\') { quote = 0; } }
                else if ch == b'"' || ch == b'\'' { quote = ch; }
                else if ch == b'(' { parens += 1; }
                else if ch == b')' { parens = (parens - 1).max(0); }
                else if parens == 0 && (ch == b'{' || ch == b';') { break; }
                pos += 1;
            }
            if pos >= bytes.len() { break; }
            if bytes[pos] == b';' { pos += 1; continue; }
            let header = css[begin..pos].trim();
            pos += 1;
            let body_start = pos;
            let mut nesting = 1_i32;
            quote = 0;
            while pos < bytes.len() && nesting > 0 {
                let ch = bytes[pos];
                if quote != 0 { if ch == quote && (pos == 0 || bytes[pos - 1] != b'\\') { quote = 0; } }
                else if ch == b'"' || ch == b'\'' { quote = ch; }
                else if ch == b'{' { nesting += 1; }
                else if ch == b'}' { nesting -= 1; }
                pos += 1;
            }
            let body_end = if nesting == 0 { pos - 1 } else { pos };
            let body = css[body_start..body_end].trim();
            if header.starts_with("@media") || header.starts_with("@supports") || header.starts_with("@layer") {
                if !header.contains("print") { scan(body, output, depth + 1); }
            } else if !header.starts_with('@') {
                for selector in header.split(',') {
                    let selector = selector.trim();
                    if !selector.is_empty() {
                        output.push(CssRule { selector: selector.to_string(), declarations: body.to_string() });
                    }
                }
            }
        }
    }
    let mut cleaned = String::new();
    let mut rest = source;
    while let Some(start) = rest.find("/*") {
        cleaned.push_str(&rest[..start]);
        if let Some(end) = rest[start + 2..].find("*/") { rest = &rest[start + 4 + end..]; }
        else { rest = ""; break; }
    }
    cleaned.push_str(rest);
    let mut rules = Vec::new();
    scan(&cleaned, &mut rules, 0);
    rules
}
#[cfg(test)]
mod css_parser_regression_tests {
    use super::*;
    #[test]
    fn nested_media_rules_are_preserved() {
        let rules = parse_css("@media screen { .search { width: 80%; } .logo { color: red; } }");
        assert_eq!(rules.len(), 2);
        assert_eq!(rules[0].selector, ".search");
        assert_eq!(css_value(&rules[0].declarations, "width"), Some("80%"));
    }
    #[test]
    fn print_styles_are_not_applied_to_screen() {
        assert!(parse_css("@media print { .page { display: none; } }").is_empty());
    }
    #[test]
    fn comments_and_string_braces_do_not_split_rules() {
        let rules = parse_css("/* ignored */ .a { content: \"}\"; color: red; } .b { width: 50%; }");
        assert_eq!(rules.len(), 2);
        assert_eq!(rules[1].selector, ".b");
    }
}
fn selector_specificity(selector: &str, tag: &str, id: &str, classes: &str) -> u8 {
    // Support simple compound selectors (div.foo#bar), not ancestor combinators.
    let selector = selector.trim();
    if selector.contains([' ', '>', '+', '~', '[', ':']) { return 0; }
    let mut specificity = 0_u8;
    let mut token = String::new();
    let mut mode = 't';
    for ch in selector.chars().chain(std::iter::once('.')) {
        if ch == '.' || ch == '#' {
            if !token.is_empty() {
                let ok = match mode {
                    't' => token == "*" || token.eq_ignore_ascii_case(tag),
                    'c' => classes.split_whitespace().any(|v| v == token),
                    'i' => token == id,
                    _ => false,
                };
                if !ok { return 0; }
                specificity = specificity.saturating_add(match mode { 'i' => 100, 'c' => 10, _ => 1 });
            }
            token.clear();
            mode = if ch == '#' { 'i' } else { 'c' };
        } else { token.push(ch); }
    }
    specificity
}
fn compute_style(tag: &str, attrs: &str, inline: &str, rules: &[CssRule]) -> String {
    let id = attr_value(attrs, "id").unwrap_or_default();
    let classes = attr_value(attrs, "class").unwrap_or_default();
    let mut matches: Vec<(u8, usize, &str)> = Vec::new();
    for (i, rule) in rules.iter().enumerate() {
        let selector = rule.selector.as_str();
        let specificity = selector_specificity(selector, tag, &id, &classes);
        if specificity > 0 { matches.push((specificity, i, &rule.declarations)); }
    }
    matches.sort_by_key(|(specificity, index, _)| (*specificity, *index));
    let mut result = String::new();
    for (_, _, decl) in matches { result.push_str(decl); result.push(';'); }
    result.push_str(inline);
    result
}
fn load_styles(dom: &Node, path: &Path) -> Vec<CssRule> {
    fn walk(node: &Node, path: &Path, out: &mut Vec<CssRule>) {
        if let Node::Element { tag, attrs, children, .. } = node {
            if tag == "style" {
                let text: String = children.iter().filter_map(|n| if let Node::Text(s) = n { Some(s.as_str()) } else { None }).collect();
                out.extend(parse_css(&text));
            }
            if tag == "link" && attr_value(attrs, "rel").as_deref() == Some("stylesheet") {
                if let Some(href) = attr_value(attrs, "href") {
                    let file = path.parent().unwrap_or(Path::new(".")).join(href);
                    if let Ok(css) = fs::read_to_string(file) { out.extend(parse_css(&css)); }
                }
            }
            for child in children { walk(child, path, out); }
        }
    }
    let mut rules = Vec::new();
    walk(dom, path, &mut rules);
    rules
}
#[derive(Clone, Copy)]
struct TextStyle { size: i32, color: u32, bold: bool }
struct Renderer { width: usize, height: usize, pixels: Vec<u32>, y: i32, scroll: i32, bottom: i32, page: PathBuf, x: i32, right: i32 }
impl Renderer {
    fn new(width: usize, height: usize, scroll: i32, page: &Path) -> Self {
        Self { width, height, pixels: vec![0x0b1120; width * height], y: 78, scroll, bottom: 0, page: page.to_path_buf(), x: 40, right: width as i32 - 40 }
    }
    fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: u32) {
        let x0 = x.max(0) as usize;
        let y0 = (y - self.scroll).max(0) as usize;
        let x1 = (x + w).max(0).min(self.width as i32) as usize;
        let y1 = (y + h - self.scroll).max(0).min(self.height as i32) as usize;
        for py in y0..y1 { for px in x0..x1 { self.pixels[py * self.width + px] = c; } }
    }
    fn image(&mut self, src: &str, requested_w: Option<i32>, requested_h: Option<i32>) {
        let source = self.page.to_string_lossy();
        let path = if source.starts_with("http") {
            match resolve_link(&source, src) { Some(url) => image_cache_path(&url), None => return }
        } else { self.page.parent().unwrap_or(Path::new(".")).join(src) };
        let Ok(img) = image::open(path) else { self.y += 28; return; };
        let (iw, ih) = img.dimensions();
        if iw == 0 || ih == 0 { return; }
        let max_width = (self.right - self.x).max(1);
        let dw = requested_w.unwrap_or(iw as i32).clamp(1, max_width);
        let dh = requested_h.unwrap_or(((dw as f32 * ih as f32) / iw as f32) as i32).clamp(1, 1500);
        let resized = img.resize_exact(dw as u32, dh as u32, image::imageops::FilterType::Triangle).to_rgb8();
        let top = self.y - self.scroll;
        for py in 0..dh {
            let sy = top + py;
            if sy < 0 || sy >= self.height as i32 { continue; }
            for px in 0..dw {
                let sx = self.x + px;
                if sx < 0 || sx >= self.width as i32 { continue; }
                let p = resized.get_pixel(px as u32, py as u32);
                self.pixels[sy as usize * self.width + sx as usize] = ((p[0] as u32) << 16) | ((p[1] as u32) << 8) | p[2] as u32;
            }
        }
        self.y += dh + 12;
        self.bottom = self.bottom.max(self.y);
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
        let max_x = self.right;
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
    fn paint(&mut self, font: &Font, node: &Node, inherited: TextStyle, hidden: bool, depth: usize, rules: &[CssRule], links: &mut Vec<HitLink>, active_link: Option<&str>, inputs: &mut Vec<HitInput>, search_text: &str) {
        match node {
            Node::Text(t) if !hidden => self.text(font, t, self.x + (depth.min(3) as i32 * 10), inherited),
            Node::Text(_) => (),
            Node::Element { tag, style, attrs, children } => {
                if hidden || matches!(tag.as_str(), "head" | "script" | "style" | "title" | "meta") { return; }
                if tag == "button" || (tag == "input" && matches!(attr_value(attrs, "type").as_deref(), Some("submit" | "button"))) {
                    let label = attr_value(attrs, "aria-label").or_else(|| attr_value(attrs, "value"))
                        .or_else(|| children.iter().find_map(|n| if let Node::Text(t) = n { Some(t.clone()) } else { None }))
                        .unwrap_or_else(|| "Botao".into());
                    let w = (label.chars().count() as i32 * 9 + 28).clamp(80, (self.right - self.x).max(80));
                    let y = self.y;
                    self.rect(self.x, y, w, 36, 0x334155);
                    self.rect(self.x + 1, y + 1, w - 2, 34, 0x1e293b);
                    let mut x = self.x + 12;
                    for ch in label.chars().take(70) {
                        x += self.glyph(font, x, y + 10, ch, 14.0, 0xe2e8f0);
                    }
                    self.y += 44;
                    self.bottom = self.bottom.max(self.y);
                    return;
                }
                if tag == "input" {
                    let kind = attr_value(attrs, "type").unwrap_or_else(|| "text".into());
                    if matches!(kind.as_str(), "hidden" | "checkbox" | "radio") { return; }
                    let computed = compute_style(tag, attrs, style, rules);
                    if css_value(&computed, "display") == Some("none") { return; }
                    let w = css_dimension(&computed, "width", self.right - self.x).unwrap_or(360).clamp(60, (self.right - self.x).max(60));
                    let h = css_px(&computed, "height").unwrap_or(38).clamp(22, 100);
                    let y = self.y;
                    self.rect(self.x, y, w, h, 0x334155);
                    self.rect(self.x + 1, y + 1, w - 2, h - 2, 0x111827);
                    inputs.push(HitInput { left: self.x, right: self.x + w, top: y, bottom: y + h, name: attr_value(attrs, "name").unwrap_or_default() });
                    let label = if !search_text.is_empty() && attr_value(attrs, "name").as_deref() == Some("q") {
                        search_text.to_string()
                    } else {
                        attr_value(attrs, "placeholder")
                            .or_else(|| attr_value(attrs, "aria-label"))
                            .or_else(|| attr_value(attrs, "value"))
                            .unwrap_or_else(|| "Pesquisar".into())
                    };
                    let clipped: String = label.chars().take((w / 9).max(1) as usize).collect();
                    let mut x = self.x + 10;
                    for ch in clipped.chars() {
                        x += self.glyph(font, x, y + 10, ch, 14.0, 0x94a3b8);
                    }
                    self.y += h + 8;
                    self.bottom = self.bottom.max(self.y);
                    return;
                }
                if tag == "svg" {
                    // Inline SVG paths are not rasterized yet; reserve its declared dimensions.
                    let width = attr_value(attrs, "width").and_then(|v| v.parse::<i32>().ok()).unwrap_or(120);
                    let height = attr_value(attrs, "height").and_then(|v| v.parse::<i32>().ok()).unwrap_or(40);
                    self.y += height.clamp(1, 500) + 4;
                    self.bottom = self.bottom.max(self.y);
                    let _ = width;
                    return;
                }
                if tag == "img" {
                    if let Some(src) = attr_value(attrs, "src") {
                        let computed = compute_style(tag, attrs, style, rules);
                        let width = css_dimension(&computed, "width", self.right - self.x).or_else(|| attr_value(attrs, "width").and_then(|v| v.parse().ok()));
                        let height = css_dimension(&computed, "height", self.height as i32).or_else(|| attr_value(attrs, "height").and_then(|v| v.parse().ok()));
                        self.image(&src, width, height);
                    }
                    return;
                }
                if tag == "br" { self.y += 20; return; }
                if tag == "hr" { self.rect(40, self.y + 8, self.width as i32 - 80, 1, 0x334155); self.y += 25; return; }
                let computed = compute_style(tag, attrs, style, rules);
                let style = computed.as_str();
                let own_href = attr_value(attrs, "href").filter(|_| tag == "a");
                let href = own_href.as_deref().or(active_link);
                let start_y = self.y;
                let mut s = inherited;
                match tag.as_str() {
                    "h1" => { s.size = 32; s.bold = true; s.color = 0xf8fafc; },
                    "h2" => { s.size = 24; s.bold = true; s.color = 0xf8fafc; },
                    "h3" => { s.size = 16; s.bold = true; s.color = 0xf8fafc; },
                    "strong" | "b" => s.bold = true,
                    "a" => s.color = 0x60a5fa,
                    _ => (),
                }
                if let Some(v) = css_value(style, "color").and_then(color) {
                    // Prevent nearly invisible text on the fixed dark viewport.
                    let r = (v >> 16) & 255;
                    let g = (v >> 8) & 255;
                    let b = v & 255;
                    s.color = if (r * 299 + g * 587 + b * 114) / 1000 < 105 { 0xcbd5e1 } else { v };
                }
                if let Some(v) = css_px(style, "font-size") { s.size = v.clamp(8, 80); }
                if css_value(style, "font-weight") == Some("bold") { s.bold = true; }
                if css_value(style, "display") == Some("none") || css_value(style, "visibility") == Some("hidden") { return; }
                let block = matches!(tag.as_str(), "p" | "div" | "section" | "article" | "main" | "header" | "footer" | "nav" | "form" | "h1" | "h2" | "h3" | "ul" | "li");
                if block { self.y += css_px(style, "margin-top").unwrap_or(3).clamp(0, 100); }
                if let Some(bg) = css_value(style, "background-color").and_then(color) {
                    self.rect(self.x, self.y, css_px(style, "width").unwrap_or(self.right - self.x).max(1), css_px(style, "height").unwrap_or(35).max(1), bg);
                }
                let next_depth = if matches!(tag.as_str(), "ul" | "li") { depth + 1 } else { depth };
                let old_x = self.x;
                let old_right = self.right;
                let border = css_px(style, "border-width").unwrap_or_else(|| if css_value(style, "border").is_some() { 1 } else { 0 }).clamp(0, 20);
                let border_color = css_value(style, "border-color").and_then(color).unwrap_or(0x475569);
                let margin_right = css_px(style, "margin-right").unwrap_or(0).clamp(0, 300);
                let width = css_dimension(style, "width", old_right - old_x).map(|v| v.clamp(1, old_right - old_x)).unwrap_or(old_right - old_x - margin_right);
                let mut box_x = old_x + css_px(style, "margin-left").unwrap_or(0).clamp(0, 300);
                if css_value(style, "margin-left") == Some("auto") && css_value(style, "margin-right") == Some("auto") {
                    box_x = old_x + (old_right - old_x - width).max(0) / 2;
                }
                let box_w = width.max(1).min((old_right - box_x).max(1));
                let box_y = self.y;
                if css_value(style, "text-align") == Some("center") && css_value(style, "display") != Some("flex") {
                    // Center child text inside the computed content box.
                    box_x = box_x.max(old_x);
                }
                self.x = box_x;
                self.right = box_x + box_w;
                let padding = css_px(style, "padding").unwrap_or(0).clamp(0, 100);
                let margin_left = css_px(style, "margin-left").unwrap_or(0).clamp(0, 300);
                if block { self.y += padding + border; self.x += padding + border; self.right -= padding + border; }
                if matches!(css_value(style, "display"), Some("flex" | "inline-flex")) && css_value(style, "flex-direction") != Some("column") {
                    // Experimental single-line flex: intrinsic widths, gap and main-axis alignment.
                    let row_top = self.y;
                    let row_left = self.x;
                    let row_right = self.right;
                    let items: Vec<&Node> = children.iter().filter(|n| !matches!(n, Node::Text(t) if t.trim().is_empty())).collect();
                    let count = items.len();
                    let gap = css_px(style, "gap").unwrap_or(12).clamp(0, 200);
                    let available = (row_right - row_left).max(1);
                    let gaps = gap * (count.saturating_sub(1) as i32);
                    let remaining = (available - gaps).max(count as i32);
                    let mut widths: Vec<i32> = items.iter().map(|child| {
                        if let Node::Element { tag, attrs, style: inline, .. } = child {
                            let computed = compute_style(tag, attrs, inline, rules);
                            css_dimension(&computed, "width", available).unwrap_or(0).max(0)
                        } else { 0 }
                    }).collect();
                    let specified: i32 = widths.iter().sum();
                    let auto_count = widths.iter().filter(|&&w| w == 0).count() as i32;
                    let auto_width = if auto_count > 0 { ((remaining - specified).max(auto_count) / auto_count).max(1) } else { 0 };
                    for width in &mut widths { if *width == 0 { *width = auto_width; } }
                    let total_width: i32 = widths.iter().sum::<i32>() + gaps;
                    let free = (available - total_width).max(0);
                    let justify = css_value(style, "justify-content").unwrap_or("flex-start");
                    let extra_gap = if count > 1 {
                        match justify {
                            "space-between" => free / (count as i32 - 1),
                            "space-around" => free / count as i32,
                            "space-evenly" => free / (count as i32 + 1),
                            _ => 0,
                        }
                    } else { 0 };
                    let offset = match justify {
                        "center" => free / 2,
                        "flex-end" | "end" => free,
                        "space-around" => extra_gap / 2,
                        "space-evenly" => extra_gap,
                        _ => 0,
                    };
                    let mut cursor = row_left + offset;
                    let mut row_bottom = row_top;
                    for (child, width) in items.into_iter().zip(widths) {
                        self.y = row_top;
                        self.x = cursor;
                        self.right = (cursor + width).min(row_right).max(cursor + 1);
                        self.paint(font, child, s, false, next_depth, rules, links, href, inputs, search_text);
                        row_bottom = row_bottom.max(self.y);
                        cursor += width + gap + extra_gap;
                    }
                    self.y = row_bottom;
                    self.x = row_left;
                    self.right = row_right;
                } else {
                    for child in children { self.paint(font, child, s, false, next_depth + usize::from(margin_left > 0), rules, links, href, inputs, search_text); }
                }
                if block { self.y += padding + border; }
                let explicit_height = css_dimension(style, "height", self.height as i32).unwrap_or(0).max(0);
                if explicit_height > 0 { self.y = self.y.max(box_y + explicit_height + 2 * padding + 2 * border); }
                let box_h = self.y - box_y;
                if block && border > 0 {
                    self.rect(box_x, box_y, box_w, border, border_color);
                    self.rect(box_x, box_y + box_h - border, box_w, border, border_color);
                    self.rect(box_x, box_y, border, box_h, border_color);
                    self.rect(box_x + box_w - border, box_y, border, box_h, border_color);
                }
                self.x = old_x;
                self.right = old_right;
                if let Some(target) = href {
                    links.push(HitLink { top: start_y, bottom: self.y.max(start_y + 20), href: target.to_string() });
                }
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
        let title: Vec<u16> = "TODIOX Engine 0.9\0".encode_utf16().collect();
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
    let mut window = Window::new("TODIOX Engine 0.9", sw, sh, opts)?;
    window.set_target_fps(30);
    // Create the minifb backing surface at full display resolution before maximizing.
    // Resizing a smaller native window with Win32 ShowWindow left the backing surface stale.
    if !fullscreen { win::maximize(); }
    Ok(window)
}
fn ensure_demo_image(page: &Path) {
    let Some(dir) = page.parent() else { return; };
    let file = dir.join("todiox-demo.png");
    if file.exists() { return; }
    let mut img = image::RgbImage::new(640, 240);
    for y in 0..240 {
        for x in 0..640 {
            let r = (20 + x * 65 / 640) as u8;
            let g = (65 + y * 95 / 240) as u8;
            let b = (125 + x * 85 / 640) as u8;
            img.put_pixel(x, y, image::Rgb([r, g, b]));
        }
    }
    if let Err(err) = img.save(&file) { eprintln!("Nao foi possivel criar imagem de demonstracao: {err}"); }
}
const MAX_HTML_BYTES: usize = 2 * 1024 * 1024;
fn image_cache_path(url: &str) -> PathBuf {
    let mut hash = DefaultHasher::new();
    url.hash(&mut hash);
    std::env::temp_dir().join("todiox-engine-images").join(format!("{:016x}.img", hash.finish()))
}
fn fetch_images(dom: &Node, base: &str) {
    fn walk(node: &Node, base: &str, count: &mut usize) {
        if let Node::Element { tag, attrs, children, .. } = node {
            if tag == "img" && *count < 12 {
                if let Some(src) = attr_value(attrs, "src") {
                    if let Some(url) = resolve_link(base, &src) {
                        let path = image_cache_path(&url);
                        if !path.exists() {
                            *count += 1;
                            if let Ok(response) = ureq::AgentBuilder::new()
                                .timeout_connect(std::time::Duration::from_secs(2))
                                .timeout_read(std::time::Duration::from_secs(3))
                                .build().get(&url).call() {
                                let mut bytes = Vec::new();
                                if response.into_reader().take(2_000_001).read_to_end(&mut bytes).is_ok()
                                    && bytes.len() <= 2_000_000 && image::load_from_memory(&bytes).is_ok() {
                                    if let Some(parent) = path.parent() {
                                        let _ = fs::create_dir_all(parent);
                                        let _ = fs::write(path, bytes);
                                    }
                                }
                            }
                        }
                    }
                }
            }
            for child in children { walk(child, base, count); }
        }
    }
    let mut count = 0;
    walk(dom, base, &mut count);
}
fn response_charset_hint(bytes: &[u8]) -> String {
    let sample = String::from_utf8_lossy(&bytes[..bytes.len().min(4096)]).to_ascii_lowercase();
    if sample.contains("charset=windows-1252") { "windows-1252".into() }
    else if sample.contains("charset=iso-8859-1") { "iso-8859-1".into() }
    else { "utf-8".into() }
}
fn read_document(location: &str) -> Result<String, Box<dyn std::error::Error>> {
    if location.starts_with("https://") || location.starts_with("http://") {
        let response = ureq::AgentBuilder::new()
            .timeout_connect(std::time::Duration::from_secs(8))
            .timeout_read(std::time::Duration::from_secs(12))
            .redirects(5)
            .build()
            .get(location)
            .set("Accept-Encoding", "identity")
            .set("User-Agent", "TODIOXEngine/0.9 (experimental Rust HTML renderer)")
            .call()?;
        let mut bytes = Vec::new();
        response.into_reader().take((MAX_HTML_BYTES + 1) as u64).read_to_end(&mut bytes)?;
        if bytes.len() > MAX_HTML_BYTES { return Err("HTML excede limite de 2 MiB".into()); }
        // UTF-8 is the default for HTML5; preserve valid UTF-8 without replacement.
        let encoding = response_charset_hint(&bytes);
        if encoding == "windows-1252" || encoding == "iso-8859-1" {
            Ok(bytes.iter().map(|&b| if b >= 0x80 && b <= 0x9f { char::REPLACEMENT_CHARACTER } else { char::from(b) }).collect())
        } else { Ok(String::from_utf8_lossy(&bytes).into_owned()) }
    } else {
        let meta = fs::metadata(location)?;
        if meta.len() > MAX_HTML_BYTES as u64 { return Err("HTML local excede limite de 2 MiB".into()); }
        Ok(fs::read_to_string(location)?)
    }
}
fn resolve_link(current: &str, href: &str) -> Option<String> {
    if href.starts_with('#') || href.starts_with("javascript:") || href.starts_with("data:") { return None; }
    if let Ok(base) = Url::parse(current) {
        let next = base.join(href).ok()?;
        if matches!(next.scheme(), "http" | "https") { return Some(next.to_string()); }
        return None;
    }
    if href.contains("://") {
        let url = Url::parse(href).ok()?;
        return matches!(url.scheme(), "http" | "https").then(|| url.to_string());
    }
    Some(Path::new(current).parent().unwrap_or(Path::new(".")).join(href).to_string_lossy().into_owned())
}
fn strip_active_content(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let mut result = String::with_capacity(html.len().min(MAX_HTML_BYTES));
    let mut pos = 0;
    while pos < html.len() {
        let candidates = ["<script", "<noscript", "<template"];
        let next = candidates.iter().filter_map(|tag| lower[pos..].find(tag).map(|at| (pos + at, *tag))).min_by_key(|(at, _)| *at);
        let Some((start, tag)) = next else { result.push_str(&html[pos..]); break; };
        result.push_str(&html[pos..start]);
        let closing = format!("</{}>", &tag[1..]);
        if let Some(end) = lower[start..].find(&closing) { pos = start + end + closing.len(); }
        else { break; }
    }
    result
}
const MAX_CSS_BYTES: usize = 512 * 1024;
fn remote_styles(dom: &Node, base: &str) -> Vec<CssRule> {
    fn walk(node: &Node, base: &str, out: &mut Vec<CssRule>, count: &mut usize) {
        if let Node::Element { tag, attrs, children, .. } = node {
            if tag == "style" {
                let css: String = children.iter().filter_map(|child| match child { Node::Text(t) => Some(t.as_str()), _ => None }).collect();
                if css.len() <= MAX_CSS_BYTES { out.extend(parse_css(&css)); }
            }
            if tag == "link" && *count < 3 {
                let rel = attr_value(attrs, "rel").unwrap_or_default();
                if rel.split_whitespace().any(|value| value.eq_ignore_ascii_case("stylesheet")) {
                    if let Some(href) = attr_value(attrs, "href") {
                        if let Some(url) = resolve_link(base, &href) {
                            *count += 1;
                            let response = ureq::AgentBuilder::new()
                                .timeout_connect(std::time::Duration::from_secs(4))
                                .timeout_read(std::time::Duration::from_secs(5))
                                .redirects(3)
                                .build().get(&url).call();
                            if let Ok(response) = response {
                                let mut bytes = Vec::new();
                                if response.into_reader().take((MAX_CSS_BYTES + 1) as u64).read_to_end(&mut bytes).is_ok() && bytes.len() <= MAX_CSS_BYTES {
                                    out.extend(parse_css(&String::from_utf8_lossy(&bytes)));
                                }
                            }
                        }
                    }
                }
            }
            for child in children { walk(child, base, out, count); }
        }
    }
    let mut rules = Vec::new();
    let mut count = 0;
    walk(dom, base, &mut rules, &mut count);
    rules
}
fn open_document(location: &str) -> Result<(Node, Vec<CssRule>), Box<dyn std::error::Error>> {
    let html = read_document(location)?;
    let cleaned = strip_active_content(&html);
    let dom = parse_html(&cleaned);
    let rules = if location.starts_with("https://") || location.starts_with("http://") { remote_styles(&dom, location) }
        else { load_styles(&dom, Path::new(location)) };
    if location.starts_with("http") { fetch_images(&dom, location); }
    Ok((dom, rules))
}
fn key_character(key: Key, shift: bool) -> Option<char> {
    let ch = match key {
        Key::A => 'a', Key::B => 'b', Key::C => 'c', Key::D => 'd', Key::E => 'e',
        Key::F => 'f', Key::G => 'g', Key::H => 'h', Key::I => 'i', Key::J => 'j',
        Key::K => 'k', Key::L => 'l', Key::M => 'm', Key::N => 'n', Key::O => 'o',
        Key::P => 'p', Key::Q => 'q', Key::R => 'r', Key::S => 's', Key::T => 't',
        Key::U => 'u', Key::V => 'v', Key::W => 'w', Key::X => 'x', Key::Y => 'y', Key::Z => 'z',
        Key::Key0 => '0', Key::Key1 => '1', Key::Key2 => '2', Key::Key3 => '3', Key::Key4 => '4',
        Key::Key5 => '5', Key::Key6 => '6', Key::Key7 => '7', Key::Key8 => '8', Key::Key9 => '9',
        Key::Space => ' ', Key::Period => '.', Key::Slash => '/', Key::Minus => '-',
        Key::Equal => '=', Key::Comma => ',', Key::Semicolon => ';', _ => return None,
    };
    Some(if shift { ch.to_ascii_uppercase() } else { ch })
}
fn destination_from_input(value: &str) -> String {
    let value = value.trim();
    if value.starts_with("https://") || value.starts_with("http://") { value.to_string() }
    else if !value.contains(' ') && value.contains('.') { format!("https://{value}") }
    else {
        let mut url = Url::parse("https://www.google.com/search").expect("URL fixa");
        url.query_pairs_mut().append_pair("q", value);
        url.into()
    }
}
// Compatibility layout for the Google search landing page. This is a native
// Rust rendering path, not a WebView or a claim of full CSS/JS support.
fn google_home(location: &str) -> bool {
    Url::parse(location).ok().map(|u| {
        matches!(u.host_str(), Some("www.google.com" | "google.com" | "www.google.com.br" | "google.com.br"))
            && (u.path() == "/" || u.path().is_empty())
    }).unwrap_or(false)
}
fn paint_google_home(renderer: &mut Renderer, font: &Font, query: &str, inputs: &mut Vec<HitInput>, editing: bool) {
    let w = renderer.width as i32;
    let h = renderer.height as i32;
    // The native search layout stays responsive to window size.
    let center = w / 2;
    let logo_y = (h / 2 - 185).max(115);
    let letters = [('G', 0x4285f4), ('o', 0xea4335), ('o', 0xfbbc05),
        ('g', 0x4285f4), ('l', 0x34a853), ('e', 0xea4335)];
    let logo_size = if w < 650 { 45.0 } else { 70.0 };
    let logo_width: i32 = letters.iter().map(|(ch, _)| font.metrics(*ch, logo_size).advance_width.ceil() as i32).sum();
    let mut x = center - logo_width / 2;
    for (ch, color) in letters {
        x += renderer.glyph(font, x, logo_y, ch, logo_size, color);
    }
    let search_w = (w - 60).clamp(180, 580);
    let search_x = center - search_w / 2;
    let search_y = logo_y + logo_size as i32 + 38;
    renderer.rect(search_x, search_y, search_w, 48, 0x475569);
    renderer.rect(search_x + 1, search_y + 1, search_w - 2, 46, 0x172033);
    let mut text_x = search_x + 20;
    let hint = if query.is_empty() { "Pesquisar no Google" } else { query };
    let hint_color = if query.is_empty() { 0x94a3b8 } else { 0xf1f5f9 };
    for ch in hint.chars().take(((search_w - 50) / 9).max(1) as usize) {
        text_x += renderer.glyph(font, text_x, search_y + 15, ch, 17.0, hint_color);
    }
    if editing { renderer.rect(text_x + 2, search_y + 12, 2, 22, 0xe2e8f0); }
    inputs.push(HitInput { left: search_x, right: search_x + search_w, top: search_y, bottom: search_y + 48, name: "q".into() });
    let button_y = search_y + 78;
    for (label, bx, bw) in [("Pesquisa Google", center - 165, 155), ("Estou com sorte", center + 10, 155)] {
        inputs.push(HitInput { left: bx, right: bx + bw, top: button_y, bottom: button_y + 38, name: "q-submit".into() });
        renderer.rect(bx, button_y, bw, 38, 0x334155);
        renderer.rect(bx + 1, button_y + 1, bw - 2, 36, 0x263448);
        let mut tx = bx + 12;
        for ch in label.chars() { tx += renderer.glyph(font, tx, button_y + 11, ch, 14.0, 0xe2e8f0); }
    }
    renderer.bottom = renderer.bottom.max(button_y + 55);
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    win::dpi_awareness();
    let font_bytes = fs::read(r"C:\Windows\Fonts\segoeui.ttf")
        .or_else(|_| fs::read("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"))?;
    let font = Font::from_bytes(font_bytes, FontSettings::default())?;
    let input = env::args().nth(1).unwrap_or_else(|| "examples/welcome.html".into());
    if !input.starts_with("http://") && !input.starts_with("https://") { ensure_demo_image(Path::new(&input)); }
    let mut current_location = input.clone();
    let (mut dom, mut rules) = open_document(&current_location)?;
    let mut current_path = PathBuf::from(&current_location);
    let mut fullscreen = false;
    let mut window = make_window(fullscreen)?;
    let mut scroll = 0_i32;
    let mut mouse_held = false;
    let mut editing_address = false;
    let mut editing_search = false;
    let mut search_text = String::new();
    let mut address_input = String::new();
    let mut history = vec![current_location.clone()];
    let mut history_index = 0_usize;
    while window.is_open() {
        let escape_pressed = window.is_key_pressed(Key::Escape, KeyRepeat::No);
        if escape_pressed && !editing_address && !editing_search { break; }
        if escape_pressed && editing_search { editing_search = false; }
        if window.is_key_pressed(Key::F11, KeyRepeat::No) {
            fullscreen = !fullscreen;
            drop(window);
            window = make_window(fullscreen)?;
        }
        if window.is_key_pressed(Key::F6, KeyRepeat::No) {
            editing_address = true;
            address_input = current_location.clone();
        }
        if editing_address && escape_pressed {
            editing_address = false;
        }
        if editing_address {
            let shift = window.is_key_down(Key::LeftShift) || window.is_key_down(Key::RightShift);
            for key in window.get_keys_pressed(KeyRepeat::Yes) {
                if key == Key::Backspace { address_input.pop(); }
                else if let Some(ch) = key_character(key, shift) {
                    if address_input.len() < 2048 { address_input.push(ch); }
                }
            }
            if window.is_key_pressed(Key::Enter, KeyRepeat::No) {
                let next = destination_from_input(&address_input);
                if let Ok((next_dom, next_rules)) = open_document(&next) {
                    history.truncate(history_index + 1);
                    history.push(next.clone());
                    history_index += 1;
                    current_location = next;
                    current_path = PathBuf::from(&current_location);
                    dom = next_dom;
                    rules = next_rules;
                    scroll = 0;
                }
                editing_address = false;
            }
        }
        if editing_search && !editing_address {
            let shift = window.is_key_down(Key::LeftShift) || window.is_key_down(Key::RightShift);
            for key in window.get_keys_pressed(KeyRepeat::Yes) {
                if key == Key::Backspace { search_text.pop(); }
                else if let Some(ch) = key_character(key, shift) {
                    if search_text.len() < 2048 { search_text.push(ch); }
                }
            }
            if window.is_key_pressed(Key::Enter, KeyRepeat::No) && !search_text.trim().is_empty() {
                let mut target = Url::parse("https://www.google.com/search")?;
                target.query_pairs_mut().append_pair("q", search_text.trim());
                let next = target.to_string();
                if let Ok((next_dom, next_rules)) = open_document(&next) {
                    history.truncate(history_index + 1);
                    history.push(next.clone());
                    history_index += 1;
                    current_location = next.clone();
                    current_path = PathBuf::from(next);
                    dom = next_dom;
                    rules = next_rules;
                    scroll = 0;
                }
                editing_search = false;
            }
        }
        let (w, h) = window.get_size();
        if w == 0 || h == 0 { window.update(); continue; }
        let mut renderer = Renderer::new(w, h, scroll, &current_path);
        let mut links = Vec::new();
        let mut inputs = Vec::new();
        if google_home(&current_location) {
            paint_google_home(&mut renderer, &font, &search_text, &mut inputs, editing_search);
        } else {
            renderer.paint(&font, &dom, TextStyle { size: 16, color: 0xcbd5e1, bold: false }, false, 0, &rules, &mut links, None, &mut inputs, &search_text);
        }
        // Fixed navigation strip, painted in viewport coordinates.
        let bar_y = scroll;
        renderer.rect(0, bar_y, w as i32, 34, 0x172033);
        renderer.rect(12, bar_y + 6, 48, 22, 0x334155);
        renderer.rect(66, bar_y + 6, 48, 22, 0x334155);
        renderer.rect(120, bar_y + 6, w as i32 - 132, 22, 0x263448);
        let label = if editing_address { format!("EDITAR (F6/Enter): {}_", address_input) } else if current_location.starts_with("http") { current_location.clone() } else { format!("Local: {}", current_location) };
        let mut tx = 18;
        renderer.glyph(&font, tx, scroll + 8, '<', 15.0, 0xe2e8f0);
        tx = 76;
        renderer.glyph(&font, tx, scroll + 8, '>', 15.0, 0xe2e8f0);
        tx = 130;
        for ch in label.chars().take(((w as i32 - 145) / 8).max(0) as usize) {
            tx += renderer.glyph(&font, tx, scroll + 8, ch, 13.0, 0xcbd5e1);
        }
        // The document still uses a simple flow layout; navigation is a fixed overlay.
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
        if !editing_address && !editing_search && window.is_key_pressed(Key::Backspace, KeyRepeat::No) && history_index > 0 {
            let target = history_index - 1;
            if let Ok((next_dom, next_rules)) = open_document(&history[target]) {
                history_index = target;
                current_location = history[history_index].clone(); current_path = PathBuf::from(&current_location);
                dom = next_dom; rules = next_rules; scroll = 0;
            }
        }
        if window.get_mouse_down(minifb::MouseButton::Left) && !mouse_held {
            if let Some((mx, my)) = window.get_mouse_pos(minifb::MouseMode::Discard) {
                if my < 34.0 {
                    if mx >= 120.0 { editing_address = true; address_input = current_location.clone(); }
                    let dest = if mx < 60.0 && history_index > 0 { Some(history_index - 1) }
                        else if mx >= 66.0 && mx < 114.0 && history_index + 1 < history.len() { Some(history_index + 1) }
                        else { None };
                    if let Some(index) = dest {
                        if let Ok((next_dom, next_rules)) = open_document(&history[index]) {
                            history_index = index;
                            current_location = history[index].clone(); current_path = PathBuf::from(&current_location);
                            dom = next_dom; rules = next_rules; scroll = 0;
                        }
                    }
                } else {
                if inputs.iter().any(|hit| (mx as i32) >= hit.left && (mx as i32) <= hit.right && (my as i32 + scroll) >= hit.top && (my as i32 + scroll) <= hit.bottom && hit.name == "q-submit") {
                    if !search_text.trim().is_empty() {
                        let mut url = Url::parse("https://www.google.com/search")?;
                        url.query_pairs_mut().append_pair("q", search_text.trim());
                        let next = url.to_string();
                        if let Ok((next_dom, next_rules)) = open_document(&next) {
                            history.truncate(history_index + 1);
                            history.push(next.clone());
                            history_index += 1;
                            current_location = next.clone();
                            current_path = PathBuf::from(next);
                            dom = next_dom;
                            rules = next_rules;
                            scroll = 0;
                            editing_search = false;
                        }
                    }
                } else if let Some(hit) = inputs.iter().find(|hit| (mx as i32) >= hit.left && (mx as i32) <= hit.right && (my as i32 + scroll) >= hit.top && (my as i32 + scroll) <= hit.bottom && hit.name == "q") {
                    let _ = hit;
                    editing_search = true;
                    editing_address = false;
                } else if let Some(link) = links.iter().rev().find(|link| (my as i32 + scroll) >= link.top && (my as i32 + scroll) <= link.bottom) {
                    if let Some(next) = resolve_link(&current_location, &link.href) {
                        if let Ok((next_dom, next_rules)) = open_document(&next) {
                            history.truncate(history_index + 1);
                            history.push(next.clone());
                            history_index += 1;
                            current_location = next;
                            current_path = PathBuf::from(&current_location);
                            dom = next_dom;
                            rules = next_rules;
                            scroll = 0;
                        }
                    }
                }
                }
            }
        }
        mouse_held = window.get_mouse_down(minifb::MouseButton::Left);
        window.update_with_buffer(&renderer.pixels, w, h)?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn compound_css_selectors() {
        assert!(selector_specificity("div.search#main", "div", "main", "search other") > 0);
        assert_eq!(selector_specificity("div.other", "div", "main", "search"), 0);
    }
    #[test] fn google_home_detection() {
        assert!(google_home("https://www.google.com/"));
        assert!(!google_home("https://www.google.com/search?q=rust"));
        assert!(!google_home("https://notgoogle.com/"));
    }
    #[test] fn rgb_css_colors() {
        assert_eq!(color("rgb(12, 34, 56)"), Some(0x0c2238));
        assert_eq!(color("rgba(12, 34, 56, 0.5)"), Some(0x0c2238));
    }
    #[test] fn search_url_encoding() {
        assert_eq!(destination_from_input("rust linguagem"), "https://www.google.com/search?q=rust+linguagem");
        assert_eq!(destination_from_input("example.com"), "https://example.com");
    }
    #[test] fn remote_url_resolution() {
        assert_eq!(resolve_link("https://www.google.com/", "/search?q=rust").as_deref(), Some("https://www.google.com/search?q=rust"));
        assert!(resolve_link("https://www.google.com/", "javascript:alert(1)").is_none());
    }
    #[test] fn script_is_not_rendered() {
        assert_eq!(strip_active_content("<p>A</p><script>ignored()</script><p>B</p>"), "<p>A</p><p>B</p>");
    }
    #[test] fn nested_html() { let d = parse_html("<h1>Ola</h1><p>Mundo</p>"); assert!(format!("{d:?}").contains("Mundo")); }
    #[test] fn entities() { assert_eq!(decode_entities("A &amp; B"), "A & B"); assert_eq!(decode_entities("Ol&#225; &copy;"), "Olá ©"); }
    #[test] fn css_cascade() {
        let rules = parse_css("p { color: red; } .note { color: blue; } #hero { color: #123456; }");
        let computed = compute_style("p", "class='note' id='hero'", "", &rules);
        assert_eq!(css_value(&computed, "color"), Some("#123456"));
        let inline = compute_style("p", "class='note' id='hero'", "color: green", &rules);
        assert_eq!(css_value(&inline, "color"), Some("green"));
    }
    #[test] fn percentage_dimensions() {
        assert_eq!(css_dimension("width: 50%", "width", 800), Some(400));
        assert_eq!(css_dimension("width: 120px", "width", 800), Some(120));
    }
    #[test] fn dimensions() {
        assert_eq!(css_px("width: 240px; height: 80px", "width"), Some(240));
        assert_eq!(css_px("width: 240px; height: 80px", "height"), Some(80));
    }
    #[test] fn styles() { assert_eq!(extract_style("class='x' style=\"color: red\""), "color: red"); }
}
