// The device and the queue of the library (library.m), for the files that hold its other
// entries. Both are nothing until GRAPHICS_LAYER_LIBRARY_OPEN has answered well.
#pragma once
#import "metal4_queue.h"

id<MTLDevice> _Nullable graphics_layer_library_device(void);
SeamsQueue *_Nullable graphics_layer_library_queue(void);
// Held around everything that is given to the queue.
NSLock *_Nonnull graphics_layer_library_committing(void);
