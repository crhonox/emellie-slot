/*
 * A stand-in for the SDL2 PICO-8 draws through, for test-shim.sh: each call the shim makes on
 * a renderer is printed, and the window's surface is one 2x1 XRGB8888 picture.
 */
#include <stdint.h>
#include <stdio.h>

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

static uint8_t colour[4] = {1, 2, 3, 4};
static int blend = 1, target_set = 7;
static PixelFormat xrgb = {0, 0, 32, 4, {0, 0}, 0xff0000, 0xff00, 0xff, 0, 0, 0, 0, 0, 16, 8, 0, 0};
uint32_t pixels[2] = {0xffffffff, 0x00808080};
static Surface surface = {0, &xrgb, 2, 1, 8, pixels};

void *SDL_GetRenderTarget(void *r) { (void)r; return 0; }
int SDL_SetRenderTarget(void *r, void *t) { (void)r; (void)t; target_set = 1; return 0; }
int SDL_RenderIsClipEnabled(void *r) { (void)r; return 0; }
void SDL_RenderGetClipRect(void *r, Rect *c) { (void)r; (void)c; }
int SDL_RenderSetClipRect(void *r, const Rect *c) { (void)r; (void)c; return 0; }
int SDL_GetRenderDrawColor(void *r, uint8_t *a, uint8_t *b, uint8_t *c, uint8_t *d)
{
	(void)r;
	*a = colour[0], *b = colour[1], *c = colour[2], *d = colour[3];
	return 0;
}
int SDL_SetRenderDrawColor(void *r, uint8_t a, uint8_t b, uint8_t c, uint8_t d)
{
	(void)r;
	colour[0] = a, colour[1] = b, colour[2] = c, colour[3] = d;
	return 0;
}
int SDL_GetRenderDrawBlendMode(void *r, int *b) { (void)r; *b = blend; return 0; }
int SDL_SetRenderDrawBlendMode(void *r, int b) { (void)r; blend = b; return 0; }
int SDL_RenderFillRect(void *r, const Rect *rect)
{
	(void)r;
	printf("fill %s blend=%d colour=%d,%d,%d,%d\n", rect ? "part" : "all", blend, colour[0],
	       colour[1], colour[2], colour[3]);
	return 0;
}
void SDL_RenderPresent(void *r)
{
	(void)r;
	printf("present blend=%d colour=%d,%d,%d,%d\n", blend, colour[0], colour[1], colour[2],
	       colour[3]);
}
Surface *SDL_GetWindowSurface(void *w) { (void)w; return &surface; }
int SDL_UpdateWindowSurface(void *w)
{
	(void)w;
	printf("shown %08x %08x\n", pixels[0], pixels[1]);
	return 0;
}
int SDL_UpdateWindowSurfaceRects(void *w, const Rect *r, int n)
{
	(void)r;
	(void)n;
	return SDL_UpdateWindowSurface(w);
}
