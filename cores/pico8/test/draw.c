/* PICO-8 as test-shim.sh plays it: a frame presented through a renderer, then two shown through
 * the window's surface, then the surface's pixels as the game is left with them. */
#include <stdint.h>
#include <stdio.h>

void SDL_RenderPresent(void *);
int SDL_UpdateWindowSurface(void *);
extern uint32_t pixels[2];

int main(void)
{
	int renderer, window;
	SDL_RenderPresent(&renderer);
	SDL_UpdateWindowSurface(&window);
	SDL_UpdateWindowSurface(&window);
	printf("kept %08x %08x\n", pixels[0], pixels[1]);
	return 0;
}
