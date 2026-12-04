//! Native stylus bridge with native live ink.
//!
//! WebKitGTK delivers stylus input as plain mouse events (`pointerType`
//! "mouse", pressure 0.5), so Excalidraw never detects the pen. We catch
//! tip-down strokes in the capture phase (before WebKit sees them) and
//! re-dispatch them into the page as `PointerEvent`s with `pointerType: "pen"`.
//! Hover stays native, so WebKit keeps cursor and `:hover` handling.
//!
//! WebKit only repaints at ~22 fps on the tablet, so with the pencil tool the
//! live stroke is drawn natively by [`InkView`] (Excalidraw's own outline
//! math, see `freehand`) and the page gets the whole stroke at pen-up; the
//! native ink is removed once Excalidraw has painted the real element.
//! Other tools stream moves to the page, coalesced to one per display frame.

use crate::{freehand, ink::InkView};
use gtk::{gdk, glib, graphene, gsk, prelude::*};
use std::cell::RefCell;
use std::rc::Rc;
use webkit6::{prelude::*, WebView};

#[derive(Clone, Copy)]
enum Kind {
    Down,
    Move,
    Up,
}

#[derive(Clone, Copy)]
struct Sample {
    kind: Kind,
    x: f64,
    y: f64,
    p: f64,
}

/// Excalidraw state needed to draw a stroke exactly where and how the page will.
#[derive(Clone)]
struct Style {
    freedraw: bool,
    zoom: f64,
    scroll: [f64; 2],
    offset: [f64; 2],
    color: gdk::RGBA,
    size: f64,
}

struct InkStroke {
    id: u64,
    style: Style,
    simulate: bool,
    points: Vec<[f64; 3]>,
}

enum Mode {
    Idle,
    /// Tip down, waiting to learn the active tool from the page.
    Pending,
    /// Moves go to the page as they come (non-pencil tools).
    Stream,
    /// Pencil: ink drawn natively, stroke sent at pen-up.
    Ink(InkStroke),
}

struct PenState {
    mode: Mode,
    /// Every sample of the current stroke, starting with the tip-down.
    stroke: Vec<Sample>,
    /// Stream-mode moves not yet flushed.
    queue: Vec<Sample>,
    scheduled: bool,
    /// Style from the previous stroke: lets ink start before the page answers.
    last_style: Option<Style>,
    next_id: u64,
    /// Page rect (left, top, right, bottom) of the focused text field, if any.
    editable: Option<[f64; 4]>,
}

type State = Rc<RefCell<PenState>>;

/// Page-side helpers. Tap state lives on `window` because a tap's down and up
/// arrive in different scripts.
const HELPERS: &str = "const pen = window.__excalidrawPen ??= { downAt: null, moved: 0 };\n\
const send = (kind, s, buttons) => {\n\
  const el = document.elementFromPoint(s.x, s.y) ?? document.documentElement;\n\
  el.dispatchEvent(new PointerEvent(kind, {\n\
    bubbles: true, cancelable: true, composed: true,\n\
    pointerId: 1, pointerType: 'pen', isPrimary: true,\n\
    clientX: s.x, clientY: s.y, pressure: s.p, buttons,\n\
    button: 0, width: 1, height: 1,\n\
  }));\n\
  return el;\n\
};\n\
// Native pen presses are swallowed, so taps on UI buttons need the\n\
// compatibility mouse events a browser would send.\n\
const mouse = (kind, el, s, buttons) => el.dispatchEvent(new MouseEvent(kind, {\n\
  bubbles: true, cancelable: true, composed: true, view: window,\n\
  clientX: s.x, clientY: s.y, screenX: s.x, screenY: s.y,\n\
  button: 0, buttons, detail: 1,\n\
}));\n";

/// Reports the focused text field's rect, so pen presses on it can go to WebKit
/// natively: synthetic events can't place the caret or select text.
const EDITABLE_JS: &str = "(() => {\n\
  const post = () => {\n\
    const el = document.activeElement;\n\
    const text = el?.isContentEditable || el?.matches?.('textarea, input:not([type=checkbox],[type=radio],[type=range],[type=color],[type=button],[type=submit])');\n\
    const r = text ? el.getBoundingClientRect() : null;\n\
    window.webkit.messageHandlers.penEditable.postMessage(r ? [r.left, r.top, r.right, r.bottom] : []);\n\
  };\n\
  for (const ev of ['focusin', 'focusout', 'resize']) addEventListener(ev, post);\n\
  addEventListener('scroll', post, true);\n\
})();\n";

/// Returns the Excalidraw state `parse_style` reads ('' before the app is up).
/// "freedraw" only when the tip-down really started a freedraw element, so a
/// pencil tap on the toolbar still behaves as a tap.
const STYLE_JS: &str = "const api = window.excalidrawAPI;\n\
if (!api) return '';\n\
const st = api.getAppState();\n\
return [st.newElement?.type === 'freedraw' ? 'freedraw' : st.activeTool.type,\n\
  st.zoom.value, st.scrollX, st.scrollY, st.offsetLeft, st.offsetTop,\n\
  st.currentItemStrokeColor, st.currentItemStrokeWidth, st.currentItemOpacity, st.theme].join('|');\n";

/// Puts the stroke's points into Excalidraw's in-progress freedraw element,
/// with the same math as its own move handler. Excalidraw throttles that
/// handler to one call per frame, so replayed moves would collapse into one;
/// the pen-up handler's mutateElement then commits these points.
const COMMIT_JS: &str = "const api = window.excalidrawAPI, st = api?.getAppState(), el = st?.newElement;\n\
if (el?.type === 'freedraw') {\n\
  const z = st.zoom.value, pts = [...el.points], pr = [...el.pressures];\n\
  for (const m of MOVES) {\n\
    const dx = (m.x - st.offsetLeft) / z - st.scrollX - el.x, dy = (m.y - st.offsetTop) / z - st.scrollY - el.y;\n\
    const l = pts[pts.length - 1];\n\
    if (l && l[0] === dx && l[1] === dy) continue;\n\
    pts.push([dx, dy]);\n\
    if (!el.simulatePressure) pr.push(m.p);\n\
  }\n\
  el.points = pts; el.pressures = pr;\n\
  pen.downAt = null; // a stroke, not a tap: no click\n\
} else {\n\
  for (const m of MOVES) {\n\
    if (pen.downAt) pen.moved = Math.max(pen.moved, Math.hypot(m.x - pen.downAt.x, m.y - pen.downAt.y));\n\
    send('pointermove', m, 1);\n\
  }\n\
}\n";

fn events_js(samples: &[Sample]) -> String {
    let mut js = String::new();
    for &Sample { kind, x, y, p } in samples {
        let s = format!("{{x:{x},y:{y},p:{p}}}");
        js.push_str(&match kind {
            Kind::Down => format!(
                "pen.downAt = {s}; pen.moved = 0;\n\
                 mouse('mousedown', send('pointerdown', {s}, 1), {s}, 1);\n"
            ),
            Kind::Move => format!(
                "if (pen.downAt) pen.moved = Math.max(pen.moved, Math.hypot({x} - pen.downAt.x, {y} - pen.downAt.y));\n\
                 send('pointermove', {s}, 1);\n"
            ),
            Kind::Up => format!(
                "{{ const el = send('pointerup', {s}, 0);\n\
                 mouse('mouseup', el, {s}, 0);\n\
                 if (pen.downAt && pen.moved < 8) mouse('click', el, {s}, 0);\n\
                 pen.downAt = null; }}\n"
            ),
        });
    }
    js
}

fn run(wv: &WebView, samples: &[Sample]) {
    let js = format!("(() => {{\n{HELPERS}{}}})()", events_js(samples));
    wv.evaluate_javascript(&js, None, None, None::<&gtk::gio::Cancellable>, |_| {});
}

/// CSS `invert(93%) hue-rotate(180deg)`: Excalidraw's dark-mode canvas filter.
fn dark_filter(c: gdk::RGBA) -> gdk::RGBA {
    let inv = |v: f32| 0.93 + v * (1.0 - 2.0 * 0.93);
    let (r, g, b) = (inv(c.red()), inv(c.green()), inv(c.blue()));
    let m = |a: f32, b2: f32, c2: f32| (a * r + b2 * g + c2 * b).clamp(0.0, 1.0);
    gdk::RGBA::new(m(-0.574, 1.43, 0.144), m(0.426, 0.43, 0.144), m(0.426, 1.43, -0.856), c.alpha())
}

fn parse_style(s: &str) -> Option<Style> {
    let f: Vec<&str> = s.split('|').collect();
    let [tool, zoom, sx, sy, ox, oy, color, width, opacity, theme] = f[..] else {
        return None;
    };
    let num = |v: &str| v.parse::<f64>().ok();
    let mut color = gdk::RGBA::parse(color).ok()?;
    color.set_alpha(color.alpha() * (num(opacity)? / 100.0) as f32);
    if theme == "dark" {
        color = dark_filter(color);
    }
    Some(Style {
        freedraw: tool == "freedraw",
        zoom: num(zoom)?,
        scroll: [num(sx)?, num(sy)?],
        offset: [num(ox)?, num(oy)?],
        color,
        size: num(width)? * 4.25,
    })
}

impl InkStroke {
    fn new(id: u64, style: Style, samples: &[Sample]) -> Self {
        // Excalidraw simulates pressure when the pen reports exactly 0.5.
        let mut stroke = InkStroke { id, style, simulate: samples[0].p == 0.5, points: vec![] };
        for s in samples {
            stroke.add(s);
        }
        stroke
    }

    fn add(&mut self, s: &Sample) {
        let st = &self.style;
        let p = if self.simulate { f64::NAN } else { s.p };
        self.points.push([
            (s.x - st.offset[0]) / st.zoom - st.scroll[0],
            (s.y - st.offset[1]) / st.zoom - st.scroll[1],
            p,
        ]);
    }

    /// Same outline and quadratic path Excalidraw builds, mapped to view space.
    fn draw(&self, ink: &InkView) {
        let st = &self.style;
        let view = |p: [f64; 2]| {
            [
                ((p[0] + st.scroll[0]) * st.zoom + st.offset[0]) as f32,
                ((p[1] + st.scroll[1]) * st.zoom + st.offset[1]) as f32,
            ]
        };
        let pts: Vec<[f32; 2]> = freehand::outline(&self.points, st.size, self.simulate, false)
            .into_iter()
            .map(view)
            .collect();
        let Some(&first) = pts.first() else { return };
        let b = gsk::PathBuilder::new();
        b.move_to(first[0], first[1]);
        for (i, p) in pts.iter().enumerate() {
            let n = pts[(i + 1) % pts.len()];
            b.quad_to(p[0], p[1], (p[0] + n[0]) / 2.0, (p[1] + n[1]) / 2.0);
        }
        b.line_to(first[0], first[1]);
        b.close();
        ink.set(self.id, b.to_path(), st.color);
    }
}

fn flush_queue(wv: &WebView, state: &State) {
    let samples = {
        let mut st = state.borrow_mut();
        st.scheduled = false;
        std::mem::take(&mut st.queue)
    };
    if !samples.is_empty() {
        run(wv, &samples);
    }
}

/// Stream a move, coalesced to the newest sample per display frame
/// (Excalidraw never calls getCoalescedEvents).
fn stream_move(wv: &WebView, state: &State, s: Sample) {
    let mut st = state.borrow_mut();
    st.queue.clear();
    st.queue.push(s);
    if !st.scheduled {
        st.scheduled = true;
        let state = state.clone();
        wv.add_tick_callback(move |wv, _| {
            flush_queue(wv, &state);
            glib::ControlFlow::Break
        });
    }
}

fn on_down(wv: &WebView, ink: &InkView, state: &State, s: Sample) {
    let id = {
        let mut st = state.borrow_mut();
        st.next_id += 1;
        let id = st.next_id;
        st.stroke = vec![s];
        st.queue.clear();
        st.mode = match st.last_style.clone().filter(|style| style.freedraw) {
            Some(style) => Mode::Ink(InkStroke::new(id, style, &[s])),
            None => Mode::Pending,
        };
        if let Mode::Ink(stroke) = &st.mode {
            stroke.draw(ink);
        }
        id
    };
    // `await null`: React commits the pointerdown's state in a microtask.
    let body = format!("{HELPERS}{}await null;\n{STYLE_JS}", events_js(&[s]));
    let (wv2, ink, state) = (wv.clone(), ink.clone(), state.clone());
    let cancel = None::<&gtk::gio::Cancellable>;
    wv.call_async_javascript_function(&body, None, None, None, cancel, move |r| {
        let style = r.ok().and_then(|v| parse_style(&v.to_str()));
        let mut st = state.borrow_mut();
        st.last_style = style.clone();
        if st.next_id != id {
            return; // a newer stroke already started
        }
        let freedraw = style.as_ref().is_some_and(|s| s.freedraw);
        match std::mem::replace(&mut st.mode, Mode::Stream) {
            // Pencil: (re)draw with the current style — an optimistic start
            // used the previous stroke's.
            Mode::Ink(_) | Mode::Pending if freedraw => {
                let stroke = InkStroke::new(id, style.unwrap(), &st.stroke);
                stroke.draw(&ink);
                st.mode = Mode::Ink(stroke);
            }
            Mode::Ink(_) | Mode::Pending => {
                // Not the pencil: drop native ink, catch the page up, stream from here.
                ink.remove(id);
                let moves: Vec<Sample> = st.stroke[1..].to_vec();
                drop(st);
                if !moves.is_empty() {
                    run(&wv2, &moves);
                }
            }
            other => st.mode = other, // Stream or Idle: pen-up already handled it
        }
    });
}

fn on_move(wv: &WebView, ink: &InkView, state: &State, s: Sample) {
    let mut st = state.borrow_mut();
    st.stroke.push(s);
    if let Mode::Ink(stroke) = &mut st.mode {
        stroke.add(&s);
        stroke.draw(ink);
    } else if matches!(st.mode, Mode::Stream) {
        drop(st);
        stream_move(wv, state, s);
    }
}

fn on_up(wv: &WebView, ink: &InkView, state: &State, s: Sample) {
    let mut st = state.borrow_mut();
    st.stroke.push(s);
    let stroke = std::mem::take(&mut st.stroke);
    st.queue.clear();
    match std::mem::replace(&mut st.mode, Mode::Idle) {
        Mode::Ink(ink_stroke) => {
            drop(st);
            // Whole stroke in one go; keep the native ink until Excalidraw has
            // painted the element (two animation frames), so nothing flickers.
            let moves: Vec<String> = stroke[1..stroke.len() - 1]
                .iter()
                .map(|m| format!("{{x:{},y:{},p:{}}}", m.x, m.y, m.p))
                .collect();
            let body = format!(
                "{HELPERS}const MOVES = [{}];\n{COMMIT_JS}{}\
                 await new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)));\n",
                moves.join(","),
                events_js(&[s])
            );
            let (ink, id) = (ink.clone(), ink_stroke.id);
            wv.call_async_javascript_function(&body, None, None, None, None::<&gtk::gio::Cancellable>, move |_| {
                ink.remove(id);
            });
        }
        // Still waiting for the tool: send everything we held back.
        Mode::Pending => {
            drop(st);
            run(wv, &stroke[1..]);
        }
        Mode::Stream | Mode::Idle => {
            drop(st);
            run(wv, &[s]);
        }
    }
}

/// Webview-relative position of a surface-relative event.
fn position(wv: &WebView, ev: &gdk::Event) -> Option<(f64, f64)> {
    let (x, y) = ev.position()?;
    let native = wv.native()?;
    let (sx, sy) = native.surface_transform();
    let p = native.compute_point(wv, &graphene::Point::new((x - sx) as f32, (y - sy) as f32))?;
    Some((p.x() as f64, p.y() as f64))
}

/// Attach the stylus handler to the webview; `ink` must cover it exactly.
pub fn install(wv: &WebView, ink: &InkView) {
    let state: State = Rc::new(RefCell::new(PenState {
        mode: Mode::Idle,
        stroke: vec![],
        queue: vec![],
        scheduled: false,
        last_style: None,
        next_id: 0,
        editable: None,
    }));
    let ucm = wv.user_content_manager().expect("webview without user content manager");
    ucm.register_script_message_handler("penEditable", None);
    ucm.add_script(&webkit6::UserScript::new(
        EDITABLE_JS,
        webkit6::UserContentInjectedFrames::TopFrame,
        webkit6::UserScriptInjectionTime::Start,
        &[],
        &[],
    ));
    let st = state.clone();
    ucm.connect_script_message_received(Some("penEditable"), move |_, v| {
        let at = |i| v.object_get_property_at_index(i).map_or(f64::NAN, |n| n.to_double());
        st.borrow_mut().editable = v.is_array().then(|| [at(0), at(1), at(2), at(3)]).filter(|r| !r[0].is_nan());
    });
    let ctl = gtk::EventControllerLegacy::new();
    ctl.set_propagation_phase(gtk::PropagationPhase::Capture);
    let (view, ink) = (wv.clone(), ink.clone());
    ctl.connect_event(move |_, ev| {
        // Only tablet tools carry a device tool; mouse-mode pucks stay native.
        let is_pen = ev.device_tool().is_some_and(|t| {
            !matches!(t.tool_type(), gdk::DeviceToolType::Mouse | gdk::DeviceToolType::Lens)
        });
        if !is_pen {
            return glib::Propagation::Proceed;
        }
        let button = ev.downcast_ref::<gdk::ButtonEvent>().map(|b| b.button());
        let tip_down = !matches!(state.borrow().mode, Mode::Idle);
        let kind = match ev.event_type() {
            gdk::EventType::ButtonPress if button == Some(1) => Kind::Down,
            gdk::EventType::MotionNotify if tip_down => Kind::Move,
            gdk::EventType::ButtonRelease if button == Some(1) && tip_down => Kind::Up,
            _ => return glib::Propagation::Proceed,
        };
        let Some((x, y)) = position(&view, ev) else {
            return glib::Propagation::Proceed;
        };
        let p = match kind {
            Kind::Up => 0.0,
            _ => ev.axis(gdk::AxisUse::Pressure).unwrap_or(0.5),
        };
        let s = Sample { kind, x, y, p };
        // Tip down on the focused text field: let WebKit take the whole press
        // (it is Idle, so its moves and release pass through above) to place
        // the caret and select text; re-ask for a keyboard dismissed earlier.
        let on_field = |[l, t, r, b]: [f64; 4]| (l..=r).contains(&x) && (t..=b).contains(&y);
        if matches!(kind, Kind::Down) && state.borrow().editable.is_some_and(on_field) {
            if let Some(osk) = view.input_method_context().and_downcast::<crate::osk::OskContext>() {
                osk.show_keyboard();
            }
            return glib::Propagation::Proceed;
        }
        match kind {
            Kind::Down => on_down(&view, &ink, &state, s),
            Kind::Move => on_move(&view, &ink, &state, s),
            Kind::Up => on_up(&view, &ink, &state, s),
        }
        // Stop WebKit's own mouse handling of the pen: no duplicate
        // mousedown/click, no text selection, no drag heuristics.
        glib::Propagation::Stop
    });
    wv.add_controller(ctl);
}
