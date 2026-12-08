#include <SDL.h>
#include <stdio.h>

/* Temporary probe for the macOS input bug: does SDL's render scale apply to
   (a) SDL_RenderCopy into the window and (b) primitives into a render TARGET
   texture?  '#' = the green fill landed there.  Delete after use. */

int main(void)
{
    if (SDL_Init(SDL_INIT_VIDEO) != 0) { printf("init: %s\n", SDL_GetError()); return 1; }
    SDL_Window* win = SDL_CreateWindow("probe", SDL_WINDOWPOS_CENTERED,
                                       SDL_WINDOWPOS_CENTERED, 300, 200,
                                       SDL_WINDOW_ALLOW_HIGHDPI);
    SDL_Renderer* r = SDL_CreateRenderer(win, -1, 0);
    if (!r) { printf("renderer: %s\n", SDL_GetError()); return 1; }

    int ww = 0, wh = 0, pw = 0, ph = 0;
    SDL_GetWindowSize(win, &ww, &wh);
    SDL_GetRendererOutputSize(r, &pw, &ph);
    printf("SDL %d.%d.%d: window = %dx%d window coords, renderer output = %dx%d device px\n",
           SDL_MAJOR_VERSION, SDL_MINOR_VERSION, SDL_PATCHLEVEL, ww, wh, pw, ph);
    { SDL_RendererInfo info; if (SDL_GetRendererInfo(r, &info) == 0) printf("renderer: %s\n", info.name); }

    SDL_Texture* t = SDL_CreateTexture(r, SDL_PIXELFORMAT_ARGB8888,
                                       SDL_TEXTUREACCESS_STATIC, 10, 10);
    Uint32 src[100];
    int i;
    for (i = 0; i < 100; ++i) src[i] = 0xFF00FF00u;
    SDL_UpdateTexture(t, NULL, src, 10 * 4);

    SDL_SetRenderDrawColor(r, 0, 0, 0, 255);
    SDL_RenderClear(r);
    printf("RenderSetScale(2,2) -> %d\n", SDL_RenderSetScale(r, 2.0f, 2.0f));

    SDL_Rect dst;
    dst.x = 10; dst.y = 10; dst.w = 10; dst.h = 10;
    printf("RenderCopy into window at 10,10 10x10 -> %d\n",
           SDL_RenderCopy(r, t, NULL, &dst));

    printf("(a) what the window's back buffer holds, probed in DEVICE pixels "
           "(6px steps):\n");
    int py, px;
    for (py = 6; py < 48; py += 6) {
        char line[64];
        int n = 0;
        int bad = 0;
        for (px = 6; px < 96; px += 6) {
            SDL_Rect q; q.x = px; q.y = py; q.w = 1; q.h = 1;
            Uint32 c = 0;
            if (SDL_RenderReadPixels(r, &q, SDL_PIXELFORMAT_ARGB8888, &c, 4) != 0) {
                printf("   readpixels: %s\n", SDL_GetError());
                bad = 1; break;
            }
            line[n++] = (((c >> 8) & 0xFF) > 128) ? '#' : '.';
        }
        if (bad) break;
        line[n] = 0;
        printf("   y=%2d %s\n", py, line);
    }
    SDL_RenderPresent(r);
    SDL_PumpEvents();

    /* (b) a 2x2 fill at 2,2 inside a 10x10 TARGET texture, scale still 2;
       read back with the target still selected, in TARGET pixels. */
    SDL_Texture* tgt = SDL_CreateTexture(r, SDL_PIXELFORMAT_ARGB8888,
                                         SDL_TEXTUREACCESS_TARGET, 10, 10);
    if (!tgt) {
        printf("(b) no target texture: %s\n", SDL_GetError());
    } else {
        SDL_SetRenderTarget(r, tgt);
        SDL_SetRenderDrawColor(r, 0, 0, 0, 255);
        SDL_RenderClear(r);
        SDL_SetRenderDrawColor(r, 0x00, 0xFF, 0x00, 255);
        SDL_Rect fr; fr.x = 2; fr.y = 2; fr.w = 2; fr.h = 2;
        printf("RenderFillRect into target at 2,2 2x2 -> %d\n", SDL_RenderFillRect(r, &fr));
        Uint32 buf[10 * 10];
        int rc = SDL_RenderReadPixels(r, NULL, SDL_PIXELFORMAT_ARGB8888, buf, 10 * 4);
        SDL_SetRenderTarget(r, NULL);
        if (rc != 0) printf("(b) readpixels on target: %s\n", SDL_GetError());
        else {
            printf("(b) what the 10x10 target holds, in target px:\n");
            int y, x;
            for (y = 0; y < 10; ++y) {
                char line[16];
                for (x = 0; x < 10; ++x)
                    line[x] = (((buf[y * 10 + x] >> 8) & 0xFF) > 128) ? '#' : '.';
                line[10] = 0;
                printf("   y=%d %s\n", y, line);
            }
        }
    }
    SDL_DestroyRenderer(r);
    SDL_DestroyWindow(win);
    SDL_Quit();
    return 0;
}
