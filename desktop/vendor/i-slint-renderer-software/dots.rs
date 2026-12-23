use super::*;
use i_slint_core::graphics::Image;

const MAGIC: [u8; 12] = *b"rynet dots 1";
const DOT: usize = core::mem::size_of::<Dot>();
const ACROSS: usize = 1024;
const BUCKET: i32 = 32;
const LARGEST: f32 = 14.0;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Dot {
    pub x: f32,
    pub y: f32,
    pub r: f32,
    pub ink: [u8; 4],
}

pub fn dots_image(dots: &[Dot]) -> Image {
    let bucket = |d: &Dot| ((d.y - d.r - 1.0) as i32 / BUCKET).clamp(0, 1 << 10) as usize;
    let Some(last) = dots.iter().map(bucket).max() else { return Image::default() };
    let mut starts = alloc::vec![0u32; last + 2];
    for d in dots {
        starts[bucket(d) + 1] += 1;
    }
    for i in 1..starts.len() {
        starts[i] += starts[i - 1];
    }
    let head = (MAGIC.len() + 4 + starts.len() * 4).next_multiple_of(DOT);
    let rows = (head + dots.len() * DOT).div_ceil(ACROSS * 4);
    let mut pixels = SharedPixelBuffer::<Rgba8Pixel>::new(ACROSS as u32, rows as u32);
    let bytes: &mut [u8] = bytemuck::cast_slice_mut(pixels.make_mut_slice());
    bytes[..MAGIC.len()].copy_from_slice(&MAGIC);
    bytes[MAGIC.len()..][..4].copy_from_slice(&(starts.len() as u32).to_ne_bytes());
    bytes[MAGIC.len() + 4..][..starts.len() * 4].copy_from_slice(bytemuck::cast_slice(&starts));
    for d in dots {
        let next = &mut starts[bucket(d)];
        bytes[head + *next as usize * DOT..][..DOT].copy_from_slice(bytemuck::bytes_of(d));
        *next += 1;
    }
    Image::from_rgba8_premultiplied(pixels)
}

pub(super) struct Dots {
    pixels: SharedPixelBuffer<Rgba8Pixel>,
    buckets: usize,
    x: f32,
    y: f32,
    alpha: u32,
}

impl Dots {
    pub(super) fn of(texture: &target_pixel_buffer::DrawTextureArgs) -> Option<Self> {
        let target_pixel_buffer::TextureDataContainer::Shared {
            buffer: SharedBufferData::SharedImage(SharedImageBuffer::RGBA8Premultiplied(pixels)),
            ..
        } = &texture.data
        else {
            return None;
        };
        if pixels.width() as usize != ACROSS || !pixels.as_bytes().starts_with(&MAGIC) {
            return None;
        }
        let mut dots = Self {
            pixels: pixels.clone(),
            buckets: 0,
            x: texture.dst_x as f32,
            y: texture.dst_y as f32,
            alpha: texture.alpha as u32,
        };
        dots.buckets = dots.start(-1).checked_sub(1)?;
        Some(dots)
    }

    fn start(&self, i: isize) -> usize {
        let at = (MAGIC.len() as isize + 4 + i * 4) as usize;
        bytemuck::pod_read_unaligned::<u32>(&self.pixels.as_bytes()[at..at + 4]) as usize
    }

    fn within(&self, top: i32, bottom: i32) -> impl Iterator<Item = Dot> + '_ {
        let row = |y: i32| ((y as f32 - self.y) as i32 / BUCKET).max(0) as usize;
        let from = self.start(row(top).saturating_sub(1).min(self.buckets) as isize);
        let to = self.start((row(bottom - 1) + 1).min(self.buckets) as isize);
        let head = (MAGIC.len() + 4 + (self.buckets + 1) * 4).next_multiple_of(DOT);
        self.pixels.as_bytes()[head + from * DOT..head + to * DOT]
            .chunks_exact(DOT)
            .map(bytemuck::pod_read_unaligned)
    }

    pub(super) fn draw<T: TargetPixel>(
        &self,
        region: &PhysicalRegion,
        buffer: &mut impl target_pixel_buffer::TargetPixelBuffer<TargetPixel = T>,
    ) {
        for (at, size) in region.iter() {
            let (left, top) = (at.x, at.y);
            let (right, bottom) = (left + size.width as i32, top + size.height as i32);
            for d in self.within(top, bottom) {
                let (cx, cy, r) = (d.x + self.x, d.y + self.y, d.r.min(LARGEST));
                let outer = r + 0.5;
                let x0 = ((cx - outer).floor() as i32).max(left);
                let x1 = ((cx + outer).ceil() as i32).min(right);
                if x0 >= x1 {
                    continue;
                }
                let y0 = ((cy - outer).floor() as i32).max(top);
                let y1 = ((cy + outer).ceil() as i32).min(bottom);
                let far = outer * outer;
                for y in y0..y1 {
                    let dy = y as f32 + 0.5 - cy;
                    let dy = dy * dy;
                    if dy >= far {
                        continue;
                    }
                    let line = buffer.span(y as usize, x0 as usize..x1 as usize);
                    for (x, pixel) in line.iter_mut().enumerate() {
                        let dx = (x as i32 + x0) as f32 + 0.5 - cx;
                        let part = (outer - (dx * dx + dy).sqrt()).clamp(0.0, 1.0);
                        let k = (part * 256.0) as u32 * self.alpha / 255;
                        if k > 0 {
                            let [red, green, blue, alpha] =
                                d.ink.map(|c| ((c as u32 * k + 128) >> 8) as u8);
                            pixel.blend(PremultipliedRgbaColor { red, green, blue, alpha });
                        }
                    }
                }
            }
        }
    }
}
