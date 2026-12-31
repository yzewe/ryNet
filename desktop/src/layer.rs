use std::cell::{Cell, RefCell};
use std::ops::ControlFlow;
use std::os::fd::{AsFd, AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::rc::{Rc, Weak};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use i_slint_core::InternalToken;
use i_slint_core::cursor::{MouseCursorHandling, MouseCursorInner};
use i_slint_core::items::BuiltInMouseCursor;
use i_slint_core::window::{WindowAdapterInternal, WindowProperties};
use slint::platform::software_renderer::{PremultipliedRgbaColor, RepaintBufferType, SoftwareRenderer, TargetPixel};
use slint::platform::{Clipboard, EventLoopProxy, Key, Platform, PointerEventButton, Renderer, WindowAdapter, WindowEvent};
use slint::{LogicalPosition, LogicalSize, PhysicalSize, PlatformError, SharedString, Timer, Window, WindowSize};
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::*;
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum, delegate_noop};
use wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_device_v1::{Shape, WpCursorShapeDeviceV1};
use wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_manager_v1::WpCursorShapeManagerV1;
use wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1;
use wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_v1::{self, WpFractionalScaleV1};
use wayland_protocols::wp::viewporter::client::wp_viewport::WpViewport;
use wayland_protocols::wp::viewporter::client::wp_viewporter::WpViewporter;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::{Layer, ZwlrLayerShellV1};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{self, Anchor, KeyboardInteractivity, ZwlrLayerSurfaceV1};

use crate::mini::{self, Side};

const GAP: i32 = 8;
const PANEL: f32 = 64.0;
const WAIT: Duration = Duration::from_millis(80);
const NOTCH: f32 = 60.0;
const SPARE: usize = 3;

thread_local! {
    static NEXT: RefCell<Option<Rc<Sheet>>> = const { RefCell::new(None) };
    static WIRE: RefCell<Option<Wire>> = const { RefCell::new(None) };
}

pub fn wayland() -> bool {
    ["WAYLAND_DISPLAY", "WAYLAND_SOCKET"].iter().any(|k| std::env::var_os(k).is_some_and(|v| !v.is_empty()))
}

pub struct Shell(pub i_slint_backend_winit::Backend);

impl Platform for Shell {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        match NEXT.with(|n| n.borrow_mut().take()) {
            Some(sheet) => Ok(sheet),
            None => self.0.create_window_adapter(),
        }
    }

    fn run_event_loop(&self) -> Result<(), PlatformError> {
        self.0.run_event_loop()
    }

    fn process_events(&self, timeout: Option<Duration>, token: InternalToken) -> Result<ControlFlow<()>, PlatformError> {
        self.0.process_events(timeout, token)
    }

    fn bind_context(&self, ctx: i_slint_core::SlintContextWeak, token: InternalToken) {
        self.0.bind_context(ctx, token);
    }

    fn new_event_loop_proxy(&self) -> Option<Box<dyn EventLoopProxy>> {
        self.0.new_event_loop_proxy()
    }

    fn duration_since_start(&self) -> Duration {
        self.0.duration_since_start()
    }

    fn click_interval(&self) -> Duration {
        self.0.click_interval()
    }

    fn cursor_flash_cycle(&self) -> Duration {
        self.0.cursor_flash_cycle()
    }

    fn set_clipboard_text(&self, text: &str, clipboard: Clipboard) {
        self.0.set_clipboard_text(text, clipboard);
    }

    fn clipboard_text(&self, clipboard: Clipboard) -> Option<String> {
        self.0.clipboard_text(clipboard)
    }

    fn debug_log(&self, arguments: std::fmt::Arguments) {
        self.0.debug_log(arguments);
    }

    fn open_url(&self, url: &str) -> Result<(), PlatformError> {
        self.0.open_url(url)
    }
}

#[repr(transparent)]
#[derive(Clone, Copy)]
struct Px(u32);

impl TargetPixel for Px {
    fn blend(&mut self, color: PremultipliedRgbaColor) {
        let [blue, green, red, alpha] = self.0.to_le_bytes();
        let mut c = PremultipliedRgbaColor { red, green, blue, alpha };
        c.blend(color);
        *self = Px(u32::from_le_bytes([c.blue, c.green, c.red, c.alpha]));
    }

    fn from_rgb(r: u8, g: u8, b: u8) -> Self {
        Px(u32::from_le_bytes([b, g, r, 255]))
    }

    fn background() -> Self {
        Px(0)
    }
}

pub struct Sheet {
    window: Window,
    renderer: SoftwareRenderer,
    me: Weak<Sheet>,
    canvas: RefCell<Vec<Px>>,
    want: Cell<LogicalSize>,
    size: Cell<PhysicalSize>,
    room: Cell<(u32, u32)>,
    system: Cell<f32>,
    own: Cell<Option<f32>>,
    ready: Cell<bool>,
    due: Cell<bool>,
    held: Cell<bool>,
    at: Cell<LogicalPosition>,
    hint: Cell<(i32, i32)>,
}

pub fn prepare() -> Rc<Sheet> {
    let sheet = Rc::new_cyclic(|me: &Weak<Sheet>| Sheet {
        window: Window::new(me.clone()),
        renderer: SoftwareRenderer::new(),
        me: me.clone(),
        canvas: RefCell::default(),
        want: Cell::new(LogicalSize::new(1.0, 1.0)),
        size: Cell::default(),
        room: Cell::default(),
        system: Cell::new(1.0),
        own: Cell::new(None),
        ready: Cell::new(false),
        due: Cell::new(false),
        held: Cell::new(false),
        at: Cell::default(),
        hint: Cell::default(),
    });
    NEXT.with(|n| *n.borrow_mut() = Some(sheet.clone()));
    sheet
}

impl WindowAdapter for Sheet {
    fn window(&self) -> &Window {
        &self.window
    }

    fn renderer(&self) -> &dyn Renderer {
        &self.renderer
    }

    fn size(&self) -> PhysicalSize {
        self.size.get()
    }

    fn set_size(&self, _: WindowSize) {}

    fn set_visible(&self, on: bool) -> Result<(), PlatformError> {
        self.ready.set(false);
        self.held.set(false);
        self.due.set(false);
        let old = WIRE.with(|w| w.borrow_mut().take());
        drop(old);
        if on {
            let wire = Wire::open(self.me.clone()).ok_or("no layer shell")?;
            WIRE.with(|w| *w.borrow_mut() = Some(wire));
        }
        Ok(())
    }

    fn request_redraw(&self) {
        if !self.due.replace(true) && !self.held.get() {
            let me = self.me.clone();
            Timer::single_shot(Duration::ZERO, move || {
                if let Some(s) = me.upgrade().filter(|s| s.due.get()) {
                    s.draw();
                }
            });
        }
    }

    fn update_window_properties(&self, properties: WindowProperties<'_>) {
        let size = properties.layout_constraints().preferred;
        if self.want.replace(size) != size {
            let (w, h) = self.asks();
            wire(|x| x.resize(w, h));
        }
    }

    fn internal(&self, _: InternalToken) -> Option<&dyn WindowAdapterInternal> {
        Some(self)
    }
}

impl WindowAdapterInternal for Sheet {
    fn set_mouse_cursor(&self, cursor: MouseCursorInner) -> MouseCursorHandling {
        let hand = matches!(cursor, MouseCursorInner::BuiltIn(BuiltInMouseCursor::Pointer));
        wire(|x| x.point(if hand { Shape::Pointer } else { Shape::Default }));
        MouseCursorHandling::Platform
    }
}

fn wire(f: impl FnOnce(&mut Wire)) {
    WIRE.with(|w| {
        if let Some(w) = w.borrow_mut().as_mut() {
            f(w);
            let _ = w.conn.flush();
        }
    });
}

impl Sheet {
    pub fn aim(&self, own: Option<f32>, hint: (i32, i32)) {
        self.own.set(own);
        self.hint.set(hint);
    }

    pub fn scale(&self) -> f32 {
        self.own.get().unwrap_or(self.system.get())
    }

    fn asks(&self) -> (u32, u32) {
        let (want, k) = (self.want.get(), self.scale() / self.system.get());
        ((want.width * k).ceil().max(1.0) as u32, (want.height * k).ceil().max(1.0) as u32)
    }

    fn tell(&self, e: WindowEvent) {
        let _ = self.window.dispatch_event_with_result(e);
    }

    fn fit(&self) {
        let ((w, h), sys, k) = (self.room.get(), self.system.get(), self.scale());
        let size = PhysicalSize::new((w as f32 * sys).round() as u32, (h as f32 * sys).round() as u32);
        if (self.window.scale_factor() - k).abs() > 0.001 {
            self.tell(WindowEvent::ScaleFactorChanged { scale_factor: k });
        }
        if self.size.replace(size) != size {
            self.tell(WindowEvent::Resized { size: size.to_logical(k) });
        }
    }

    fn draw(&self) {
        if !self.ready.get() {
            return;
        }
        self.due.set(false);
        slint::platform::update_timers_and_animations();
        let size = self.size.get();
        let (w, h) = (size.width as usize, size.height as usize);
        let mut canvas = self.canvas.borrow_mut();
        let fresh = canvas.len() != w * h;
        if fresh {
            canvas.clear();
            canvas.resize(w * h, Px(0));
        }
        self.renderer.set_repaint_buffer_type(if fresh { RepaintBufferType::NewBuffer } else { RepaintBufferType::ReusedBuffer });
        let changed = self.renderer.render(&mut canvas, w);
        let rects: Vec<_> = changed.iter().map(|(p, s)| (p.x, p.y, s.width as i32, s.height as i32)).collect();
        if rects.is_empty() && !self.window.has_active_animations() {
            return;
        }
        wire(|x| self.held.set(x.paint(&canvas, size, &rects)));
    }

    fn position(&self, x: f64, y: f64) -> LogicalPosition {
        let k = self.system.get() / self.scale();
        let at = LogicalPosition::new(x as f32 * k, y as f32 * k);
        self.at.set(at);
        at
    }

    fn take(self: &Rc<Self>, n: News) {
        match n {
            News::Room(w, h) => {
                mini::fits((h as f32 - PANEL) * self.system.get() / self.scale());
                let me = self.me.clone();
                Timer::single_shot(WAIT, move || {
                    if let Some(s) = me.upgrade() {
                        let (x, y) = s.hint.get();
                        let known = (x, y) != (0, 0) && (0..=w as i32).contains(&x) && (0..=h as i32).contains(&y);
                        s.place(if known { (x as f64, y as f64) } else { (w as f64 / 2.0 + h as f64, 0.0) });
                    }
                });
            }
            News::Place(x, y) => self.place((x, y)),
            News::Scale(k) => {
                if self.system.replace(k) != k {
                    let (w, h) = self.asks();
                    wire(|x| x.resize(w, h));
                    if self.ready.get() {
                        self.fit();
                        self.request_redraw();
                    }
                }
            }
            News::Size(w, h) => {
                let (a, b) = self.asks();
                self.room.set((if w > 0 { w } else { a }, if h > 0 { h } else { b }));
                self.fit();
                if !self.ready.replace(true) {
                    self.canvas.borrow_mut().clear();
                    mini::shown();
                }
                self.draw();
            }
            News::Frame => {
                self.held.set(false);
                if self.due.get() || self.window.has_active_animations() {
                    self.draw();
                }
            }
            News::Move(x, y) => {
                let position = self.position(x, y);
                self.tell(WindowEvent::PointerMoved { position });
            }
            News::Press(code, on) => {
                let button = match code {
                    0x110 => PointerEventButton::Left,
                    0x111 => PointerEventButton::Right,
                    0x112 => PointerEventButton::Middle,
                    _ => PointerEventButton::Other,
                };
                let position = self.at.get();
                self.tell(if on { WindowEvent::PointerPressed { position, button } } else { WindowEvent::PointerReleased { position, button } });
            }
            News::Wheel(x, y) => self.tell(WindowEvent::PointerScrolled { position: self.at.get(), delta_x: x, delta_y: y }),
            News::Exit => self.tell(WindowEvent::PointerExited),
            News::Key(text, true) => self.tell(WindowEvent::KeyPressed { text }),
            News::Key(text, false) => self.tell(WindowEvent::KeyReleased { text }),
            News::Active(on) => self.tell(WindowEvent::WindowActiveChanged(on)),
            News::Shut => mini::left(),
        }
    }

    fn place(&self, at: (f64, f64)) {
        let (w, h) = self.asks();
        wire(|x| x.place(at, w, h));
    }
}

enum News {
    Room(u32, u32),
    Place(f64, f64),
    Scale(f32),
    Size(u32, u32),
    Frame,
    Move(f64, f64),
    Press(u32, bool),
    Wheel(f32, f32),
    Exit,
    Key(SharedString, bool),
    Active(bool),
    Shut,
}

struct Pane {
    surface: wl_surface::WlSurface,
    layer: ZwlrLayerSurfaceV1,
    view: WpViewport,
}

impl Drop for Pane {
    fn drop(&mut self) {
        self.view.destroy();
        self.layer.destroy();
        self.surface.destroy();
    }
}

struct Pool {
    size: PhysicalSize,
    map: *mut u8,
    len: usize,
    buffers: Vec<wl_buffer::WlBuffer>,
}

impl Drop for Pool {
    fn drop(&mut self) {
        self.buffers.iter().for_each(|b| b.destroy());
        unsafe { libc::munmap(self.map.cast(), self.len) };
    }
}

struct Net {
    compositor: wl_compositor::WlCompositor,
    shm: wl_shm::WlShm,
    shell: ZwlrLayerShellV1,
    views: WpViewporter,
    ratios: Option<WpFractionalScaleManagerV1>,
    shapes: Option<WpCursorShapeManagerV1>,
    outputs: Vec<wl_output::WlOutput>,
    pointer: Option<wl_pointer::WlPointer>,
    shape: Option<WpCursorShapeDeviceV1>,
    keys: bool,
    touch: bool,
    serial: u32,
    looks: Shape,
    shift: bool,
    wheel: bool,
    over: bool,
    net: Option<Pane>,
    dot: Option<Pool>,
    sheet: Option<Pane>,
    output: Option<wl_output::WlOutput>,
    room: (u32, u32),
    turn: usize,
    taken: Vec<bool>,
    news: Vec<News>,
}

struct Wire {
    conn: Connection,
    queue: EventQueue<Net>,
    net: Net,
    pool: Option<Pool>,
    sheet: Weak<Sheet>,
    go: Sender<()>,
    _stop: UnixStream,
}

fn listen(fd: OwnedFd, stop: UnixStream, go: Receiver<()>) {
    let mut on = [&fd as &dyn AsRawFd, &stop].map(|f| libc::pollfd { fd: f.as_raw_fd(), events: libc::POLLIN, revents: 0 });
    loop {
        let n = unsafe { libc::poll(on.as_mut_ptr(), 2, -1) };
        if n < 0 && std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
            continue;
        }
        if n < 0 || on[1].revents != 0 || slint::invoke_from_event_loop(pump).is_err() || go.recv().is_err() {
            return;
        }
    }
}

fn pump() {
    let got = WIRE.with(|w| {
        let mut w = w.borrow_mut();
        let w = w.as_mut()?;
        let read = w.queue.prepare_read().map(|g| g.read());
        let broken = matches!(read, Some(Err(wayland_client::backend::WaylandError::Protocol(_))));
        if broken || w.queue.dispatch_pending(&mut w.net).is_err() {
            w.net.news.push(News::Shut);
        }
        let _ = w.conn.flush();
        let _ = w.go.send(());
        Some((w.sheet.upgrade()?, std::mem::take(&mut w.net.news)))
    });
    if let Some((sheet, news)) = got {
        news.into_iter().for_each(|n| sheet.take(n));
    }
}

fn memory(len: usize) -> Option<(OwnedFd, *mut u8)> {
    unsafe {
        let fd = libc::memfd_create(c"rynet".as_ptr(), libc::MFD_CLOEXEC);
        if fd < 0 {
            return None;
        }
        let fd = OwnedFd::from_raw_fd(fd);
        if libc::ftruncate(fd.as_raw_fd(), len as libc::off_t) != 0 {
            return None;
        }
        let map = libc::mmap(std::ptr::null_mut(), len, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_SHARED, fd.as_raw_fd(), 0);
        (map != libc::MAP_FAILED).then_some((fd, map.cast()))
    }
}

impl Net {
    fn pool(&self, qh: &QueueHandle<Net>, size: PhysicalSize, n: usize) -> Option<Pool> {
        let (w, h) = (size.width as i32, size.height as i32);
        let one = (w * h * 4) as usize;
        let (fd, map) = memory(one * n)?;
        let pool = self.shm.create_pool(fd.as_fd(), (one * n) as i32, qh, ());
        let buffers = (0..n).map(|i| pool.create_buffer((one * i) as i32, w, h, w * 4, wl_shm::Format::Argb8888, qh, (self.turn, i))).collect();
        pool.destroy();
        Some(Pool { size, map, len: one * n, buffers })
    }

    fn pane(&self, qh: &QueueHandle<Net>, sheet: bool) -> Pane {
        let surface = self.compositor.create_surface(qh, ());
        let layer = self.shell.get_layer_surface(&surface, self.output.as_ref(), Layer::Overlay, "rynet-mini".into(), qh, sheet);
        let view = self.views.get_viewport(&surface, qh, ());
        Pane { surface, layer, view }
    }

    fn on_sheet(&self, s: &wl_surface::WlSurface) -> bool {
        self.sheet.as_ref().is_some_and(|p| p.surface == *s)
    }
}

impl Wire {
    fn open(sheet: Weak<Sheet>) -> Option<Wire> {
        let conn = Connection::connect_to_env().ok()?;
        let (globals, queue) = registry_queue_init::<Net>(&conn).ok()?;
        let qh = queue.handle();
        let seat = globals.bind::<wl_seat::WlSeat, _, _>(&qh, 1..=8, ()).ok()?;
        let _ = seat;
        let outputs = globals.contents().with_list(|all| {
            let mine = all.iter().filter(|g| g.interface == wl_output::WlOutput::interface().name);
            mine.map(|g| globals.registry().bind(g.name, g.version.min(4), &qh, ())).collect()
        });
        let mut net = Net {
            compositor: globals.bind(&qh, 4..=6, ()).ok()?,
            shm: globals.bind(&qh, 1..=1, ()).ok()?,
            shell: globals.bind(&qh, 1..=4, ()).ok()?,
            views: globals.bind(&qh, 1..=1, ()).ok()?,
            ratios: globals.bind(&qh, 1..=1, ()).ok(),
            shapes: globals.bind(&qh, 1..=1, ()).ok(),
            outputs,
            pointer: None,
            shape: None,
            keys: false,
            touch: false,
            serial: 0,
            looks: Shape::Default,
            shift: false,
            wheel: false,
            over: false,
            net: None,
            dot: None,
            sheet: None,
            output: None,
            room: (0, 0),
            turn: 0,
            taken: Vec::new(),
            news: Vec::new(),
        };
        let pane = net.pane(&qh, false);
        pane.layer.set_anchor(Anchor::all());
        pane.layer.set_exclusive_zone(-1);
        pane.surface.commit();
        net.net = Some(pane);
        conn.flush().ok()?;
        let fd = conn.as_fd().try_clone_to_owned().ok()?;
        let (stop, end) = UnixStream::pair().ok()?;
        let (go, went) = channel();
        std::thread::Builder::new().name("mini".into()).spawn(move || listen(fd, end, went)).ok()?;
        Some(Wire { conn, queue, net, pool: None, sheet, go, _stop: stop })
    }

    fn place(&mut self, at: (f64, f64), w: u32, h: u32) {
        let n = &mut self.net;
        if n.sheet.is_some() || n.room.0 == 0 {
            return;
        }
        let qh = self.queue.handle();
        let room = (n.room.0 as i32, n.room.1 as i32);
        let at = (at.0 as i32, at.1 as i32);
        let side = mini::side(at, [0, 0, room.0, room.1]);
        let slide = |at: i32, size: u32, room: i32| (at - size as i32 / 2).clamp(GAP, (room - size as i32 - GAP).max(GAP));
        let (x, y) = (slide(at.0, w, room.0), slide(at.1, h, room.1));
        let p = n.pane(&qh, true);
        match side {
            Side::Top => p.layer.set_anchor(Anchor::Top | Anchor::Left),
            Side::Bottom => p.layer.set_anchor(Anchor::Bottom | Anchor::Left),
            Side::Left => p.layer.set_anchor(Anchor::Left | Anchor::Top),
            Side::Right => p.layer.set_anchor(Anchor::Right | Anchor::Top),
        }
        match side {
            Side::Top | Side::Bottom => p.layer.set_margin(GAP, 0, GAP, x),
            Side::Left | Side::Right => p.layer.set_margin(y, GAP, 0, GAP),
        }
        let asks = p.layer.version() >= 4;
        p.layer.set_keyboard_interactivity(if asks { KeyboardInteractivity::OnDemand } else { KeyboardInteractivity::Exclusive });
        p.layer.set_size(w, h);
        if let Some(r) = &n.ratios {
            r.get_fractional_scale(&p.surface, &qh, ());
        }
        p.surface.commit();
        n.sheet = Some(p);
        mini::rises(side);
    }

    fn resize(&mut self, w: u32, h: u32) {
        if let Some(p) = &self.net.sheet {
            p.layer.set_size(w, h);
            p.surface.commit();
        }
    }

    fn point(&mut self, looks: Shape) {
        let n = &mut self.net;
        n.looks = looks;
        if let Some(s) = n.shape.as_ref().filter(|_| n.over) {
            s.set_shape(n.serial, looks);
        }
    }

    fn paint(&mut self, canvas: &[Px], size: PhysicalSize, rects: &[(i32, i32, i32, i32)]) -> bool {
        let qh = self.queue.handle();
        if self.pool.as_ref().is_none_or(|p| p.size != size) {
            self.net.turn += 1;
            self.net.taken = vec![false; SPARE];
            self.pool = self.net.pool(&qh, size, SPARE);
        }
        let (Some(pool), Some(p)) = (&self.pool, &self.net.sheet) else { return false };
        let i = self.net.taken.iter().position(|t| !t).unwrap_or(0);
        let one = pool.len / SPARE;
        unsafe { std::ptr::copy_nonoverlapping(canvas.as_ptr().cast::<u8>(), pool.map.add(one * i), one.min(canvas.len() * 4)) };
        self.net.taken[i] = true;
        p.surface.attach(Some(&pool.buffers[i]), 0, 0);
        rects.iter().for_each(|r| p.surface.damage_buffer(r.0, r.1, r.2, r.3));
        p.surface.frame(&qh, ());
        p.surface.commit();
        true
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Net {
    fn event(_: &mut Self, _: &wl_registry::WlRegistry, _: wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<ZwlrLayerSurfaceV1, bool> for Net {
    fn event(n: &mut Self, l: &ZwlrLayerSurfaceV1, e: zwlr_layer_surface_v1::Event, sheet: &bool, _: &Connection, qh: &QueueHandle<Self>) {
        let zwlr_layer_surface_v1::Event::Configure { serial, width, height } = e else {
            n.news.push(News::Shut);
            return;
        };
        l.ack_configure(serial);
        if *sheet {
            if let Some(p) = &n.sheet {
                p.view.set_destination(width.max(1) as i32, height.max(1) as i32);
            }
            n.news.push(News::Size(width, height));
            return;
        }
        let Some(p) = &n.net else { return };
        p.view.set_destination(width.max(1) as i32, height.max(1) as i32);
        if n.room.0 == 0 {
            if let Some(pool) = n.pool(qh, PhysicalSize::new(1, 1), 1) {
                p.surface.attach(Some(&pool.buffers[0]), 0, 0);
                p.surface.damage_buffer(0, 0, 1, 1);
                n.dot = Some(pool);
            }
            n.news.push(News::Room(width, height));
        }
        p.surface.commit();
        n.room = (width, height);
    }
}

impl Dispatch<wl_surface::WlSurface, ()> for Net {
    fn event(n: &mut Self, s: &wl_surface::WlSurface, e: wl_surface::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match e {
            wl_surface::Event::Enter { output } if n.outputs.contains(&output) => n.output = Some(output),
            wl_surface::Event::PreferredBufferScale { factor } if n.ratios.is_none() && n.on_sheet(s) => n.news.push(News::Scale(factor as f32)),
            _ => {}
        }
    }
}

impl Dispatch<WpFractionalScaleV1, ()> for Net {
    fn event(n: &mut Self, _: &WpFractionalScaleV1, e: wp_fractional_scale_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = e {
            n.news.push(News::Scale(scale as f32 / 120.0));
        }
    }
}

impl Dispatch<wl_callback::WlCallback, ()> for Net {
    fn event(n: &mut Self, _: &wl_callback::WlCallback, _: wl_callback::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        n.news.push(News::Frame);
    }
}

impl Dispatch<wl_buffer::WlBuffer, (usize, usize)> for Net {
    fn event(n: &mut Self, _: &wl_buffer::WlBuffer, _: wl_buffer::Event, at: &(usize, usize), _: &Connection, _: &QueueHandle<Self>) {
        if let Some(t) = n.taken.get_mut(at.1).filter(|_| at.0 == n.turn) {
            *t = false;
        }
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for Net {
    fn event(n: &mut Self, seat: &wl_seat::WlSeat, e: wl_seat::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
        let wl_seat::Event::Capabilities { capabilities: WEnum::Value(has) } = e else { return };
        if has.contains(wl_seat::Capability::Pointer) && n.pointer.is_none() {
            let p = seat.get_pointer(qh, ());
            n.shape = n.shapes.as_ref().map(|s| s.get_pointer(&p, qh, ()));
            n.pointer = Some(p);
        }
        if has.contains(wl_seat::Capability::Keyboard) && !std::mem::replace(&mut n.keys, true) {
            seat.get_keyboard(qh, ());
        }
        if has.contains(wl_seat::Capability::Touch) && !std::mem::replace(&mut n.touch, true) {
            seat.get_touch(qh, ());
        }
    }
}

impl Dispatch<wl_pointer::WlPointer, ()> for Net {
    fn event(n: &mut Self, _: &wl_pointer::WlPointer, e: wl_pointer::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        use wl_pointer::{Axis, AxisSource, ButtonState, Event};
        let roll = |axis, v| if axis == WEnum::Value(Axis::VerticalScroll) { News::Wheel(0.0, v) } else { News::Wheel(v, 0.0) };
        match e {
            Event::Enter { serial, surface, surface_x, surface_y } => {
                n.over = n.on_sheet(&surface);
                n.serial = serial;
                if let Some(s) = &n.shape {
                    s.set_shape(serial, if n.over { n.looks } else { Shape::Default });
                }
                n.news.push(if n.over { News::Move(surface_x, surface_y) } else { News::Place(surface_x, surface_y) });
            }
            Event::Leave { .. } if std::mem::take(&mut n.over) => n.news.push(News::Exit),
            Event::Motion { surface_x, surface_y, .. } if n.over => n.news.push(News::Move(surface_x, surface_y)),
            Event::Button { button, state, .. } if n.over => n.news.push(News::Press(button, state == WEnum::Value(ButtonState::Pressed))),
            Event::Button { state: WEnum::Value(ButtonState::Pressed), .. } => n.news.push(News::Shut),
            Event::AxisSource { axis_source } => n.wheel = axis_source == WEnum::Value(AxisSource::Wheel),
            Event::AxisValue120 { axis, value120 } if n.over => n.news.push(roll(axis, -value120 as f32 / 120.0 * NOTCH)),
            Event::Axis { axis, value, .. } if n.over && !n.wheel => n.news.push(roll(axis, -value as f32)),
            Event::Frame => n.wheel = false,
            _ => {}
        }
    }
}

impl Dispatch<wl_touch::WlTouch, ()> for Net {
    fn event(n: &mut Self, _: &wl_touch::WlTouch, e: wl_touch::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match e {
            wl_touch::Event::Down { surface, x, y, .. } if n.on_sheet(&surface) => {
                n.over = true;
                n.news.extend([News::Move(x, y), News::Press(0x110, true)]);
            }
            wl_touch::Event::Down { .. } => n.news.push(News::Shut),
            wl_touch::Event::Motion { x, y, .. } if n.over => n.news.push(News::Move(x, y)),
            wl_touch::Event::Up { .. } if std::mem::take(&mut n.over) => n.news.extend([News::Press(0x110, false), News::Exit]),
            _ => {}
        }
    }
}

impl Dispatch<wl_keyboard::WlKeyboard, ()> for Net {
    fn event(n: &mut Self, _: &wl_keyboard::WlKeyboard, e: wl_keyboard::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match e {
            wl_keyboard::Event::Enter { surface, .. } if n.on_sheet(&surface) => n.news.push(News::Active(true)),
            wl_keyboard::Event::Leave { surface, .. } if n.on_sheet(&surface) => n.news.push(News::Shut),
            wl_keyboard::Event::Key { key, state, .. } => {
                let on = state == WEnum::Value(wl_keyboard::KeyState::Pressed);
                let key = match key {
                    1 => Key::Escape,
                    15 if n.shift => Key::Backtab,
                    15 => Key::Tab,
                    28 | 96 => Key::Return,
                    57 => Key::Space,
                    42 | 54 => {
                        n.shift = on;
                        Key::Shift
                    }
                    103 => Key::UpArrow,
                    105 => Key::LeftArrow,
                    106 => Key::RightArrow,
                    108 => Key::DownArrow,
                    _ => return,
                };
                n.news.push(News::Key(key.into(), on));
            }
            _ => {}
        }
    }
}

delegate_noop!(Net: wl_compositor::WlCompositor);
delegate_noop!(Net: ignore wl_shm::WlShm);
delegate_noop!(Net: wl_shm_pool::WlShmPool);
delegate_noop!(Net: ignore wl_output::WlOutput);
delegate_noop!(Net: ZwlrLayerShellV1);
delegate_noop!(Net: WpViewporter);
delegate_noop!(Net: WpViewport);
delegate_noop!(Net: WpFractionalScaleManagerV1);
delegate_noop!(Net: WpCursorShapeManagerV1);
delegate_noop!(Net: WpCursorShapeDeviceV1);
