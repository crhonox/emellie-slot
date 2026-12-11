/*
 * Preloaded under PICO-8 by System/pico8.sh. PICO-8 asks SDL_Init for every subsystem, sensors
 * among them, and the mali-fbdev SDL2 that reaches the H700's panel and knows its pad is built
 * without sensors: SDL_Init fails whole and PICO-8 stops before drawing anything. The handhelds
 * have no sensors for it anyway, so the sensor bit is taken out of what it asks for. As
 * spruceOS's Emu/PICO8/src/sdl_sensor_shim.c does.
 *
 * It also lays the frontend's blue light filter over PICO-8's picture, as DSperate's colour
 * tables do over a DS game's (cores/dsperate/emellie-blue-filter.patch), PICO-8 being no program
 * of ours to change. PICO8_BLUE_FILTER="FROM UNTIL OFFSET_MIN R G B", from pico8.sh: the colours
 * scaled by R/256, G/256 and B/256 from FROM:00 to UNTIL:00 on the handheld's clock read in the
 * frontend's zone (UTC + OFFSET_MIN), the clock read at the first frame and then every minute.
 * Each frame is scaled as it is shown, whichever way PICO-8 shows it: through an SDL renderer, a
 * rectangle in the filter's colour multiplied over the whole picture before SDL_RenderPresent;
 * through the window's surface, its pixels scaled for SDL_UpdateWindowSurface and put back
 * after, so a game that draws only what changed is never scaled twice. The first
 * frame each way says so on stderr, in the card's log.
 */
#define _GNU_SOURCE
#include <dlfcn.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#define SDL_INIT_SENSOR 0x00008000u
#define SDL_BLENDMODE_MOD 0x00000004

typedef int (*init_fn)(unsigned int);

static int forward(const char *name, unsigned int flags)
{
	init_fn real = (init_fn)dlsym(RTLD_NEXT, name);
	return real ? real(flags) : -1;
}

int SDL_Init(unsigned int flags)
{
	return forward("SDL_Init", flags & ~SDL_INIT_SENSOR);
}

int SDL_InitSubSystem(unsigned int flags)
{
	/* sensors alone are asked for on purpose, and fail as they would */
	return forward("SDL_InitSubSystem", flags == SDL_INIT_SENSOR ? flags : flags & ~SDL_INIT_SENSOR);
}

/* SDL2's own, as its headers lay them out: a stable ABI */
typedef struct {
	int x, y, w, h;
} Rect;

typedef struct {
	uint32_t format;
	void *palette;
	uint8_t bits, bytes, padding[2];
	uint32_t rmask, gmask, bmask, amask;
	uint8_t rloss, gloss, bloss, aloss;
	uint8_t rshift, gshift, bshift, ashift;
} PixelFormat;

typedef struct {
	uint32_t flags;
	PixelFormat *format;
	int w, h;
	int pitch;
	void *pixels;
} Surface;

/* The filter as pico8.sh asks for it, and whether it is warming the picture this minute */
static struct {
	int read, on, from, until;
	long offset;
	unsigned gain[3];
	time_t next;
	int warm;
} blue;

/* 0 to 23, the hour on the handheld's clock in the frontend's zone */
static int hour_now(void)
{
	long long local = (long long)time(NULL) + blue.offset * 60;
	return (int)((local % 86400 + 86400) % 86400 / 3600);
}

/* Whether the filter warms the picture now: read from the environment once, the clock at most
 * once a minute */
static int blue_filter_warm(void)
{
	if (!blue.read) {
		const char *e = getenv("PICO8_BLUE_FILTER");
		blue.read = 1;
		blue.on = e && sscanf(e, "%d %d %ld %u %u %u", &blue.from, &blue.until, &blue.offset,
				      &blue.gain[0], &blue.gain[1], &blue.gain[2]) == 6;
		for (int k = 0; k < 3; ++k)
			if (blue.gain[k] > 256)
				blue.gain[k] = 256;
	}
	if (!blue.on)
		return 0;
	time_t now = time(NULL);
	if (blue.next == 0 || now >= blue.next) {
		blue.next = now + 60;
		int h = hour_now();
		blue.warm = blue.from > blue.until ? h >= blue.from || h < blue.until
						   : h >= blue.from && h < blue.until;
	}
	return blue.warm;
}

/* A gain of 256ths as a colour of 255ths */
static uint8_t gain_colour(unsigned gain)
{
	return (uint8_t)(gain >= 256 ? 255 : (gain * 255 + 128) / 256);
}

static void said(int *once, const char *how)
{
	if (!*once) {
		*once = 1;
		fprintf(stderr, "pico8 shim: blue light filter through %s\n", how);
	}
}

/* `real`, the SDL function `name` returning `ret` from `args`, looked up once */
#define REAL(name, ret, args) \
	static ret(*real) args; \
	if (!real) \
		real = (ret(*) args)dlsym(RTLD_NEXT, name)

/* Through an SDL renderer: the whole picture multiplied by the filter's colour, the renderer's
 * target, clip, colour and blend put back as they were */
static void warm_renderer(void *renderer)
{
	REAL("SDL_GetRenderTarget", void *, (void *));
	static int (*set_target)(void *, void *);
	static int (*clip_on)(void *);
	static void (*get_clip)(void *, Rect *);
	static int (*set_clip)(void *, const Rect *);
	static int (*get_colour)(void *, uint8_t *, uint8_t *, uint8_t *, uint8_t *);
	static int (*set_colour)(void *, uint8_t, uint8_t, uint8_t, uint8_t);
	static int (*get_blend)(void *, int *);
	static int (*set_blend)(void *, int);
	static int (*fill)(void *, const Rect *);
	static int resolved, once;
	if (!resolved) {
		resolved = 1;
		set_target = dlsym(RTLD_NEXT, "SDL_SetRenderTarget");
		clip_on = dlsym(RTLD_NEXT, "SDL_RenderIsClipEnabled");
		get_clip = dlsym(RTLD_NEXT, "SDL_RenderGetClipRect");
		set_clip = dlsym(RTLD_NEXT, "SDL_RenderSetClipRect");
		get_colour = dlsym(RTLD_NEXT, "SDL_GetRenderDrawColor");
		set_colour = dlsym(RTLD_NEXT, "SDL_SetRenderDrawColor");
		get_blend = dlsym(RTLD_NEXT, "SDL_GetRenderDrawBlendMode");
		set_blend = dlsym(RTLD_NEXT, "SDL_SetRenderDrawBlendMode");
		fill = dlsym(RTLD_NEXT, "SDL_RenderFillRect");
	}
	if (!real || !set_target || !clip_on || !get_clip || !set_clip || !get_colour ||
	    !set_colour || !get_blend || !set_blend || !fill)
		return;
	void *target = real(renderer);
	int clipped = clip_on(renderer);
	Rect clip = {0, 0, 0, 0};
	uint8_t r, g, b, a;
	int blend;
	if (clipped)
		get_clip(renderer, &clip);
	get_colour(renderer, &r, &g, &b, &a);
	get_blend(renderer, &blend);

	if (target)
		set_target(renderer, NULL);
	if (clipped)
		set_clip(renderer, NULL);
	set_blend(renderer, SDL_BLENDMODE_MOD);
	set_colour(renderer, gain_colour(blue.gain[0]), gain_colour(blue.gain[1]),
		   gain_colour(blue.gain[2]), 255);
	fill(renderer, NULL);
	said(&once, "the renderer");

	set_blend(renderer, blend);
	set_colour(renderer, r, g, b, a);
	if (clipped)
		set_clip(renderer, &clip);
	if (target)
		set_target(renderer, target);
}

void SDL_RenderPresent(void *renderer)
{
	REAL("SDL_RenderPresent", void, (void *));
	if (renderer && blue_filter_warm())
		warm_renderer(renderer);
	if (real)
		real(renderer);
}

/* One channel of a pixel, by its mask, shift and loss, scaled by `gain` 256ths */
static uint32_t scale_channel(uint32_t px, uint32_t mask, uint8_t shift, unsigned gain)
{
	uint32_t v = (px & mask) >> shift;
	return ((v * gain) >> 8) << shift & mask;
}

/* The window's pixels as the game drew them, while they are shown scaled */
static void *kept;
static size_t kept_size;

/* Through the window's surface: each pixel's colour scaled, its alpha left as it is, the
 * pixels as drawn kept to be put back by `cool_surface`. The surface scaled, or none. */
static Surface *warm_surface(void *window)
{
	REAL("SDL_GetWindowSurface", Surface *, (void *));
	static int once;
	Surface *s = real ? real(window) : NULL;
	if (!s || !s->pixels || !s->format || s->h <= 0 || s->pitch <= 0)
		return NULL;
	PixelFormat *f = s->format;
	if (f->bytes != 4 && f->bytes != 2)
		return NULL;
	size_t size = (size_t)s->h * s->pitch;
	if (size > kept_size) {
		void *more = realloc(kept, size);
		if (!more)
			return NULL;
		kept = more;
		kept_size = size;
	}
	memcpy(kept, s->pixels, size);
	unsigned gr = blue.gain[0], gg = blue.gain[1], gb = blue.gain[2];
	uint32_t rest = ~(f->rmask | f->gmask | f->bmask);
	for (int y = 0; y < s->h; ++y) {
		uint8_t *row = (uint8_t *)s->pixels + (size_t)y * s->pitch;
		for (int x = 0; x < s->w; ++x) {
			uint32_t px = f->bytes == 4 ? ((uint32_t *)row)[x] : ((uint16_t *)row)[x];
			uint32_t out = (px & rest) | scale_channel(px, f->rmask, f->rshift, gr) |
				       scale_channel(px, f->gmask, f->gshift, gg) |
				       scale_channel(px, f->bmask, f->bshift, gb);
			if (f->bytes == 4)
				((uint32_t *)row)[x] = out;
			else
				((uint16_t *)row)[x] = (uint16_t)out;
		}
	}
	said(&once, "the window's surface");
	return s;
}

/* The surface `warm_surface` scaled, back as the game drew it */
static void cool_surface(Surface *s)
{
	if (s)
		memcpy(s->pixels, kept, (size_t)s->h * s->pitch);
}

int SDL_UpdateWindowSurface(void *window)
{
	REAL("SDL_UpdateWindowSurface", int, (void *));
	Surface *warmed = window && blue_filter_warm() ? warm_surface(window) : NULL;
	int done = real ? real(window) : -1;
	cool_surface(warmed);
	return done;
}

int SDL_UpdateWindowSurfaceRects(void *window, const Rect *rects, int count)
{
	REAL("SDL_UpdateWindowSurfaceRects", int, (void *, const Rect *, int));
	Surface *warmed = window && blue_filter_warm() ? warm_surface(window) : NULL;
	int done = real ? real(window, rects, count) : -1;
	cool_surface(warmed);
	return done;
}
