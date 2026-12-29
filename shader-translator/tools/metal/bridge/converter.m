#include "converter.h"
#include <CommonCrypto/CommonDigest.h>
#include <Metal/Metal.h>
#include <dlfcn.h>
#include <os/lock.h>
#include <pthread.h>
#include <sys/stat.h>

@implementation Converted
@end

typedef struct IRCompiler IRCompiler;
typedef struct IRObject IRObject;
typedef struct IRError IRError;
typedef struct IRMetalLibBinary IRMetalLibBinary;
typedef struct IRShaderReflection IRShaderReflection;

// IRInputElementDescriptor1 and IRVersionedInputLayoutDescriptor (version 1).
struct ir_input_element { uint32_t semantic_index, format, slot, offset, step_rate, slot_class; };
struct ir_input_layout {
    uint32_t version;
    const char *names[31];
    struct ir_input_element elements[31];
    uint32_t count;
};

static struct {
    IRCompiler *(*CompilerCreate)(void);
    void (*CompilerDestroy)(IRCompiler *);
    IRObject *(*ObjectCreateFromDXIL)(const uint8_t *, size_t, int);
    IRObject *(*CompileAndLink)(IRCompiler *, const char *, const IRObject *, IRError **);
    int (*ObjectStage)(const IRObject *);
    void (*ObjectDestroy)(IRObject *);
    IRMetalLibBinary *(*LibCreate)(void);
    bool (*ObjectLib)(const IRObject *, int, IRMetalLibBinary *);
    size_t (*LibSize)(const IRMetalLibBinary *);
    size_t (*LibBytes)(const IRMetalLibBinary *, uint8_t *);
    void (*LibDestroy)(IRMetalLibBinary *);
    uint32_t (*ErrorCode)(const IRError *);
    void (*ErrorDestroy)(IRError *);
    IRShaderReflection *(*ReflCreate)(void);
    bool (*ObjectRefl)(const IRObject *, int, IRShaderReflection *);
    const char *(*ReflEntry)(const IRShaderReflection *);
    const char *(*ReflJSON)(const IRShaderReflection *);
    void (*ReflReleaseString)(const char *);
    void (*ReflDestroy)(IRShaderReflection *);
    void (*EnableEmulation)(IRCompiler *, bool);
    void (*HasGeometryShader)(IRCompiler *, bool);
    void (*InputTopology)(IRCompiler *, int);
    void (*StageInMode)(IRCompiler *, uint32_t);
    bool (*SynthesizeStageIn)(IRCompiler *, const IRShaderReflection *, const void *, IRMetalLibBinary *);
    void (*DualSource)(IRCompiler *, int);
    void (*CompatibilityFlags)(IRCompiler *, uint64_t);
    void (*MinimumFamily)(IRCompiler *, int);
    // C++ entries of the converter D3DMetal ships; the public converter lacks them.
    void (*Yield)(IRCompiler *, bool, int, uint16_t, uint16_t);
    void (*GloballyCoherent)(IRCompiler *, bool);
    void (*FP64Emulation)(IRCompiler *, bool);
    void (*FloatToUnorm)(IRCompiler *, bool);
    void (*PayloadReadWA)(IRCompiler *, bool);
    void (*ShaderDetection)(IRCompiler *, bool);
} ir;

static const struct { void **function; const char *name; bool may_be_missing; } FUNCTIONS[] = {
    {(void **)&ir.CompilerCreate, "IRCompilerCreate"},
    {(void **)&ir.CompilerDestroy, "IRCompilerDestroy"},
    {(void **)&ir.ObjectCreateFromDXIL, "IRObjectCreateFromDXIL"},
    {(void **)&ir.CompileAndLink, "IRCompilerAllocCompileAndLink"},
    {(void **)&ir.ObjectStage, "IRObjectGetMetalIRShaderStage"},
    {(void **)&ir.ObjectDestroy, "IRObjectDestroy"},
    {(void **)&ir.LibCreate, "IRMetalLibBinaryCreate"},
    {(void **)&ir.ObjectLib, "IRObjectGetMetalLibBinary"},
    {(void **)&ir.LibSize, "IRMetalLibGetBytecodeSize"},
    {(void **)&ir.LibBytes, "IRMetalLibGetBytecode"},
    {(void **)&ir.LibDestroy, "IRMetalLibBinaryDestroy"},
    {(void **)&ir.ErrorCode, "IRErrorGetCode"},
    {(void **)&ir.ErrorDestroy, "IRErrorDestroy"},
    {(void **)&ir.ReflCreate, "IRShaderReflectionCreate"},
    {(void **)&ir.ObjectRefl, "IRObjectGetReflection"},
    {(void **)&ir.ReflEntry, "IRShaderReflectionGetEntryPointFunctionName"},
    {(void **)&ir.ReflJSON, "IRShaderReflectionCopyJSONString"},
    {(void **)&ir.ReflReleaseString, "IRShaderReflectionReleaseString"},
    {(void **)&ir.ReflDestroy, "IRShaderReflectionDestroy"},
    {(void **)&ir.EnableEmulation, "IRCompilerEnableGeometryAndTessellationEmulation"},
    {(void **)&ir.HasGeometryShader, "IRCompilerSetHasGeometryShader"},
    {(void **)&ir.InputTopology, "IRCompilerSetInputTopology"},
    {(void **)&ir.StageInMode, "IRCompilerSetStageInGenerationMode"},
    {(void **)&ir.SynthesizeStageIn, "IRMetalLibSynthesizeStageInFunction"},
    {(void **)&ir.DualSource, "IRCompilerSetDualSourceBlendingConfiguration"},
    {(void **)&ir.CompatibilityFlags, "IRCompilerSetCompatibilityFlags"},
    {(void **)&ir.MinimumFamily, "IRCompilerSetMinimumGPUFamily"},
    {(void **)&ir.Yield, "_Z21IRCompilerEnableYieldP10IRCompilerb17DXIL2AIRYieldModett", true},
    {(void **)&ir.GloballyCoherent, "_Z33IRCompilerSupportGloballyCoherentP10IRCompilerb", true},
    {(void **)&ir.FP64Emulation, "_Z29IRCompilerEnableFP64EmulationP10IRCompilerb", true},
    {(void **)&ir.FloatToUnorm, "_Z27IRCompilerPatchFloatToUnormP10IRCompilerb", true},
    {(void **)&ir.PayloadReadWA, "_Z32IRCompilerEnableGOSPayloadReadWAP10IRCompilerb", true},
    {(void **)&ir.ShaderDetection, "_Z31IRCompilerEnableShaderDetectionP10IRCompilerb", true},
};

static int family;

void convert_for_family(int asked) { family = asked; }
int family_converted_for(void) { return family; }

static const char *path_of_the_converter(void) { return getenv("WINMAC_MSC_LIB"); }

u64 which_converter(void)
{
    struct stat file;
    const char *path = path_of_the_converter();
    if (!path || stat(path, &file) != 0) return 0;
    u64 hash = 0xcbf29ce484222325ull;
    u64 parts[] = {(u64)file.st_size, (u64)file.st_mtimespec.tv_sec, (u64)file.st_mtimespec.tv_nsec};
    for (size_t i = 0; i < 3; i++) hash = (hash ^ parts[i]) * 0x100000001b3ull;
    return hash;
}

// Under `one_at_a_time`.
static bool loaded(char *err, size_t err_size)
{
    static bool whole;
    if (whole) return true;
    const char *path = path_of_the_converter();
    void *library = path ? dlopen(path, RTLD_NOW | RTLD_LOCAL) : NULL;
    if (!library) {
        snprintf(err, err_size, "the converter does not load: %s", path ? dlerror() : "WINMAC_MSC_LIB is not set");
        return false;
    }
    for (size_t i = 0; i < sizeof FUNCTIONS / sizeof *FUNCTIONS; i++) {
        *FUNCTIONS[i].function = dlsym(library, FUNCTIONS[i].name);
        if (!*FUNCTIONS[i].function && !FUNCTIONS[i].may_be_missing) {
            snprintf(err, err_size, "the converter has no %s", FUNCTIONS[i].name);
            return false;
        }
    }
    return whole = true;
}

// The converter's compatibility flags, as D3DMetal sets them. 0x80 and 0x600 have no public name.
static uint64_t flags_for(const struct conversion *program)
{
    enum { BOUNDS = 1, INFINITE_POSITION_IS_NAN = 2, LEAST_LOD = 4, LOD_BIAS = 8, INVARIANT_POSITION = 16, NAN_SAMPLE_IS_ZERO = 32 };
    // The layer finds memory by its page and shows a root buffer as the piece it lies in: only this
    // check keeps a program from writing past what it was given.
    uint64_t flags = BOUNDS | INFINITE_POSITION_IS_NAN | LEAST_LOD | INVARIANT_POSITION | 0x80 | 0x600;
    if (family < MTLGPUFamilyApple10) flags |= LOD_BIAS | NAN_SAMPLE_IS_ZERO;
    return flags;
}

static IRCompiler *compiler_for(const struct conversion *program)
{
    IRCompiler *compiler = ir.CompilerCreate();
    ir.CompatibilityFlags(compiler, flags_for(program));
    ir.MinimumFamily(compiler, family);
    if (ir.Yield && family >= MTLGPUFamilyApple9) ir.Yield(compiler, true, 3, 128, 2048);
    if (ir.GloballyCoherent) ir.GloballyCoherent(compiler, true);
    if (ir.FP64Emulation) ir.FP64Emulation(compiler, true);
    if (ir.FloatToUnorm) ir.FloatToUnorm(compiler, true);
    if (ir.PayloadReadWA) ir.PayloadReadWA(compiler, true);
    if (ir.ShaderDetection) ir.ShaderDetection(compiler, family >= MTLGPUFamilyApple8);
    if (program->dual_source) ir.DualSource(compiler, 1);
    if (program->stage != PLAIN) ir.EnableEmulation(compiler, true);
    if (program->stage == EMULATED_VERTEX) {
        enum { TRIANGLES = 3 };
        ir.HasGeometryShader(compiler, true);
        ir.InputTopology(compiler, TRIANGLES);
    }
    enum { FETCH_IN_A_FUNCTION_OF_ITS_OWN = 1 };
    if (program->element_count) ir.StageInMode(compiler, FETCH_IN_A_FUNCTION_OF_ITS_OWN);
    return compiler;
}

static NSData *bytes_of(const IRMetalLibBinary *library)
{
    NSMutableData *bytes = [NSMutableData dataWithLength:ir.LibSize(library)];
    ir.LibBytes(library, bytes.mutableBytes);
    return bytes;
}

// The first input the converted vertex program reads (the reflection's "vertex_inputs", each
// "name":"<semantic in small letters><index>") that no element of the layout names; nil if none.
static NSString *input_the_layout_leaves_out(NSString *reflection, const struct conversion *program)
{
    static const char key[] = "\"name\":\"";
    const char *at = strstr(reflection.UTF8String ?: "", "\"vertex_inputs\":[");
    const char *end = at ? strchr(at, ']') : NULL;
    while (end && (at = strstr(at, key)) && at < end) {
        at += sizeof key - 1;
        const char *close = strchr(at, '"');
        if (!close || close > end) break;
        size_t length = (size_t)(close - at);
        bool named = false;
        for (size_t i = 0; i < program->element_count && !named; i++) {
            char name[64];
            int n = snprintf(name, sizeof name, "%.39s%llu", program->elements[i].semantic, program->elements[i].semantic_index);
            named = (size_t)n == length && strncasecmp(name, at, length) == 0;
        }
        if (!named) return [[NSString alloc] initWithBytes:at length:length encoding:NSUTF8StringEncoding];
        at = close;
    }
    return nil;
}

static NSData *fetch_of_a_vertex(IRCompiler *compiler, const IRShaderReflection *reflection, const struct conversion *program)
{
    struct ir_input_layout layout = {.version = 1, .count = (uint32_t)program->element_count};
    char names[LAYOUT_ELEMENTS][40];
    for (size_t i = 0; i < program->element_count; i++) {
        const struct layout_element *from = &program->elements[i];
        strlcpy(names[i], from->semantic, sizeof names[i]);
        layout.names[i] = names[i];
        layout.elements[i] = (struct ir_input_element){
            (uint32_t)from->semantic_index, (uint32_t)from->format, (uint32_t)from->slot,
            (uint32_t)from->offset, (uint32_t)from->step_rate, from->per_instance != 0};
    }
    IRMetalLibBinary *library = ir.LibCreate();
    NSData *bytes = ir.SynthesizeStageIn(compiler, reflection, &layout, library) ? bytes_of(library) : nil;
    ir.LibDestroy(library);
    return bytes;
}

// What is read out of a compiled program; nil with the reason in `err`.
static Converted *read_out(IRCompiler *compiler, const IRObject *object, const struct conversion *program, char *err, size_t err_size)
{
    int stage = ir.ObjectStage(object);
    IRMetalLibBinary *library = ir.LibCreate();
    IRShaderReflection *reflection = ir.ReflCreate();
    Converted *converted = nil;
    if (!ir.ObjectLib(object, stage, library) || !ir.ObjectRefl(object, stage, reflection)) {
        snprintf(err, err_size, "no library or no reflection for stage %d", stage);
    } else {
        converted = [Converted new];
        converted.library = bytes_of(library);
        converted.name = @(ir.ReflEntry(reflection) ?: "main");
        const char *text = ir.ReflJSON(reflection);
        if (text) {
            converted.reflection = @(text);
            ir.ReflReleaseString(text);
        }
        if (program->element_count) {
            // The converter faults on a layout that leaves out an input the program reads.
            NSString *left_out = input_the_layout_leaves_out(converted.reflection, program);
            if (left_out) {
                snprintf(err, err_size, "the vertex layout names no %s, which the program reads", left_out.UTF8String);
                converted = nil;
            } else if (!(converted.fetch = fetch_of_a_vertex(compiler, reflection, program))) {
                snprintf(err, err_size, "the converter wrote no fetch of a vertex for the layout");
                converted = nil;
            }
        }
    }
    ir.ReflDestroy(reflection);
    ir.LibDestroy(library);
    return converted;
}

struct work { const struct conversion *program; char *err; size_t err_size; void *converted; };

static void *convert_here(void *p)
{
    struct work *work = p;
    pthread_setname_np("winmac converter");
    @autoreleasepool {
        IRCompiler *compiler = compiler_for(work->program);
        IRObject *given = ir.ObjectCreateFromDXIL(work->program->dxil, work->program->length, 0);
        IRError *error = NULL;
        IRObject *made = given ? ir.CompileAndLink(compiler, NULL, given, &error) : NULL;
        if (made) {
            work->converted = (void *)CFBridgingRetain(read_out(compiler, made, work->program, work->err, work->err_size));
            ir.ObjectDestroy(made);
        } else {
            snprintf(work->err, work->err_size, "the converter refused it (error %u)", error ? ir.ErrorCode(error) : 0);
        }
        if (error) ir.ErrorDestroy(error);
        if (given) ir.ObjectDestroy(given);
        ir.CompilerDestroy(compiler);
    }
    return NULL;
}

Converted *convert(const struct conversion *program, char *err, size_t err_size)
{
    // D3DMetal's converter gives damaged libraries when several threads convert at once.
    static os_unfair_lock one_at_a_time = OS_UNFAIR_LOCK_INIT;
    struct work work = {program, err, err_size, NULL};
    os_unfair_lock_lock(&one_at_a_time);
    if (loaded(err, err_size)) {
        // It recurses deeper than the stack an entry runs on.
        pthread_attr_t deep;
        pthread_t thread;
        pthread_attr_init(&deep);
        pthread_attr_setstacksize(&deep, 16 << 20);
        if (pthread_create(&thread, &deep, convert_here, &work) == 0) pthread_join(thread, NULL);
        else snprintf(err, err_size, "no thread to convert on");
        pthread_attr_destroy(&deep);
    }
    os_unfair_lock_unlock(&one_at_a_time);
    return CFBridgingRelease(work.converted);
}

NSString *key_of_the_conversion(const struct conversion *program)
{
    uint64_t flags = flags_for(program);
    uint32_t asked[] = {program->stage, program->dual_source, (uint32_t)family, (uint32_t)flags, (uint32_t)(flags >> 32)};
    unsigned char digest[CC_SHA256_DIGEST_LENGTH];
    CC_SHA256_CTX hash;
    CC_SHA256_Init(&hash);
    CC_SHA256_Update(&hash, asked, sizeof asked);
    CC_SHA256_Update(&hash, program->dxil, (CC_LONG)program->length);
    CC_SHA256_Final(digest, &hash);
    NSMutableString *key = [NSMutableString new];
    for (size_t i = 0; i < sizeof digest; i++) [key appendFormat:@"%02x", digest[i]];
    return key;
}
