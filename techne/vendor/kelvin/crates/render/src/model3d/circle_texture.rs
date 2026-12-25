// Port of KiCad 10.0.8 3d-viewer/3d_rendering/image.cpp (CircleFilled, EfxFilter_SkipCenter with the Gaussian blur)
// as RENDER_3D_OPENGL::initializeOpenGL uses it for the texture of the segment ends.

pub const SIZE_OF_CIRCLE_TEXTURE: u32 = 1024;

const GAUSSIAN_BLUR: [[i32; 5]; 5] = [[3, 5, 7, 5, 3], [5, 9, 12, 9, 5], [7, 12, 20, 12, 7], [5, 9, 12, 9, 5], [3, 5, 7, 5, 3]];
const GAUSSIAN_BLUR_DIV: i32 = 182;

struct Image {
    pixels: Vec<u8>,
    size: i32,
}

impl Image {
    fn new(size: u32) -> Image {
        Image { pixels: vec![0; (size * size) as usize], size: size as i32 }
    }

    fn hline(&mut self, x_start: i32, x_end: i32, y: i32, value: u8) {
        if y < 0 || y >= self.size || (x_start < 0 && x_end < 0) || (x_start >= self.size && x_end >= self.size) {
            return;
        }
        let (x_start, x_end) = if x_start > x_end { (x_end, x_start) } else { (x_start, x_end) };
        let (x_start, x_end) = (x_start.max(0), x_end.min(self.size - 1));
        let row = (y * self.size) as usize;
        self.pixels[row + x_start as usize..=row + x_end as usize].fill(value);
    }

    fn plot_8_circle_lines(&mut self, cx: i32, cy: i32, x: i32, y: i32, value: u8) {
        self.hline(cx - x, cx + x, cy + y, value);
        self.hline(cx - x, cx + x, cy - y, value);
        self.hline(cx - y, cx + y, cy + x, value);
        self.hline(cx - y, cx + y, cy - x, value);
    }

    fn circle_filled(&mut self, cx: i32, cy: i32, radius: i32, value: u8) {
        let mut x = radius;
        let mut y = 0;
        let mut x_change = 1 - 2 * radius;
        let mut y_change = 0;
        let mut radius_error = 0;
        while x >= y {
            self.plot_8_circle_lines(cx, cy, x, y, value);
            y += 1;
            radius_error += y_change;
            y_change += 2;
            if 2 * radius_error + x_change > 0 {
                x -= 1;
                radius_error += x_change;
                x_change += 2;
            }
        }
    }

    fn pixel_or_zero(&self, x: i32, y: i32) -> u8 {
        if x < 0 || x >= self.size || y < 0 || y >= self.size {
            return 0;
        }
        self.pixels[(x + y * self.size) as usize]
    }

    fn efx_filter_skip_center(&self, radius: u32) -> Image {
        let mut out = Image::new(self.size as u32);
        let radius_squared = radius * radius;
        let center = self.size / 2;
        for iy in 0..self.size {
            let yc = iy - center;
            let ycsq = (yc * yc) as u32;
            for ix in 0..self.size {
                let xc = ix - center;
                let xcsq = (xc * xc) as u32;
                let offset = (ix + iy * self.size) as usize;
                if xcsq + ycsq < radius_squared {
                    out.pixels[offset] = self.pixels[offset];
                    continue;
                }
                let mut v = 0;
                for sy in 0..5 {
                    for sx in 0..5 {
                        v += i32::from(self.pixel_or_zero(ix + sx - 2, iy + sy - 2)) * GAUSSIAN_BLUR[sx as usize][sy as usize];
                    }
                }
                out.pixels[offset] = (v / GAUSSIAN_BLUR_DIV).clamp(0, 255) as u8;
            }
        }
        out
    }
}

pub fn circle_texture() -> Vec<u8> {
    let mut image = Image::new(SIZE_OF_CIRCLE_TEXTURE);
    let circle_radius = SIZE_OF_CIRCLE_TEXTURE / 2 - 4;
    let center = (SIZE_OF_CIRCLE_TEXTURE / 2) as i32;
    image.circle_filled(center, center, circle_radius as i32, 0xFF);
    image.efx_filter_skip_center(circle_radius - 8).pixels
}
