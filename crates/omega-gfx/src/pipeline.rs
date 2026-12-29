use crate::canvas::{out_h, out_w};
use crate::lcd3x::mask_texture_rgba8;
use crate::power::{screen_brightness, screen_glow, screen_rect_in};
use crate::quad::Quad;
use crate::shaders::{GAME_FRAG, GAME_PIXELLATE_FRAG, GAME_SHARP_FRAG, RECT_VERT};
use crate::surface::GfxError;

/// The whole-number scale the LCD mask is drawn for, three panel pixels to a game pixel.
pub const SCALE: u32 = 3;
/// A GBA frame, the size the game texture starts at and the handheld layouts are drawn for. Game
/// Boy pictures arrive centred inside it; a SNES or PlayStation picture brings its own size, and
/// the texture takes it.
pub const SRC_W: u32 = 240;
pub const SRC_H: u32 = 160;

pub const WHOLE_TEXTURE: [f32; 4] = [0.0, 0.0, 1.0, 1.0];

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Filter {
    /// Three panel pixels to a game pixel, through the LCD mask.
    Lcd3x,
    /// Any other scale, each game pixel kept square with a one pixel blend where two meet.
    Sharp,
    /// As `Sharp`, with the last panel pixel across and down each game pixel darkened by this
    /// many hundredths: a dot-matrix screen's grid, exact at a whole scale.
    Grid(u8),
    /// RetroArch's pixellate: plain square pixels, those that share a panel pixel mixed in it by
    /// the area each covers. At a whole scale none do, and it costs no more than `Lcd3x`.
    Pixellate,
}

/// How the game is laid on the canvas: the part of the game texture shown, the rect it fills
/// with the screen on, and how it is scaled into it.
#[derive(Copy, Clone, PartialEq, Debug)]
pub struct GameView {
    pub rect: [f32; 4],
    pub uv: [f32; 4],
    pub filter: Filter,
}

impl GameView {
    /// Panel pixels to a game pixel, across and down, of a texture `src` texels.
    pub fn scale_of(&self, src: (u32, u32)) -> (f32, f32) {
        (
            self.rect[2] / (self.uv[2] * src.0 as f32),
            self.rect[3] / (self.uv[3] * src.1 as f32),
        )
    }

    /// Whether every game pixel of a texture `src` texels is a whole number of panel pixels, laid
    /// on them exactly.
    pub fn is_whole(&self, src: (u32, u32)) -> bool {
        let whole = |v: f32| (v - v.round()).abs() < 0.001;
        let (across, down) = self.scale_of(src);
        whole(across) && whole(down) && whole(self.rect[0]) && whole(self.rect[1])
    }

    /// `uv` of the game texture over the whole canvas, through the LCD mask: the only view
    /// there was on 720x480.
    pub fn canvas(uv: [f32; 4]) -> GameView {
        GameView {
            rect: [0.0, 0.0, out_w() as f32, out_h() as f32],
            uv,
            filter: Filter::Lcd3x,
        }
    }
}

struct Lcd {
    prog: gl::types::GLuint,
    u_rect: gl::types::GLint,
    u_bright: gl::types::GLint,
    u_glow: gl::types::GLint,
    u_uv: gl::types::GLint,
    u_src: gl::types::GLint,
    u_blend: gl::types::GLint,
}

struct Sharp {
    prog: gl::types::GLuint,
    u_rect: gl::types::GLint,
    u_bright: gl::types::GLint,
    u_glow: gl::types::GLint,
    u_uv: gl::types::GLint,
    u_scale: gl::types::GLint,
    /// The size of the texture drawn, in texels.
    u_src: gl::types::GLint,
    u_grid: gl::types::GLint,
    u_cell: gl::types::GLint,
    u_blend: gl::types::GLint,
}

struct Pixellate {
    prog: gl::types::GLuint,
    u_rect: gl::types::GLint,
    u_bright: gl::types::GLint,
    u_glow: gl::types::GLint,
    u_uv: gl::types::GLint,
    u_scale: gl::types::GLint,
    u_src: gl::types::GLint,
    u_blend: gl::types::GLint,
}

pub struct GamePass {
    lcd: Lcd,
    sharp: Sharp,
    pixellate: Pixellate,
    /// Two game textures, taken in turn: `game[cur]` holds the last picture, the other the one
    /// before it, for interframe blending.
    game: [gl::types::GLuint; 2],
    /// Each game texture's width and height, its picture's.
    sizes: [(u32, u32); 2],
    /// Which game textures hold a picture yet.
    filled: [bool; 2],
    cur: usize,
    /// Interframe blending: the picture is shown half and half with the one before it.
    blend: bool,
    mask: gl::types::GLuint,
    /// The LCD mask with nothing masked, one white texel: plain pixels at a whole scale.
    clear_mask: gl::types::GLuint,
    power: f32,
    view: Option<GameView>,
    still: Option<GameView>,
    /// Framebuffer pixels to a canvas pixel, across and down.
    scale: u32,
}

fn uniform(prog: gl::types::GLuint, name: &str) -> gl::types::GLint {
    crate::gl::uniform_location(prog, name)
}

impl GamePass {
    pub fn new() -> Result<Self, GfxError> {
        let lcd = crate::shaders::program(RECT_VERT, GAME_FRAG)?;
        let sharp = crate::shaders::program(RECT_VERT, GAME_SHARP_FRAG)?;
        let pixellate = crate::shaders::program(RECT_VERT, GAME_PIXELLATE_FRAG)?;
        let game = [(); 2].map(|_| {
            crate::gl::texture(SRC_W, SRC_H, gl::NEAREST, gl::CLAMP_TO_EDGE, gl::BGRA, None)
        });
        let mask = crate::gl::texture(
            3,
            3,
            gl::NEAREST,
            gl::REPEAT,
            gl::RGBA,
            Some(&mask_texture_rgba8()),
        );
        let clear_mask =
            crate::gl::texture(1, 1, gl::NEAREST, gl::REPEAT, gl::RGBA, Some(&[255; 4]));
        unsafe {
            gl::UseProgram(lcd);
            gl::Uniform1i(uniform(lcd, "u_game"), 0);
            gl::Uniform1i(uniform(lcd, "u_mask"), 1);
            gl::Uniform1i(uniform(lcd, "u_prev"), 2);
            gl::Uniform2f(uniform(lcd, "u_target"), out_w() as f32, out_h() as f32);
            gl::UseProgram(sharp);
            gl::Uniform1i(uniform(sharp, "u_game"), 0);
            gl::Uniform1i(uniform(sharp, "u_prev"), 1);
            gl::Uniform2f(uniform(sharp, "u_target"), out_w() as f32, out_h() as f32);
            gl::UseProgram(pixellate);
            gl::Uniform1i(uniform(pixellate, "u_game"), 0);
            gl::Uniform1i(uniform(pixellate, "u_prev"), 1);
            gl::Uniform2f(
                uniform(pixellate, "u_target"),
                out_w() as f32,
                out_h() as f32,
            );
        }
        Ok(GamePass {
            lcd: Lcd {
                prog: lcd,
                u_rect: uniform(lcd, "u_rect"),
                u_bright: uniform(lcd, "u_bright"),
                u_glow: uniform(lcd, "u_glow"),
                u_uv: uniform(lcd, "u_uv"),
                u_src: uniform(lcd, "u_src"),
                u_blend: uniform(lcd, "u_blend"),
            },
            sharp: Sharp {
                prog: sharp,
                u_rect: uniform(sharp, "u_rect"),
                u_bright: uniform(sharp, "u_bright"),
                u_glow: uniform(sharp, "u_glow"),
                u_uv: uniform(sharp, "u_uv"),
                u_scale: uniform(sharp, "u_scale"),
                u_src: uniform(sharp, "u_src"),
                u_grid: uniform(sharp, "u_grid"),
                u_cell: uniform(sharp, "u_cell"),
                u_blend: uniform(sharp, "u_blend"),
            },
            pixellate: Pixellate {
                prog: pixellate,
                u_rect: uniform(pixellate, "u_rect"),
                u_bright: uniform(pixellate, "u_bright"),
                u_glow: uniform(pixellate, "u_glow"),
                u_uv: uniform(pixellate, "u_uv"),
                u_scale: uniform(pixellate, "u_scale"),
                u_src: uniform(pixellate, "u_src"),
                u_blend: uniform(pixellate, "u_blend"),
            },
            game,
            sizes: [(SRC_W, SRC_H); 2],
            filled: [false; 2],
            cur: 0,
            blend: false,
            mask,
            clear_mask,
            power: 1.0,
            view: None,
            still: None,
            scale: 1,
        })
    }

    /// Interframe blending on or off: each picture shown mixed half and half with the one
    /// uploaded before it, as a handheld's slow LCD blurred them.
    pub fn set_blend(&mut self, on: bool) {
        self.blend = on;
    }

    /// How many framebuffer pixels a canvas pixel is from now on.
    pub(crate) fn set_scale(&mut self, scale: u32) {
        self.scale = scale;
    }

    /// Whether the last picture has more pixels than the canvas has where its view puts it.
    pub(crate) fn finer_than_canvas(&self) -> bool {
        let view = self.view.unwrap_or_else(|| GameView::canvas(WHOLE_TEXTURE));
        let (w, h) = self.size();
        w as f32 * view.uv[2] > view.rect[2] && h as f32 * view.uv[3] > view.rect[3]
    }

    pub fn set_power(&mut self, t: f32) {
        self.power = t.clamp(0.0, 1.0);
    }

    /// Shows `rect` of the game texture over the whole canvas, as omega-zero did before a canvas
    /// could be any other shape.
    pub fn set_source_rect(&mut self, rect: [f32; 4]) {
        self.view = Some(GameView::canvas(rect));
    }

    pub fn set_view(&mut self, view: GameView) {
        self.view = Some(view);
    }

    /// The view a still, a save state's screenshot, is shown in.
    pub fn set_still_view(&mut self, view: GameView) {
        self.still = Some(view);
    }

    /// A GBA-sized picture, 240x160.
    pub fn upload(&mut self, xrgb8888: &[u8]) {
        self.upload_sized(xrgb8888, (SRC_W, SRC_H));
    }

    /// A picture `size` pixels wide and high. The texture is made again at that size when the
    /// picture's size changes, as a PlayStation game's does between its menus and its game, and
    /// otherwise only written over, as a GBA frame always was. Each picture goes into the game
    /// texture the one before did not, so that one is kept to blend with.
    pub fn upload_sized(&mut self, xrgb8888: &[u8], size: (u32, u32)) {
        let (w, h) = size;
        if w == 0 || h == 0 || xrgb8888.len() < (w * h * 4) as usize {
            return;
        }
        let pixels = xrgb8888.as_ptr() as *const std::ffi::c_void;
        self.cur ^= 1;
        let cur = self.cur;
        self.filled[cur] = true;
        unsafe {
            gl::BindTexture(gl::TEXTURE_2D, self.game[cur]);
            gl::PixelStorei(gl::UNPACK_ALIGNMENT, 1);
            if size == self.sizes[cur] {
                gl::TexSubImage2D(
                    gl::TEXTURE_2D,
                    0,
                    0,
                    0,
                    w as i32,
                    h as i32,
                    gl::BGRA,
                    gl::UNSIGNED_BYTE,
                    pixels,
                );
            } else {
                gl::TexImage2D(
                    gl::TEXTURE_2D,
                    0,
                    crate::gl::internal_format(gl::BGRA),
                    w as i32,
                    h as i32,
                    0,
                    gl::BGRA,
                    gl::UNSIGNED_BYTE,
                    pixels,
                );
                self.sizes[cur] = size;
            }
        }
    }

    /// The game texture's width and height, the last picture's.
    pub fn size(&self) -> (u32, u32) {
        self.sizes[self.cur]
    }

    /// The picture before the last, to blend with: only while blending is on, and only when it
    /// is the same size as the last, so a PlayStation game changing modes never mixes two shapes.
    fn prev(&self) -> Option<gl::types::GLuint> {
        let (cur, other) = (self.cur, self.cur ^ 1);
        (self.blend && self.filled[other] && self.sizes[other] == self.sizes[cur])
            .then_some(self.game[other])
    }

    pub fn draw(&self, quad: &Quad) {
        let view = self.view.unwrap_or_else(|| GameView::canvas(WHOLE_TEXTURE));
        self.draw_source(self.game[self.cur], self.prev(), self.size(), quad, view);
    }

    /// A still, `size` texels, through the still's view.
    pub fn draw_still(&self, tex: gl::types::GLuint, size: (u32, u32), quad: &Quad) {
        let view = self
            .still
            .unwrap_or_else(|| GameView::canvas(WHOLE_TEXTURE));
        self.draw_source(tex, None, size, quad, view);
    }

    /// `tex`, `src` texels, through `view`, with `prev` (the same size) mixed in half and half
    /// where there is one.
    fn draw_source(
        &self,
        tex: gl::types::GLuint,
        prev: Option<gl::types::GLuint>,
        src: (u32, u32),
        quad: &Quad,
        view: GameView,
    ) {
        let blend = if prev.is_some() { 0.5 } else { 0.0 };
        let prev = prev.unwrap_or(tex);
        let (src_w, src_h) = (src.0 as f32, src.1 as f32);
        let (x, y, w, h) = screen_rect_in(self.power, view.rect);
        let uv = view.uv;
        let plain = view.filter == Filter::Pixellate && view.is_whole(src);
        match view.filter {
            _ if plain || view.filter == Filter::Lcd3x => unsafe {
                gl::UseProgram(self.lcd.prog);
                gl::Uniform4f(self.lcd.u_rect, x, y, w, h);
                gl::Uniform4f(self.lcd.u_uv, uv[0], uv[1], uv[2], uv[3]);
                gl::Uniform2f(
                    self.lcd.u_src,
                    view.rect[2] / SCALE as f32,
                    view.rect[3] / SCALE as f32,
                );
                gl::Uniform1f(self.lcd.u_bright, screen_brightness(self.power));
                gl::Uniform1f(self.lcd.u_glow, screen_glow(self.power));
                gl::Uniform1f(self.lcd.u_blend, blend);
                gl::ActiveTexture(gl::TEXTURE2);
                gl::BindTexture(gl::TEXTURE_2D, prev);
                gl::ActiveTexture(gl::TEXTURE1);
                gl::BindTexture(
                    gl::TEXTURE_2D,
                    if plain { self.clear_mask } else { self.mask },
                );
                gl::ActiveTexture(gl::TEXTURE0);
                gl::BindTexture(gl::TEXTURE_2D, tex);
            },
            Filter::Pixellate => unsafe {
                let px = self.scale as f32;
                let (across, down) = view.scale_of(src);
                gl::UseProgram(self.pixellate.prog);
                gl::Uniform4f(self.pixellate.u_rect, x, y, w, h);
                gl::Uniform4f(self.pixellate.u_uv, uv[0], uv[1], uv[2], uv[3]);
                gl::Uniform2f(self.pixellate.u_src, src_w, src_h);
                gl::Uniform2f(self.pixellate.u_scale, across * px, down * px);
                gl::Uniform1f(self.pixellate.u_bright, screen_brightness(self.power));
                gl::Uniform1f(self.pixellate.u_glow, screen_glow(self.power));
                gl::Uniform1f(self.pixellate.u_blend, blend);
                gl::ActiveTexture(gl::TEXTURE1);
                gl::BindTexture(gl::TEXTURE_2D, prev);
                gl::ActiveTexture(gl::TEXTURE0);
                gl::BindTexture(gl::TEXTURE_2D, tex);
            },
            Filter::Lcd3x | Filter::Sharp | Filter::Grid(_) => unsafe {
                let grid = match view.filter {
                    Filter::Grid(dark) => dark.min(100) as f32 / 100.0,
                    _ => 0.0,
                };
                let px = self.scale as f32;
                // a picture with more pixels than there is room for is only smoothed
                let per_texel = |s: f32| {
                    if cfg!(feature = "host") {
                        s.max(1.0)
                    } else {
                        s
                    }
                };
                gl::UseProgram(self.sharp.prog);
                gl::Uniform1f(self.sharp.u_grid, grid);
                // the picture's top left corner in gl_FragCoord's terms, y up from the bottom,
                // and a game pixel's size as it is drawn now
                gl::Uniform4f(
                    self.sharp.u_cell,
                    x * px,
                    (out_h() as f32 - y) * px,
                    w / (uv[2] * src_w) * px,
                    h / (uv[3] * src_h) * px,
                );
                gl::Uniform4f(self.sharp.u_rect, x, y, w, h);
                gl::Uniform4f(self.sharp.u_uv, uv[0], uv[1], uv[2], uv[3]);
                gl::Uniform2f(self.sharp.u_src, src_w, src_h);
                gl::Uniform2f(
                    self.sharp.u_scale,
                    per_texel(view.rect[2] / (uv[2] * src_w) * px),
                    per_texel(view.rect[3] / (uv[3] * src_h) * px),
                );
                gl::Uniform1f(self.sharp.u_bright, screen_brightness(self.power));
                gl::Uniform1f(self.sharp.u_glow, screen_glow(self.power));
                gl::Uniform1f(self.sharp.u_blend, blend);
                gl::ActiveTexture(gl::TEXTURE1);
                gl::BindTexture(gl::TEXTURE_2D, prev);
                filter(gl::LINEAR);
                gl::ActiveTexture(gl::TEXTURE0);
                gl::BindTexture(gl::TEXTURE_2D, tex);
                filter(gl::LINEAR);
            },
        }
        quad.draw();
        if matches!(view.filter, Filter::Sharp | Filter::Grid(_)) {
            unsafe {
                gl::ActiveTexture(gl::TEXTURE1);
                filter(gl::NEAREST);
                gl::ActiveTexture(gl::TEXTURE0);
                filter(gl::NEAREST);
            }
        }
    }
}

/// GLES2 has no sampler objects, so the sharp view sets the bound texture's own filter for
/// its draw and puts it back after.
unsafe fn filter(f: gl::types::GLenum) {
    gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MIN_FILTER, f as i32);
    gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MAG_FILTER, f as i32);
}

impl Drop for GamePass {
    fn drop(&mut self) {
        unsafe {
            gl::DeleteTextures(2, self.game.as_ptr());
            gl::DeleteTextures(1, &self.mask);
            gl::DeleteTextures(1, &self.clear_mask);
            gl::DeleteProgram(self.lcd.prog);
            gl::DeleteProgram(self.sharp.prog);
            gl::DeleteProgram(self.pixellate.prog);
        }
    }
}
