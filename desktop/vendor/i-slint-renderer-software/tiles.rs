use super::*;
use alloc::boxed::Box;
use core::marker::PhantomData;
use core::ops::Range;
use core::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::OnceLock;

const TILE_WIDTH: i16 = 512;
const TILE_HEIGHT: i16 = 64;
const SLICE: u64 = 4_000_000 * 16;

static PACE: AtomicU64 = AtomicU64::new(32);

enum What {
    Solid(draw_functions::SolidColor),
    Rounded(RoundedRectangle),
    Texture(SceneTexture<'static>),
    Buffer(SharedBufferCommand),
    Linear(LinearGradientCommand),
    Radial(RadialGradientCommand),
    Conic(ConicGradientCommand),
    Shadow(Box<BoxShadowCommand>),
    Dots(Box<dots::Dots>),
    #[cfg(feature = "path")]
    Path(Box<PathOp>),
}

struct Op {
    geometry: PhysicalRect,
    clips: Range<u32>,
    what: What,
}

#[cfg(feature = "path")]
struct PathOp {
    commands: Vec<path::Command>,
    place: PhysicalRect,
    paint: path::Paint,
    style: PathStyle,
    rounded: Vec<RoundedClip>,
    mask: OnceLock<Vec<u8>>,
}

#[cfg(feature = "path")]
enum PathStyle {
    Fill(FillRule),
    Stroke { shape: path::StrokeStyle<'static>, dash: Vec<f32> },
}

#[cfg(feature = "path")]
impl PathOp {
    fn mask(&self) -> &[u8] {
        self.mask.get_or_init(|| match &self.style {
            PathStyle::Fill(rule) => {
                path::rasterize(&self.commands, &self.place, path::fill_style(*rule))
            }
            PathStyle::Stroke { shape, dash } => path::rasterize(
                &self.commands,
                &self.place,
                path::stroke_style(path::StrokeStyle { dash_array: dash, ..*shape }),
            ),
        })
    }
}

impl Op {
    fn covers(&self, area: &PhysicalRect) -> bool {
        if !self.clips.is_empty() || !self.geometry.contains_rect(area) {
            return false;
        }
        match &self.what {
            What::Solid(color) => color.0.alpha == u8::MAX,
            What::Rounded(r) => {
                let g = &self.geometry;
                r.inner_color.alpha == u8::MAX
                    && (r.width.get() == 0 || r.border_color.alpha == u8::MAX)
                    && !ShapeClip {
                        shape: RoundedShape {
                            radius: r.shape.radius,
                            left_clip: r.shape.left_clip + Length::new(area.min_x() - g.min_x()),
                            right_clip: r.shape.right_clip + Length::new(g.max_x() - area.max_x()),
                            top_clip: r.shape.top_clip + Length::new(area.min_y() - g.min_y()),
                            bottom_clip: r.shape.bottom_clip
                                + Length::new(g.max_y() - area.max_y()),
                        },
                        opaque_border: PhysicalLength::new(0),
                    }
                    .touches_corner(area.size)
            }
            _ => false,
        }
    }
}

#[derive(Default)]
pub(super) struct Recorder {
    ops: Vec<Op>,
    clips: Vec<ShapeClip>,
    pub(super) dirty: PhysicalRegion,
    pub(super) scale_factor: ScaleFactor,
}

impl Recorder {
    pub(super) fn new(scale_factor: ScaleFactor) -> Self {
        Self { scale_factor, ..Default::default() }
    }

    fn push(
        &mut self,
        geometry: PhysicalRect,
        rounded: &[RoundedClip],
        own: Option<ShapeClip>,
        what: What,
    ) {
        if !self.dirty.iter_box().any(|b| b.to_rect().intersects(&geometry)) {
            return;
        }
        let from = self.clips.len() as u32;
        self.clips.extend(shape_clips(rounded, &geometry).chain(own));
        self.ops.push(Op { geometry, clips: from..self.clips.len() as u32, what });
    }

    pub(super) fn draw<T: TargetPixel + Send + Sync>(
        &self,
        buffer: &mut [T],
        stride: usize,
        background: Option<T>,
    ) {
        let area = self.dirty.bounding_rect().to_box2d();
        if area.is_empty() {
            return;
        }
        let canvas = Canvas {
            data: buffer.as_mut_ptr(),
            stride,
            lines: buffer.len() / stride,
            _buffer: PhantomData,
        };
        let cols = (area.width() as usize).div_ceil(TILE_WIDTH as usize);
        let rows = (area.height() as usize).div_ceil(TILE_HEIGHT as usize);
        let next = AtomicUsize::new(0);
        let work = || {
            let mut out = RenderToBuffer {
                buffer: &mut canvas.share(),
                dirty_range_cache: Vec::new(),
                dirty_region: Default::default(),
                clips: Vec::new(),
            };
            loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= cols * rows {
                    break;
                }
                let x = area.min.x + (i % cols) as i16 * TILE_WIDTH;
                let y = area.min.y + (i / cols) as i16 * TILE_HEIGHT;
                let tile = euclid::Box2D::<i16, PhysicalPx>::new(
                    euclid::point2(x, y),
                    euclid::point2(
                        x.saturating_add(TILE_WIDTH).min(area.max.x),
                        y.saturating_add(TILE_HEIGHT).min(area.max.y),
                    ),
                );
                out.dirty_region = self.dirty.intersection(&tile.to_rect());
                if out.dirty_region.count > 0 {
                    self.tile(&mut out, background);
                }
            }
        };
        let pixels: u64 =
            self.dirty.iter_box().map(|b| b.width() as u64 * b.height() as u64).sum();
        let pace = PACE.load(Ordering::Relaxed);
        let began = std::time::Instant::now();
        let threads = pool::run(((pixels * pace / SLICE) as usize + 1).min(cols * rows), &work);
        if pixels > 1 << 18 {
            let spent = began.elapsed().as_nanos() as u64 * 16 * threads as u64 / pixels;
            let next = if spent < pace { (pace + spent) / 2 } else { (pace * 15 + spent) / 16 };
            PACE.store(next.clamp(8, 1024), Ordering::Relaxed);
        }
    }

    fn tile<T: TargetPixel>(
        &self,
        out: &mut RenderToBuffer<'_, Canvas<'_, T>>,
        background: Option<T>,
    ) {
        let area = out.dirty_region.bounding_rect();
        let first = self.ops.iter().rposition(|op| op.covers(&area));
        if let (None, Some(color)) = (first, background) {
            out.foreach_ranges(&area, |_, line, _, _| line.fill(color));
        }
        for op in &self.ops[first.unwrap_or(0)..] {
            if !op.geometry.intersects(&area) {
                continue;
            }
            let clips = &self.clips[op.clips.start as usize..op.clips.end as usize];
            match &op.what {
                What::Solid(c) => out.draw_shaped(op.geometry, clips, c),
                What::Rounded(c) => out.draw_shaped(op.geometry, clips, c),
                What::Texture(c) => out.draw_shaped(op.geometry, clips, c),
                What::Buffer(c) => out.draw_shaped(op.geometry, clips, &c.as_texture()),
                What::Linear(c) => out.draw_shaped(op.geometry, clips, c),
                What::Radial(c) => out.draw_shaped(op.geometry, clips, c),
                What::Conic(c) => out.draw_shaped(op.geometry, clips, c),
                What::Shadow(c) => out.draw_shaped(op.geometry, clips, &**c),
                What::Dots(c) => {
                    c.draw(&out.dirty_region.intersection(&op.geometry), out.buffer)
                }
                #[cfg(feature = "path")]
                What::Path(p) => path::draw_region(
                    p.mask(),
                    &p.place,
                    &out.dirty_region.intersection(&op.geometry),
                    &p.rounded,
                    &mut out.clips,
                    &p.paint,
                    out.buffer,
                ),
            }
        }
    }
}

impl ProcessScene for Recorder {
    fn process_scene_texture(
        &mut self,
        geometry: PhysicalRect,
        texture: SceneTexture<'static>,
        rounded_clips: &[RoundedClip],
    ) {
        self.push(geometry, rounded_clips, None, What::Texture(texture));
    }

    fn process_shared_buffer(
        &mut self,
        geometry: PhysicalRect,
        command: SharedBufferCommand,
        rounded_clips: &[RoundedClip],
    ) {
        self.push(geometry, rounded_clips, None, What::Buffer(command));
    }

    fn process_target_texture(
        &mut self,
        texture: &target_pixel_buffer::DrawTextureArgs,
        clip: PhysicalRect,
        rounded_clips: &[RoundedClip],
    ) {
        let Some((extra, geometry)) = SceneTextureExtra::from_target_texture(texture, &clip) else {
            return;
        };
        if let Some(dots) = dots::Dots::of(texture) {
            self.push(geometry, &[], None, What::Dots(Box::new(dots)));
            return;
        }
        let what = match &texture.data {
            target_pixel_buffer::TextureDataContainer::Static(source) => {
                What::Texture(SceneTexture {
                    data: source.data,
                    pixel_stride: (source.byte_stride / source.pixel_format.bpp()) as u16,
                    format: source.pixel_format,
                    extra,
                })
            }
            target_pixel_buffer::TextureDataContainer::Shared { buffer, source_rect } => {
                What::Buffer(SharedBufferCommand {
                    buffer: buffer.clone(),
                    source_rect: *source_rect,
                    extra,
                })
            }
        };
        self.push(geometry, rounded_clips, None, what);
    }

    fn process_rectangle(
        &mut self,
        args: &target_pixel_buffer::DrawRectangleArgs,
        clip: PhysicalRect,
        rounded_clips: &[RoundedClip],
    ) {
        let scale_factor = self.scale_factor;
        process_rectangle_impl(self, args, &clip, scale_factor, rounded_clips);
    }

    fn process_simple_rectangle(
        &mut self,
        geometry: PhysicalRect,
        color: PremultipliedRgbaColor,
        rounded_clips: &[RoundedClip],
    ) {
        self.push(
            geometry,
            rounded_clips,
            None,
            What::Solid(draw_functions::SolidColor(color)),
        );
    }

    fn process_rounded_rectangle(
        &mut self,
        geometry: PhysicalRect,
        data: RoundedRectangle,
        rounded_clips: &[RoundedClip],
    ) {
        self.push(geometry, rounded_clips, None, What::Rounded(data));
    }

    fn process_linear_gradient(
        &mut self,
        geometry: PhysicalRect,
        gradient: LinearGradientCommand,
        rounded_clips: &[RoundedClip],
        clip: Option<ShapeClip>,
    ) {
        self.push(geometry, rounded_clips, clip, What::Linear(gradient));
    }

    fn process_radial_gradient(
        &mut self,
        geometry: PhysicalRect,
        gradient: RadialGradientCommand,
        rounded_clips: &[RoundedClip],
        clip: Option<ShapeClip>,
    ) {
        self.push(geometry, rounded_clips, clip, What::Radial(gradient));
    }

    fn process_conic_gradient(
        &mut self,
        geometry: PhysicalRect,
        gradient: ConicGradientCommand,
        rounded_clips: &[RoundedClip],
        clip: Option<ShapeClip>,
    ) {
        self.push(geometry, rounded_clips, clip, What::Conic(gradient));
    }

    fn process_box_shadow(
        &mut self,
        geometry: PhysicalRect,
        shadow: BoxShadowCommand,
        rounded_clips: &[RoundedClip],
    ) {
        self.push(geometry, rounded_clips, None, What::Shadow(Box::new(shadow)));
    }

    #[cfg(feature = "path")]
    fn process_filled_path(
        &mut self,
        path_geometry: PhysicalRect,
        clip_geometry: PhysicalRect,
        commands: Vec<path::Command>,
        paint: path::Paint,
        fill_rule: FillRule,
        rounded_clips: &[RoundedClip],
    ) {
        self.path(
            path_geometry,
            clip_geometry,
            commands,
            paint,
            PathStyle::Fill(fill_rule),
            rounded_clips,
        );
    }

    #[cfg(feature = "path")]
    fn process_stroked_path(
        &mut self,
        path_geometry: PhysicalRect,
        clip_geometry: PhysicalRect,
        commands: Vec<path::Command>,
        paint: path::Paint,
        stroke_style: path::StrokeStyle<'_>,
        rounded_clips: &[RoundedClip],
    ) {
        let dash = stroke_style.dash_array.to_vec();
        let shape = path::StrokeStyle {
            width: stroke_style.width,
            line_cap: stroke_style.line_cap,
            line_join: stroke_style.line_join,
            miter_limit: stroke_style.miter_limit,
            dash_array: &[],
            dash_offset: stroke_style.dash_offset,
        };
        self.path(
            path_geometry,
            clip_geometry,
            commands,
            paint,
            PathStyle::Stroke { shape, dash },
            rounded_clips,
        );
    }
}

#[cfg(feature = "path")]
impl Recorder {
    fn path(
        &mut self,
        place: PhysicalRect,
        clip: PhysicalRect,
        commands: Vec<path::Command>,
        paint: path::Paint,
        style: PathStyle,
        rounded: &[RoundedClip],
    ) {
        let Some(geometry) = place.intersection(&clip) else { return };
        let rounded = rounded.to_vec();
        self.push(
            geometry,
            &[],
            None,
            What::Path(Box::new(PathOp {
                commands,
                place,
                paint,
                style,
                rounded,
                mask: OnceLock::new(),
            })),
        );
    }
}

struct Canvas<'a, T> {
    data: *mut T,
    stride: usize,
    lines: usize,
    _buffer: PhantomData<&'a mut [T]>,
}

impl<T> Canvas<'_, T> {
    fn share(&self) -> Self {
        Self { ..*self }
    }
}

unsafe impl<T: Send> Send for Canvas<'_, T> {}
unsafe impl<T: Sync> Sync for Canvas<'_, T> {}

impl<T: TargetPixel> target_pixel_buffer::TargetPixelBuffer for Canvas<'_, T> {
    type TargetPixel = T;

    fn line_slice(&mut self, line: usize) -> &mut [T] {
        self.span(line, 0..self.stride)
    }

    fn span(&mut self, line: usize, range: Range<usize>) -> &mut [T] {
        assert!(line < self.lines && range.start <= range.end && range.end <= self.stride);
        unsafe {
            core::slice::from_raw_parts_mut(
                self.data.add(line * self.stride + range.start),
                range.len(),
            )
        }
    }

    fn line_len(&mut self) -> usize {
        self.stride
    }

    fn num_lines(&self) -> usize {
        self.lines
    }
}

mod pool {
    use std::sync::{Condvar, LazyLock, Mutex, MutexGuard};
    use std::time::Duration;

    const REST: Duration = Duration::from_secs(1);
    const MOST: usize = 7;

    #[derive(Clone, Copy)]
    struct Job(&'static (dyn Fn() + Sync));

    #[derive(Default)]
    struct Desk {
        job: Option<Job>,
        wanted: usize,
        busy: usize,
        alive: usize,
    }

    static DESK: Mutex<Desk> =
        Mutex::new(Desk { job: None, wanted: 0, busy: 0, alive: 0 });
    static CALL: Condvar = Condvar::new();
    static DONE: Condvar = Condvar::new();
    static CORES: LazyLock<usize> = LazyLock::new(|| {
        std::thread::available_parallelism().map_or(1, |n| n.get()).div_ceil(2).min(MOST + 1)
    });

    fn desk() -> MutexGuard<'static, Desk> {
        DESK.lock().unwrap_or_else(|e| e.into_inner())
    }

    struct Closing;

    impl Drop for Closing {
        fn drop(&mut self) {
            let mut d = desk();
            d.wanted = 0;
            d.job = None;
            while d.busy > 0 {
                d = DONE.wait(d).unwrap_or_else(|e| e.into_inner());
            }
        }
    }

    pub fn run(threads: usize, work: &(dyn Fn() + Sync)) -> usize {
        let helpers = threads.min(*CORES).saturating_sub(1);
        if helpers == 0 {
            work();
            return 1;
        }
        let mut d = desk();
        if d.job.is_some() {
            drop(d);
            work();
            return 1;
        }
        d.job = Some(Job(unsafe {
            core::mem::transmute::<&(dyn Fn() + Sync), &'static (dyn Fn() + Sync)>(work)
        }));
        d.wanted = helpers;
        let _closing = Closing;
        while d.alive < helpers {
            let born = std::thread::Builder::new()
                .name("draw".into())
                .stack_size(512 * 1024)
                .spawn(helper)
                .is_ok();
            if !born {
                break;
            }
            d.alive += 1;
        }
        drop(d);
        CALL.notify_all();
        work();
        helpers + 1
    }

    struct Working;

    impl Drop for Working {
        fn drop(&mut self) {
            let mut d = desk();
            d.busy -= 1;
            if d.busy == 0 {
                DONE.notify_all();
            }
        }
    }

    fn helper() {
        let mut d = desk();
        loop {
            if let Some(job) = d.job.filter(|_| d.wanted > 0) {
                d.wanted -= 1;
                d.busy += 1;
                drop(d);
                {
                    let _working = Working;
                    (job.0)();
                }
                d = desk();
                continue;
            }
            let (back, rest) = CALL.wait_timeout(d, REST).unwrap_or_else(|e| e.into_inner());
            d = back;
            if rest.timed_out() && d.wanted == 0 {
                d.alive -= 1;
                return;
            }
        }
    }
}
