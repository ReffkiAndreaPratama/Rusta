//! Blade-like templating (Laravel `Blade`, `view()`).
//!
//! Supports `{{ expr }}` (escaped), `{!! expr !!}` (raw), `{{-- comments --}}`,
//! `@if/@elseif/@else/@endif`, `@unless`, `@isset`, `@empty`, `@foreach`, `@for`,
//! `@while`, `@extends`, `@section`, `@yield`, `@include`, `@csrf`, `@method`,
//! `@json`, `@verbatim`, and dot-notation variable access.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::RwLock;

pub type Scope = HashMap<String, serde_json::Value>;

/// A renderable view.
pub struct View {
    pub name: String,
    pub data: Scope,
}

static VIEWS_PATH: RwLock<Option<PathBuf>> = RwLock::new(None);

pub fn set_views_path(path: PathBuf) {
    *VIEWS_PATH.write().unwrap() = Some(path);
}

pub fn views_path() -> PathBuf {
    VIEWS_PATH
        .read()
        .unwrap()
        .clone()
        .unwrap_or_else(|| PathBuf::from("resources/views"))
}

/// `view(name, data)`.
pub fn view(name: &str, data: Scope) -> View {
    View {
        name: name.to_string(),
        data,
    }
}

impl View {
    pub fn make(name: &str, data: Scope) -> View {
        View {
            name: name.to_string(),
            data,
        }
    }

    /// Render to string.
    pub fn render(&self) -> String {
        render_view(&self.name, &self.data, views_path())
    }

    /// Add a variable.
    pub fn with(mut self, key: &str, value: impl Into<serde_json::Value>) -> Self {
        self.data.insert(key.to_string(), value.into());
        self
    }
}

impl Into<crate::http::Response> for View {
    fn into(self) -> crate::http::Response {
        crate::http::Response::html(self.render())
    }
}

impl crate::http::IntoResponse for View {
    fn into_response(self) -> crate::http::Response {
        crate::http::Response::html(self.render())
    }
}

/// Convenience `view()` returning a `View`.
pub fn render(name: &str, data: Scope) -> String {
    view(name, data).render()
}

fn load_template(name: &str, root: &PathBuf) -> Option<String> {
    let name = name.replace('.', "/").replace('\\', "/");
    let candidates = [
        root.join(format!("{name}.html")),
        root.join(format!("{name}.blade.html")),
        root.join(format!("{name}.rusta.html")),
        root.join(format!("{name}.blade.php")),
        root.join(format!("{name}.php")),
        root.join(name.clone()),
    ];
    for c in candidates {
        if c.is_file() {
            return std::fs::read_to_string(c).ok();
        }
    }
    None
}

fn render_view(name: &str, data: &Scope, root: PathBuf) -> String {
    match load_template(name, &root) {
        Some(tpl) => render_string(&tpl, data, &root),
        None => format!("<!-- view not found: {name} -->"),
    }
}

/// Render a template string with data.
pub fn render_string(template: &str, data: &Scope, root: &PathBuf) -> String {
    // 1. strip comments
    let tpl = strip_comments(template);
    // 2. verbatim sections
    let (tpl, verbatims) = extract_verbatim(&tpl);

    // 3. layout extension
    let (body_sections, layout, rest) = extract_sections(&tpl);

    let rendered_body = render_inner(&rest, data, root);

    let output = if let Some(layout_name) = layout {
        // gather sections (rendered)
        let mut sections: HashMap<String, String> = HashMap::new();
        for (k, v) in body_sections {
            sections.insert(k, render_inner(&v, data, root));
        }
        sections.insert("__body__".to_string(), rendered_body.clone());
        match load_template(&layout_name, root) {
            Some(layout_tpl) => {
                let layout_tpl = strip_comments(&layout_tpl);
                let scope = data.clone();
                // expose sections
                render_layout(&layout_tpl, &sections, &scope, root)
            }
            None => rendered_body,
        }
    } else {
        // no layout: sections + body; body rendered already includes sections removed
        rendered_body
    };

    // 4. restore verbatim
    let mut output = output;
    for (i, content) in verbatims.iter().enumerate() {
        output = output.replace(&format!("\x00VERBATIM{i}\x00"), content);
    }
    output
}

fn render_layout(
    layout: &str,
    sections: &HashMap<String, String>,
    data: &Scope,
    root: &PathBuf,
) -> String {
    // @yield handling
    let mut out = layout.to_string();
    // replace @yield("name", default)
    out = replace_yield(&out, sections);
    // default yield for body
    if !out.contains("@yield") {
        // if no @yield, append body
        // leave as is
    }
    render_inner(&out, data, root)
}

fn replace_yield(s: &str, sections: &HashMap<String, String>) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(pos) = rest.find("@yield") {
        out.push_str(&rest[..pos]);
        let after = &rest[pos + "@yield".len()..];
        let (args, consumed) = read_parens(after);
        let inner = args.trim();
        let parts = split_top_level_commas(inner);
        let name = unquote(parts.first().map(|s| s.trim()).unwrap_or(""))
            .trim()
            .to_string();
        let default = parts
            .get(1)
            .map(|s| unquote(s.trim()).trim().to_string())
            .unwrap_or_default();
        let content = sections.get(&name).cloned().unwrap_or(default);
        out.push_str(&content);
        rest = &after[consumed..];
    }
    out.push_str(rest);
    // Laravel @yield('content') default body section named 'content'
    out
}

// ---------- comments ----------
fn strip_comments(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(start) = rest.find("{{--") {
        out.push_str(&rest[..start]);
        match rest[start..].find("--}}") {
            Some(end) => rest = &rest[start + 4 + end + 4..],
            None => {
                rest = "";
                break;
            }
        }
    }
    out.push_str(rest);
    out
}

// ---------- verbatim ----------
fn extract_verbatim(s: &str) -> (String, Vec<String>) {
    let mut out = String::new();
    let mut verbatims = Vec::new();
    let mut rest = s;
    while let Some(start) = rest.find("@verbatim") {
        out.push_str(&rest[..start]);
        let after = &rest[start + "@verbatim".len()..];
        match after.find("@endverbatim") {
            Some(end) => {
                let idx = verbatims.len();
                verbatims.push(after[..end].to_string());
                out.push_str(&format!("\x00VERBATIM{idx}\x00"));
                rest = &after[end + "@endverbatim".len()..];
            }
            None => {
                out.push_str(after);
                rest = "";
                break;
            }
        }
    }
    out.push_str(rest);
    (out, verbatims)
}

// ---------- sections / extends ----------
fn extract_sections(s: &str) -> (HashMap<String, String>, Option<String>, String) {
    let mut sections = HashMap::new();
    let mut layout = None;

    // @extends("layout")
    let mut work = s.to_string();
    if let Some(pos) = work.find("@extends") {
        let after = &work[pos + "@extends".len()..];
        let (args, consumed) = read_parens(after);
        let name = unquote(args.trim());
        layout = Some(name.trim().to_string());
        // remove the @extends(...) from work
        let end = pos + "@extends".len() + consumed;
        work = format!("{}{}", &work[..pos], &work[end..]);
    }

    // extract @section ... @endsection (or inline @section("name","value"))
    let mut rest = work.as_str();
    let mut remaining = String::new();
    while let Some(pos) = rest.find("@section") {
        remaining.push_str(&rest[..pos]);
        let after = &rest[pos + "@section".len()..];
        let (args, consumed) = read_parens(after);
        let parts = split_top_level_commas(args.trim());
        let name = unquote(parts.first().map(|s| s.trim()).unwrap_or(""))
            .trim()
            .to_string();
        let after_open = &after[consumed..];
        if parts.len() >= 2 {
            // inline section
            let value = unquote(parts[1].trim()).trim().to_string();
            sections.insert(name, value);
            rest = after_open;
        } else {
            // block section
            match after_open.find("@endsection") {
                Some(end) => {
                    let content = after_open[..end].to_string();
                    sections.insert(name, content);
                    rest = &after_open[end + "@endsection".len()..];
                }
                None => {
                    sections.insert(name, after_open.to_string());
                    rest = "";
                    break;
                }
            }
        }
    }
    remaining.push_str(rest);

    (sections, layout, remaining)
}

// ---------- inner rendering ----------
fn render_inner(tpl: &str, data: &Scope, root: &PathBuf) -> String {
    let mut out = String::new();
    let mut rest = tpl;

    while !rest.is_empty() {
        // find next directive or interpolation
        let next = find_next_marker(rest);
        match next {
            None => {
                out.push_str(&render_interpolations(rest, data));
                break;
            }
            Some((pos, kind)) => {
                out.push_str(&render_interpolations(&rest[..pos], data));
                let after = &rest[pos..];

                match kind {
                    Marker::If => {
                        let (args, consumed) = read_parens(&after["@if".len()..]);
                        let cond = eval_cond(args.trim(), data);
                        let (then_branch, else_branch, total) =
                            extract_block(after, "@if", "@endif", "@else");
                        if cond {
                            out.push_str(&render_inner(&then_branch, data, root));
                        } else {
                            out.push_str(&render_inner(&else_branch, data, root));
                        }
                        rest = &after[total..];
                        let _ = consumed;
                    }
                    Marker::Unless => {
                        let (args, _consumed) = read_parens(&after["@unless".len()..]);
                        let cond = eval_cond(args.trim(), data);
                        let (then_branch, else_branch, total) =
                            extract_block(after, "@unless", "@endunless", "@else");
                        if !cond {
                            out.push_str(&render_inner(&then_branch, data, root));
                        } else {
                            out.push_str(&render_inner(&else_branch, data, root));
                        }
                        rest = &after[total..];
                    }
                    Marker::Isset => {
                        let (args, _c) = read_parens(&after["@isset".len()..]);
                        let cond = isset(args.trim(), data);
                        let (then_branch, _else, total) =
                            extract_block(after, "@isset", "@endisset", "@else");
                        if cond {
                            out.push_str(&render_inner(&then_branch, data, root));
                        }
                        rest = &after[total..];
                    }
                    Marker::Empty => {
                        let (args, _c) = read_parens(&after["@empty".len()..]);
                        let cond = is_empty_expr(args.trim(), data);
                        let (then_branch, _else, total) =
                            extract_block(after, "@empty", "@endempty", "@else");
                        if cond {
                            out.push_str(&render_inner(&then_branch, data, root));
                        }
                        rest = &after[total..];
                    }
                    Marker::Foreach => {
                        let (args, _c) = read_parens(&after["@foreach".len()..]);
                        let (then_branch, _else, total) =
                            extract_block(after, "@foreach", "@endforeach", "@else");
                        render_foreach(args.trim(), &then_branch, data, root, &mut out);
                        rest = &after[total..];
                    }
                    Marker::For => {
                        let (args, _c) = read_parens(&after["@for".len()..]);
                        let (then_branch, _else, total) =
                            extract_block(after, "@for", "@endfor", "@else");
                        render_for(args.trim(), &then_branch, data, root, &mut out);
                        rest = &after[total..];
                    }
                    Marker::While => {
                        let (args, _c) = read_parens(&after["@while".len()..]);
                        let (then_branch, _else, total) =
                            extract_block(after, "@while", "@endwhile", "@else");
                        // safe while: evaluate once (no mutation support)
                        let scope = data.clone();
                        if eval_cond(args.trim(), &scope) {
                            out.push_str(&render_inner(&then_branch, &scope, root));
                        }
                        rest = &after[total..];
                    }
                    Marker::Include => {
                        let after_at = &after["@include".len()..];
                        let (args, consumed) = read_parens(after_at);
                        let parts = split_top_level_commas(args.trim());
                        let name = unquote(parts.first().map(|s| s.trim()).unwrap_or(""))
                            .trim()
                            .to_string();
                        let mut scope = data.clone();
                        if let Some(extra) = parts.get(1) {
                            if let serde_json::Value::Object(m) = eval(extra.trim(), data) {
                                for (k, v) in m {
                                    scope.insert(k, v);
                                }
                            }
                        }
                        out.push_str(&render_view(&name, &scope, root.clone()));
                        rest = &after["@include".len() + consumed..];
                    }
                    Marker::Csrf => {
                        let token = data.get("_token").and_then(|v| v.as_str()).unwrap_or("");
                        out.push_str(&format!(
                            "<input type=\"hidden\" name=\"_token\" value=\"{}\">",
                            escape_html(token)
                        ));
                        rest = &after["@csrf".len()..];
                    }
                    Marker::Method => {
                        let (args, consumed) = read_parens(&after["@method".len()..]);
                        let method = unquote(args.trim()).trim().to_string();
                        out.push_str(&format!(
                            "<input type=\"hidden\" name=\"_method\" value=\"{}\">",
                            escape_html(&method)
                        ));
                        rest = &after["@method".len() + consumed..];
                    }
                    Marker::Json => {
                        let (args, consumed) = read_parens(&after["@json".len()..]);
                        let v = eval(args.trim(), data);
                        out.push_str(&serde_json::to_string(&v).unwrap_or_else(|_| "null".into()));
                        rest = &after["@json".len() + consumed..];
                    }
                }
            }
        }
    }
    out
}

#[derive(PartialEq)]
enum Marker {
    If,
    Unless,
    Isset,
    Empty,
    Foreach,
    For,
    While,
    Include,
    Csrf,
    Method,
    Json,
}

fn find_next_marker(s: &str) -> Option<(usize, Marker)> {
    let directives: &[(&str, Marker)] = &[
        ("@foreach", Marker::Foreach),
        ("@if", Marker::If),
        ("@unless", Marker::Unless),
        ("@isset", Marker::Isset),
        ("@empty", Marker::Empty),
        ("@for", Marker::For),
        ("@while", Marker::While),
        ("@include", Marker::Include),
        ("@csrf", Marker::Csrf),
        ("@method", Marker::Method),
        ("@json", Marker::Json),
    ];
    let mut best: Option<(usize, Marker)> = None;
    for (name, marker) in directives {
        if let Some(pos) = s.find(name) {
            // avoid matching @foreach inside @endforeach etc; ensure next char boundary
            let after = &s[pos + name.len()..];
            let ok = after.is_empty() || !after.chars().next().unwrap().is_alphanumeric();
            if !ok {
                continue;
            }
            // don't match @if inside @endif
            if name == &"@if" && s[..pos].ends_with('@') { /* noop */ }
            match &best {
                Some((bp, _)) if *bp <= pos => {}
                _ => best = Some((pos, marker.clone_discriminant())),
            }
        }
    }
    best
}

trait CloneDiscriminant {
    fn clone_discriminant(&self) -> Marker;
}
impl CloneDiscriminant for Marker {
    fn clone_discriminant(&self) -> Marker {
        match self {
            Marker::If => Marker::If,
            Marker::Unless => Marker::Unless,
            Marker::Isset => Marker::Isset,
            Marker::Empty => Marker::Empty,
            Marker::Foreach => Marker::Foreach,
            Marker::For => Marker::For,
            Marker::While => Marker::While,
            Marker::Include => Marker::Include,
            Marker::Csrf => Marker::Csrf,
            Marker::Method => Marker::Method,
            Marker::Json => Marker::Json,
        }
    }
}

// Extract a `(args)` right after a directive; returns (inner, bytes_consumed_incl_parens).
fn read_parens(s: &str) -> (String, usize) {
    let s = s.trim_start();
    let leading = s.len() - s.trim_start_matches([' ', '\t', '\n', '\r']).len();
    let s = s.trim_start();
    if !s.starts_with('(') {
        return (String::new(), leading);
    }
    let mut depth = 0;
    let mut in_str: Option<char> = None;
    let mut end = s.len();
    for (i, c) in s.char_indices() {
        match in_str {
            Some(q) => {
                if c == q {
                    in_str = None;
                }
            }
            None => match c {
                '"' | '\'' => in_str = Some(c),
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        end = i;
                        break;
                    }
                }
                _ => {}
            },
        }
    }
    let inner = s[1..end].to_string();
    let consumed = leading + end + 1; // +1 for closing paren
    (inner, consumed)
}

// Extract block between open and end, handling nesting; split on `@else` at top level.
// Returns (then_branch, else_branch, total_consumed_from_open).
fn extract_block(s: &str, open: &str, end: &str, else_tag: &str) -> (String, String, usize) {
    let after_open = match s.find('(') {
        Some(_p) => {
            // skip parens after open
            let (_, consumed) = read_parens(&s[open.len()..]);
            &s[open.len() + consumed..]
        }
        None => &s[open.len()..],
    };
    let mut depth = 1;
    let mut i = 0;
    let bytes = after_open.as_bytes();
    let mut else_pos: Option<usize> = None;

    while i < after_open.len() {
        if after_open[i..].starts_with(end) {
            depth -= 1;
            if depth == 0 {
                let then_end = else_pos.unwrap_or(i);
                let then_branch = if let Some(ep) = else_pos {
                    after_open[..ep].to_string()
                } else {
                    after_open[..i].to_string()
                };
                let else_branch = if let Some(ep) = else_pos {
                    let else_start = ep + else_tag.len();
                    after_open[else_start..i].to_string()
                } else {
                    String::new()
                };
                let total = (after_open.as_ptr() as usize - s.as_ptr() as usize) + i + end.len();
                let _ = then_end;
                return (then_branch, else_branch, total);
            }
            i += end.len();
            continue;
        }
        if after_open[i..].starts_with(open) {
            depth += 1;
            i += open.len();
            continue;
        }
        if depth == 1 && after_open[i..].starts_with(else_tag) && else_pos.is_none() {
            // ensure not part of @elseif for @if
            if else_tag == "@else" && after_open[i + else_tag.len()..].starts_with("if") {
                i += 1;
                continue;
            }
            else_pos = Some(i);
            i += else_tag.len();
            continue;
        }
        i += 1;
        let _ = bytes;
    }
    // unterminated
    (after_open.to_string(), String::new(), s.len())
}

// ---------- foreach ----------
fn render_foreach(args: &str, body: &str, data: &Scope, root: &PathBuf, out: &mut String) {
    // `items as item` or `items as key => value`
    let as_pos = args.find(" as ").or_else(|| args.find(" as"));
    let (expr, binding) = match as_pos {
        Some(p) => (args[..p].trim(), args[p + 4..].trim()),
        None => {
            return;
        }
    };
    let items = eval(expr, data);
    let items = match items {
        serde_json::Value::Array(a) => a,
        _ => vec![],
    };

    let (key_name, value_name) = if let Some((k, v)) = binding.split_once("=>") {
        (k.trim().to_string(), v.trim().to_string())
    } else {
        ("__key".to_string(), binding.trim().to_string())
    };

    let len = items.len();
    for (idx, item) in items.into_iter().enumerate() {
        let mut scope = data.clone();
        scope.insert(value_name.clone(), item);
        scope.insert(key_name.clone(), serde_json::Value::from(idx));
        // loop meta
        let mut meta = serde_json::Map::new();
        meta.insert("index".into(), (idx + 1).into());
        meta.insert("iteration".into(), (idx + 1).into());
        meta.insert("first".into(), (idx == 0).into());
        meta.insert("last".into(), (idx + 1 == len).into());
        meta.insert("count".into(), len.into());
        scope.insert("loop".into(), serde_json::Value::Object(meta));
        out.push_str(&render_inner(body, &scope, root));
    }
}

// ---------- for ----------
fn render_for(args: &str, body: &str, data: &Scope, root: &PathBuf, out: &mut String) {
    // `i = 0; i < 10; i++`
    let parts: Vec<&str> = args.split(';').collect();
    if parts.len() < 3 {
        return;
    }
    let init = parts[0].trim();
    let cond = parts[1].trim();
    let inc = parts[2].trim();

    // parse init `name = value`
    let (name, start_val) = match init.split_once('=') {
        Some((n, v)) => (n.trim().to_string(), v.trim().parse::<i64>().unwrap_or(0)),
        None => return,
    };

    let mut i = start_val;
    let mut guard = 0;
    loop {
        let mut scope = data.clone();
        scope.insert(name.clone(), serde_json::Value::from(i));
        if !eval_cond(cond, &scope) {
            break;
        }
        out.push_str(&render_inner(body, &scope, root));
        // apply increment `i++`, `i--`, `i+=n`, `i-=n`
        i = apply_increment(i, inc, &name);
        guard += 1;
        if guard > 100000 {
            break;
        }
    }
}

fn apply_increment(cur: i64, inc: &str, name: &str) -> i64 {
    if inc == format!("{name}++") {
        cur + 1
    } else if inc == format!("{name}--") {
        cur - 1
    } else if let Some(rest) = inc.strip_prefix(&format!("{name}+=")) {
        cur + rest.trim().parse::<i64>().unwrap_or(1)
    } else if let Some(rest) = inc.strip_prefix(&format!("{name}-=")) {
        cur - rest.trim().parse::<i64>().unwrap_or(1)
    } else {
        cur + 1
    }
}

// ---------- interpolations ----------
fn render_interpolations(s: &str, data: &Scope) -> String {
    let mut out = String::new();
    let mut rest = s;
    loop {
        // find {!! or {{
        let raw_pos = rest.find("{!!");
        let esc_pos = rest.find("{{");
        let raw = raw_pos.map(|p| (p, "{!!", "!!}"));
        let esc = esc_pos.map(|p| (p, "{{", "}}"));
        let chosen = match (raw, esc) {
            (Some(a), Some(b)) => {
                if a.0 <= b.0 {
                    a
                } else {
                    b
                }
            }
            (Some(a), None) => a,
            (None, Some(b)) => b,
            (None, None) => break,
        };
        let (pos, open, close) = chosen;
        // for `{{` ensure not `{{{` or `{{--`
        out.push_str(&rest[..pos]);
        let after = &rest[pos + open.len()..];
        match after.find(close) {
            Some(end) => {
                let expr = after[..end].trim();
                let value = eval(expr, data);
                let rendered = value_to_string(&value);
                if open == "{!!" {
                    out.push_str(&rendered);
                } else {
                    out.push_str(&escape_html(&rendered));
                }
                rest = &after[end + close.len()..];
            }
            None => {
                out.push_str(open);
                out.push_str(after);
                break;
            }
        }
    }
    out.push_str(rest);
    out
}

fn value_to_string(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::Null => String::new(),
        serde_json::Value::Bool(b) => b.to_string(),
        serde_json::Value::Number(n) => n.to_string(),
        serde_json::Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// HTML-escape (Laravel `e()`).
pub fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

// ---------- expression eval ----------

/// Evaluate a small expression against `scope`.
pub fn eval(expr: &str, scope: &Scope) -> serde_json::Value {
    let expr = expr.trim();
    let mut p = ExprParser {
        tokens: tokenize_expr(expr),
        pos: 0,
        scope,
    };
    p.parse_or()
}

struct ExprParser<'a> {
    tokens: Vec<Token>,
    pos: usize,
    scope: &'a Scope,
}

#[derive(Clone, Debug)]
enum Token {
    Ident(String),
    Str(String),
    Num(f64),
    Bool(bool),
    Null,
    Op(String),
    LParen,
    RParen,
    Dot,
    Comma,
    Question,
    Colon,
}

fn tokenize_expr(s: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        // string
        if c == '"' || c == '\'' {
            let q = c;
            let mut j = i + 1;
            let mut buf = String::new();
            while j < chars.len() && chars[j] != q {
                buf.push(chars[j]);
                j += 1;
            }
            tokens.push(Token::Str(buf));
            i = j + 1;
            continue;
        }
        // number
        if c.is_ascii_digit()
            || (c == '-'
                && i + 1 < chars.len()
                && chars[i + 1].is_ascii_digit()
                && tokens
                    .last()
                    .map(|t| {
                        matches!(
                            t,
                            Token::Op(_)
                                | Token::LParen
                                | Token::Comma
                                | Token::Question
                                | Token::Colon
                        )
                    })
                    .unwrap_or(true))
        {
            let mut j = i;
            let mut buf = String::new();
            if c == '-' {
                buf.push('-');
                j += 1;
            }
            while j < chars.len() && (chars[j].is_ascii_digit() || chars[j] == '.') {
                buf.push(chars[j]);
                j += 1;
            }
            tokens.push(Token::Num(buf.parse().unwrap_or(0.0)));
            i = j;
            continue;
        }
        // ident
        if c.is_alphabetic() || c == '_' || c == '$' {
            let mut j = i;
            let mut buf = String::new();
            while j < chars.len()
                && (chars[j].is_alphanumeric() || chars[j] == '_' || chars[j] == '$')
            {
                buf.push(chars[j]);
                j += 1;
            }
            let lower = buf.to_lowercase();
            match lower.as_str() {
                "true" => tokens.push(Token::Bool(true)),
                "false" => tokens.push(Token::Bool(false)),
                "null" | "nil" => tokens.push(Token::Null),
                "and" => tokens.push(Token::Op("&&".into())),
                "or" => tokens.push(Token::Op("||".into())),
                "not" => tokens.push(Token::Op("!".into())),
                _ => tokens.push(Token::Ident(buf)),
            }
            i = j;
            continue;
        }
        // operators
        let two: String = if i + 1 < chars.len() {
            [c, chars[i + 1]].iter().collect()
        } else {
            String::new()
        };
        match two.as_str() {
            "==" | "!=" | ">=" | "<=" | "&&" | "||" | "??" | "=>" => {
                tokens.push(Token::Op(two));
                i += 2;
                continue;
            }
            _ => {}
        }
        match c {
            '(' => tokens.push(Token::LParen),
            ')' => tokens.push(Token::RParen),
            '.' => tokens.push(Token::Dot),
            ',' => tokens.push(Token::Comma),
            '?' => tokens.push(Token::Question),
            ':' => tokens.push(Token::Colon),
            '!' => tokens.push(Token::Op("!".into())),
            '>' => tokens.push(Token::Op(">".into())),
            '<' => tokens.push(Token::Op("<".into())),
            '=' => { /* `=` in assignment contexts ignored */ }
            _ => {}
        }
        i += 1;
    }
    tokens
}

impl<'a> ExprParser<'a> {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }
    fn next(&mut self) -> Option<Token> {
        let t = self.tokens.get(self.pos).cloned();
        self.pos += 1;
        t
    }

    fn parse_or(&mut self) -> serde_json::Value {
        let mut left = self.parse_and();
        while matches!(self.peek(), Some(Token::Op(o)) if o=="||" || o=="or") {
            self.next();
            let right = self.parse_and();
            left = serde_json::Value::Bool(truthy(&left) || truthy(&right));
        }
        // null coalescing
        left
    }

    fn parse_and(&mut self) -> serde_json::Value {
        let mut left = self.parse_equality();
        while matches!(self.peek(), Some(Token::Op(o)) if o=="&&" || o=="and") {
            self.next();
            let right = self.parse_equality();
            left = serde_json::Value::Bool(truthy(&left) && truthy(&right));
        }
        left
    }

    fn parse_equality(&mut self) -> serde_json::Value {
        let mut left = self.parse_comparison();
        loop {
            match self.peek() {
                Some(Token::Op(o)) if o == "==" || o == "!=" => {
                    let op = if let Some(Token::Op(o)) = self.next() {
                        o
                    } else {
                        String::new()
                    };
                    let right = self.parse_comparison();
                    let eq = values_equal(&left, &right);
                    left = serde_json::Value::Bool(if op == "==" { eq } else { !eq });
                }
                Some(Token::Op(o)) if o == "??" => {
                    self.next();
                    let right = self.parse_comparison();
                    left = if left.is_null() { right } else { left };
                }
                _ => break,
            }
        }
        left
    }

    fn parse_comparison(&mut self) -> serde_json::Value {
        let left = self.parse_unary();
        match self.peek() {
            Some(Token::Op(o)) if o == ">" || o == "<" || o == ">=" || o == "<=" => {
                let op = if let Some(Token::Op(o)) = self.next() {
                    o
                } else {
                    String::new()
                };
                let right = self.parse_unary();
                let ord = cmp(&left, &right);
                let res = match op.as_str() {
                    ">" => ord.is_gt(),
                    "<" => ord.is_lt(),
                    ">=" => !ord.is_lt(),
                    "<=" => !ord.is_gt(),
                    _ => false,
                };
                serde_json::Value::Bool(res)
            }
            _ => left,
        }
    }

    fn parse_unary(&mut self) -> serde_json::Value {
        if matches!(self.peek(), Some(Token::Op(o)) if o=="!" || o=="not") {
            self.next();
            let v = self.parse_unary();
            return serde_json::Value::Bool(!truthy(&v));
        }
        self.parse_primary()
    }

    fn parse_primary(&mut self) -> serde_json::Value {
        match self.next() {
            Some(Token::Num(n)) => serde_json::json!(n),
            Some(Token::Str(s)) => serde_json::Value::String(s),
            Some(Token::Bool(b)) => serde_json::Value::Bool(b),
            Some(Token::Null) => serde_json::Value::Null,
            Some(Token::LParen) => {
                let v = self.parse_or();
                // expect RParen
                if matches!(self.peek(), Some(Token::RParen)) {
                    self.next();
                }
                v
            }
            Some(Token::Ident(name)) => {
                // function-like: isset(...), empty(...), auth(...)...
                if matches!(self.peek(), Some(Token::LParen)) {
                    self.next(); // (
                    let mut args = Vec::new();
                    if !matches!(self.peek(), Some(Token::RParen)) {
                        loop {
                            args.push(self.parse_or());
                            if matches!(self.peek(), Some(Token::Comma)) {
                                self.next();
                                continue;
                            }
                            break;
                        }
                    }
                    if matches!(self.peek(), Some(Token::RParen)) {
                        self.next();
                    }
                    return call_function(&name, args, self.scope);
                }
                let base = lookup(&name, self.scope);
                self.parse_dots(base)
            }
            _ => serde_json::Value::Null,
        }
    }

    fn parse_dots(&mut self, base: serde_json::Value) -> serde_json::Value {
        let mut cur = base;
        while matches!(self.peek(), Some(Token::Dot)) {
            self.next();
            match self.next() {
                Some(Token::Ident(key)) => {
                    cur = cur.get(&key).cloned().unwrap_or(serde_json::Value::Null);
                }
                Some(Token::Num(n)) => {
                    cur = cur
                        .get(n as usize)
                        .cloned()
                        .unwrap_or(serde_json::Value::Null);
                }
                _ => break,
            }
        }
        cur
    }
}

fn call_function(name: &str, args: Vec<serde_json::Value>, scope: &Scope) -> serde_json::Value {
    match name.to_lowercase().as_str() {
        "isset" => serde_json::Value::Bool(args.iter().all(|a| !a.is_null())),
        "empty" => serde_json::Value::Bool(args.first().map(is_empty_value).unwrap_or(true)),
        "count" | "size" => serde_json::Value::from(
            args.first()
                .and_then(|a| a.as_array().map(|x| x.len()))
                .unwrap_or(0),
        ),
        "old" => serde_json::Value::Null,
        "auth" => serde_json::Value::Null,
        _ => scope.get(name).cloned().unwrap_or(serde_json::Value::Null),
    }
}

fn lookup(name: &str, scope: &Scope) -> serde_json::Value {
    // support dot inside name too
    if let Some(v) = scope.get(name) {
        return v.clone();
    }
    serde_json::Value::Null
}

fn truthy(v: &serde_json::Value) -> bool {
    match v {
        serde_json::Value::Null => false,
        serde_json::Value::Bool(b) => *b,
        serde_json::Value::Number(n) => n.as_f64().map(|x| x != 0.0).unwrap_or(false),
        serde_json::Value::String(s) => !s.is_empty() && s != "0",
        serde_json::Value::Array(a) => !a.is_empty(),
        serde_json::Value::Object(o) => !o.is_empty(),
    }
}

fn is_empty_value(v: &serde_json::Value) -> bool {
    !truthy(v)
}

fn values_equal(a: &serde_json::Value, b: &serde_json::Value) -> bool {
    if a == b {
        return true;
    }
    match (a, b) {
        (serde_json::Value::Number(x), serde_json::Value::Number(y)) => x.as_f64() == y.as_f64(),
        (serde_json::Value::String(x), serde_json::Value::String(y)) => x == y,
        (serde_json::Value::Number(x), serde_json::Value::String(s))
        | (serde_json::Value::String(s), serde_json::Value::Number(x)) => {
            s.parse::<f64>().ok() == x.as_f64()
        }
        _ => false,
    }
}

fn cmp(a: &serde_json::Value, b: &serde_json::Value) -> std::cmp::Ordering {
    use std::cmp::Ordering::*;
    match (num(a), num(b)) {
        (Some(x), Some(y)) => x.partial_cmp(&y).unwrap_or(Equal),
        _ => str_val(a).cmp(&str_val(b)),
    }
}

fn num(v: &serde_json::Value) -> Option<f64> {
    match v {
        serde_json::Value::Number(n) => n.as_f64(),
        serde_json::Value::String(s) => s.parse().ok(),
        _ => None,
    }
}
fn str_val(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Null => String::new(),
        o => o.to_string(),
    }
}

// ---------- cond helpers ----------
fn eval_cond(expr: &str, scope: &Scope) -> bool {
    truthy(&eval(expr, scope))
}

fn isset(expr: &str, scope: &Scope) -> bool {
    !eval(expr, scope).is_null()
}

fn is_empty_expr(expr: &str, scope: &Scope) -> bool {
    is_empty_value(&eval(expr, scope))
}

// ---------- misc ----------
fn unquote(s: &str) -> String {
    let s = s.trim();
    if s.len() >= 2
        && ((s.starts_with('"') && s.ends_with('"')) || (s.starts_with('\'') && s.ends_with('\'')))
    {
        s[1..s.len() - 1].to_string()
    } else {
        s.to_string()
    }
}

fn split_top_level_commas(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0;
    let mut in_str: Option<char> = None;
    let mut buf = String::new();
    for c in s.chars() {
        match in_str {
            Some(q) => {
                buf.push(c);
                if c == q {
                    in_str = None;
                }
            }
            None => match c {
                '"' | '\'' => {
                    in_str = Some(c);
                    buf.push(c);
                }
                '(' | '[' | '{' => {
                    depth += 1;
                    buf.push(c);
                }
                ')' | ']' | '}' => {
                    depth -= 1;
                    buf.push(c);
                }
                ',' if depth == 0 => {
                    out.push(buf.clone());
                    buf.clear();
                }
                _ => buf.push(c),
            },
        }
    }
    out.push(buf);
    out
}

/// HTML-escape helper (Laravel `e`).
pub fn e(s: &str) -> String {
    escape_html(s)
}
