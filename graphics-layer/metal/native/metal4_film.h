// A film of what the layer itself shows, for a measurement that is filmed: the picture of each drawable goes to the
// Mac's video encoder as the memory it already is, once it is on the screen. No window is captured, so the window
// server composites nothing for it and the GPU the game needs copies and scales nothing.
//
// Asked for by a file: GRAPHICS_LAYER_FILM_REQUEST names it, and it holds "<seconds> <file.mp4>". The layer looks for
// it twice a second, takes it away and films from the next picture on for that long. Without the name, nothing.
#import <Metal/Metal.h>
#import <QuartzCore/QuartzCore.h>

// Called with each drawable before it is presented.
void seamsFilmWhenItIsOnTheScreen(id<CAMetalDrawable> drawable);
