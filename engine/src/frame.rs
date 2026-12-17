#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
}

impl Area {
    fn join(self, other: Self) -> Self {
        let x = self.x.min(other.x);
        let y = self.y.min(other.y);
        let right = (self.x + self.w).max(other.x + other.w);
        let bottom = (self.y + self.h).max(other.y + other.h);

        Self { x, y, w: right - x, h: bottom - y }
    }
}

#[derive(Default)]
pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
    pub changes: u64,
    dirty: Option<Area>,
}

impl Frame {
    pub(crate) fn patch(&mut self, size: (usize, usize), area: Area, pixels: &[u32]) {
        if size != (self.width, self.height) {
            (self.width, self.height) = size;
            self.rgba = [0, 0, 0, 255].repeat(size.0 * size.1);
            self.dirty = Some(Area { x: 0, y: 0, w: size.0, h: size.1 });
        }

        for (row, line) in pixels.chunks_exact(area.w).enumerate() {
            let start = ((area.y + row) * self.width + area.x) * 4;
            let out = &mut self.rgba[start..start + area.w * 4];
            for (dst, px) in out.as_chunks_mut::<4>().0.iter_mut().zip(line) {
                dst.copy_from_slice(&[(px >> 16) as u8, (px >> 8) as u8, *px as u8, 255]);
            }
        }

        self.dirty = Some(self.dirty.map_or(area, |d| d.join(area)));
        self.changes += 1;
    }

    pub fn is_empty(&self) -> bool {
        self.rgba.is_empty()
    }

    pub fn take_dirty(&mut self) -> Option<Area> {
        self.dirty.take()
    }

    pub fn cut(&self, area: Area) -> Vec<u8> {
        let mut out = Vec::with_capacity(area.w * area.h * 4);
        for row in area.y..area.y + area.h {
            let start = (row * self.width + area.x) * 4;
            out.extend_from_slice(&self.rgba[start..start + area.w * 4]);
        }

        out
    }

    pub fn shrink(&self, w: usize, h: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(w * h * 4);
        for y in 0..h {
            let rows = span(y, h, self.height);
            for x in 0..w {
                out.extend(self.average(span(x, w, self.width), rows.clone()));
            }
        }

        out
    }

    fn average(&self, cols: std::ops::Range<usize>, rows: std::ops::Range<usize>) -> [u8; 4] {
        let count = (cols.len() * rows.len()).max(1) as u32;
        let mut sum = [0u32; 3];
        for row in rows {
            let line = &self.rgba[(row * self.width + cols.start) * 4..(row * self.width + cols.end) * 4];
            for px in line.as_chunks::<4>().0 {
                sum = [sum[0] + px[0] as u32, sum[1] + px[1] as u32, sum[2] + px[2] as u32];
            }
        }

        [(sum[0] / count) as u8, (sum[1] / count) as u8, (sum[2] / count) as u8, 255]
    }
}

fn span(idx: usize, out: usize, full: usize) -> std::ops::Range<usize> {
    let start = (idx * full / out).min(full.saturating_sub(1));

    start..((idx + 1) * full / out).clamp(start + 1, full.max(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patches_and_merges_dirty_areas() {
        let mut frame = Frame::default();
        frame.patch((4, 4), Area { x: 0, y: 0, w: 4, h: 4 }, &[0x112233; 16]);
        assert_eq!(frame.take_dirty(), Some(Area { x: 0, y: 0, w: 4, h: 4 }));
        frame.patch((4, 4), Area { x: 1, y: 1, w: 1, h: 1 }, &[0xFF0000]);
        frame.patch((4, 4), Area { x: 3, y: 2, w: 1, h: 1 }, &[0x00FF00]);
        assert_eq!(frame.take_dirty(), Some(Area { x: 1, y: 1, w: 3, h: 2 }));
        assert_eq!(&frame.cut(Area { x: 1, y: 1, w: 2, h: 1 }), &[255, 0, 0, 255, 0x11, 0x22, 0x33, 255]);
    }

    #[test]
    fn shrinks_to_any_size() {
        let mut frame = Frame::default();
        frame.patch((7, 5), Area { x: 0, y: 0, w: 7, h: 5 }, &[0x646464; 35]);
        for (w, h) in [(3, 2), (1, 1), (10, 10)] {
            assert_eq!(frame.shrink(w, h), [100, 100, 100, 255].repeat(w * h));
        }
    }
}
