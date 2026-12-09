/*
 * SPDX-License-Identifier: MIT
 *
 * libSDL2.so for ports: nothing of its own, only a need of libSDL2-2.0.so.0. Some ports load
 * SDL2 by its link name at run time rather than link it, as SoLoud's "SDL2 (dynamic)" backend
 * does (Apotris: dlopen "SDL2.so", then "libSDL2.so"). Other firmwares have that name in
 * /usr/lib; BaseOS has no SDL2 there at all, so SoLoud found none, started no sound, and Apotris
 * went down stopping its first sound on starting a game. dlopen of this loads the SDL2 a port
 * already has, the one first on its LD_LIBRARY_PATH, mali or vendor, and dlsym on it finds SDL2's
 * functions in that.
 */
