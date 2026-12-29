// Entry: the stages of a pipeline that completes the title's rectangle lists, converted, as the
// bytes of Metal libraries.
//
// - The title's vertex program becomes the object stage of the converter's geometry emulation: it
//   fetches its vertices itself. With a vertex layout the fetch is a function of its own, which
//   the pipeline links into the object stage by name.
// - The program that adds the fourth corner (a geometry program) becomes the mesh stage.
// - Both functions take two constants: "tessellationEnabled" (bool, false) and
//   "vertex_shader_output_size_fc" (int, vertex_output_byte_count).
#import "converter.h"

// The name the object stage calls the fetch of a vertex by; the converter gives the function it
// writes that name (converters 4.0.3 and 4.4.0).
static const char FETCH_OF_A_VERTEX_NAME[] = "irconverter_stage_in_shader";

// "name":number in a reflection's text, else `otherwise`.
static long number(NSString *reflection, const char *name, long otherwise)
{
    char key[96];
    snprintf(key, sizeof key, "\"%s\":", name);
    const char *at = strstr(reflection.UTF8String ?: "", key);
    long value;
    return at && sscanf(at + strlen(key), "%ld", &value) == 1 ? value : otherwise;
}

uint32_t rectangle_stages(void *p)
{
    struct rectangle_stages_args *a = p;
    a->ok = 0;
    a->object_len = a->mesh_len = a->fetch_len = 0;
    if (a->element_count > LAYOUT_ELEMENTS) {
        snprintf(a->err, sizeof a->err, "a vertex layout of %llu elements", a->element_count);
        return 0;
    }
    @autoreleasepool {
        struct conversion vertex = {
            .dxil = (const void *)a->vertex, .length = a->vertex_len, .stage = EMULATED_VERTEX,
            .with_bounds = a->with_bounds != 0, .elements = a->element, .element_count = a->element_count,
        };
        struct conversion geometry = {
            .dxil = (const void *)a->geometry, .length = a->geometry_len, .stage = EMULATED_GEOMETRY,
            .with_bounds = a->with_bounds != 0,
        };
        Converted *object = convert(&vertex, a->err, sizeof a->err);
        Converted *mesh = object ? convert(&geometry, a->err, sizeof a->err) : nil;
        if (!mesh) return 0;
        long vertex_output = number(object.reflection, "vertex_output_size_in_bytes", 0);
        long payload = number(mesh.reflection, "max_payload_size_in_bytes", 0);
        long triangles = number(mesh.reflection, "max_input_primitives_per_mesh_threadgroup", 0);
        if (vertex_output <= 0 || payload <= 0 || triangles <= 0) {
            snprintf(a->err, sizeof a->err, "geometry emulation sizes: vertex output %ld, payload %ld, primitives %ld", vertex_output, payload, triangles);
            return 0;
        }
        u64 needed = object.library.length + mesh.library.length + object.fetch.length;
        if (needed > a->capacity) {
            snprintf(a->err, sizeof a->err, "libraries of %llu bytes, room for %llu", needed, a->capacity);
            return 0;
        }
        a->object_len = object.library.length;
        a->mesh_len = mesh.library.length;
        a->fetch_len = object.fetch.length;
        uint8_t *to = (uint8_t *)a->bytes;
        [object.library getBytes:to length:a->object_len];
        [mesh.library getBytes:to + a->object_len length:a->mesh_len];
        [object.fetch getBytes:to + a->object_len + a->mesh_len length:a->fetch_len];
        a->vertex_output_byte_count = (u64)vertex_output;
        a->payload_byte_count = (u64)payload;
        a->triangles_per_mesh_threadgroup = (u64)triangles;
        a->runs_of_the_mesh_stage = (u64)number(mesh.reflection, "instance_count", 1);
        snprintf(a->object_name, sizeof a->object_name, "%s.dxil_irconverter_object_shader", object.name.UTF8String);
        strlcpy(a->mesh_name, mesh.name.UTF8String, sizeof a->mesh_name);
        strlcpy(a->fetch_name, object.fetch ? FETCH_OF_A_VERTEX_NAME : "", sizeof a->fetch_name);
        a->ok = 1;
    }
    return 0;
}
