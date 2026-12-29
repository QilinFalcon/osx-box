// The entries for Apple's shader converter, over the converter that is kept
// (`kept/tools/metal/bridge/converter.h`): one program converted, its parts taken, and what is
// converted for. The words are those of `lib.rs`.
#import "converter.h"
#import <Metal/Metal.h>

struct vertex_element {
    const char *semantic;
    uint32_t semantic_index, format, slot, byte_offset, instances_a_value, is_of_an_instance;
};

struct convert_program {
    const void *container;
    uint64_t container_byte_count;
    const struct vertex_element *elements;
    uint64_t element_count;
    uint32_t stage, has_a_second_source, gpu_family;
    uint64_t converted, library_byte_count, fetch_byte_count, reflection_byte_count;
    char name[128], message[256];
};

int32_t convert_program(void *p)
{
    struct convert_program *words = p;
    words->message[0] = 0;
    if (words->element_count > LAYOUT_ELEMENTS) {
        snprintf(words->message, sizeof words->message, "a vertex layout of %llu elements", words->element_count);
        return 1;
    }
    struct layout_element elements[LAYOUT_ELEMENTS] = {0};
    for (uint64_t i = 0; i < words->element_count; i++) {
        const struct vertex_element *from = &words->elements[i];
        strlcpy(elements[i].semantic, from->semantic, sizeof elements[i].semantic);
        elements[i].semantic_index = from->semantic_index;
        elements[i].format = from->format;
        elements[i].slot = from->slot;
        elements[i].offset = from->byte_offset;
        elements[i].step_rate = from->instances_a_value;
        elements[i].per_instance = from->is_of_an_instance;
    }
    struct conversion program = {
        .dxil = words->container, .length = words->container_byte_count, .stage = (enum stage_of_the_emulation)words->stage,
        .dual_source = words->has_a_second_source != 0, .with_bounds = true, .elements = elements, .element_count = words->element_count,
    };
    @autoreleasepool {
        convert_for_family((int)words->gpu_family);
        Converted *converted = convert(&program, words->message, sizeof words->message);
        if (!converted) return 1;
        words->library_byte_count = converted.library.length;
        words->fetch_byte_count = converted.fetch.length;
        words->reflection_byte_count = [converted.reflection lengthOfBytesUsingEncoding:NSUTF8StringEncoding];
        strlcpy(words->name, converted.name.UTF8String, sizeof words->name);
        words->converted = (uint64_t)CFBridgingRetain(converted);
    }
    return 0;
}

struct take_converted {
    uint64_t converted;
    void *library, *fetch, *reflection;
};

int32_t take_converted(void *p)
{
    struct take_converted *words = p;
    @autoreleasepool {
        Converted *converted = CFBridgingRelease((void *)words->converted);
        [converted.library getBytes:words->library length:converted.library.length];
        [converted.fetch getBytes:words->fetch length:converted.fetch.length];
        NSData *reflection = [converted.reflection dataUsingEncoding:NSUTF8StringEncoding];
        [reflection getBytes:words->reflection length:reflection.length];
    }
    return 0;
}

struct converted_for {
    uint64_t converter;
    uint32_t gpu_family;
};

int32_t converted_for(void *p)
{
    struct converted_for *words = p;
    words->converter = which_converter();
    @autoreleasepool {
        id<MTLDevice> device = MTLCreateSystemDefaultDevice();
        for (NSInteger family = MTLGPUFamilyApple10; family >= MTLGPUFamilyApple7; family--) {
            if (![device supportsFamily:(MTLGPUFamily)family]) continue;
            words->gpu_family = (uint32_t)family;
            return words->converter ? 0 : 1;
        }
    }
    return 1;
}
