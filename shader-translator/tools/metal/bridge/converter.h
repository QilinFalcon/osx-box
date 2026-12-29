// Apple's Metal shader converter, loaded at run time from WINMAC_MSC_LIB.
#pragma once
#import <Foundation/Foundation.h>
#include "entries.h"

// How a program is converted: by itself, or as one of the two of the converter's geometry
// emulation: the vertex program (its object function) or the geometry program (a mesh function).
enum stage_of_the_emulation { PLAIN = 0, EMULATED_VERTEX = 1, EMULATED_GEOMETRY = 2 };

struct conversion {
    // The container with its root signature.
    const void *dxil;
    size_t length;
    enum stage_of_the_emulation stage;
    // A pixel program whose second target is the first one's second source.
    bool dual_source;
    // The converter checks the bounds of what the program reads, also where it need not.
    bool with_bounds;
    // The title's vertex layout, for a vertex program whose fetch of a vertex becomes a function of its own.
    const struct layout_element *elements;
    size_t element_count;
};

// A program converted: the bytes of a Metal library, its function's name, the converter's words
// about it, and with a vertex layout the library of the function that fetches a vertex.
@interface Converted : NSObject
@property NSData *library, *fetch;
@property NSString *name, *reflection;
@end

// Which GPU to convert for (MTLGPUFamily). Before anything is converted.
void convert_for_family(int family);
// The program converted, or nil with the reason in `err`.
Converted *convert(const struct conversion *program, char *err, size_t err_size);
// What tells one conversion from any other: the program and all that is asked of the converter.
NSString *key_of_the_conversion(const struct conversion *program);
// Tells one converter from another, so that a new one converts again.
u64 which_converter(void);
int family_converted_for(void);
