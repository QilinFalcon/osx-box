// Entry: one program as the bytes of a Metal library, from the disk or converted now.
#import "program-cache.h"
#include <pthread.h>

// Threads that ask for one program convert it once: the others then find it on the disk.
static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t one_is_done = PTHREAD_COND_INITIALIZER;
static NSMutableSet<NSString *> *being_converted;

static void begin(NSString *key)
{
    pthread_mutex_lock(&lock);
    if (!being_converted) being_converted = [NSMutableSet new];
    while ([being_converted containsObject:key]) pthread_cond_wait(&one_is_done, &lock);
    [being_converted addObject:key];
    pthread_mutex_unlock(&lock);
}

static void end(NSString *key)
{
    pthread_mutex_lock(&lock);
    [being_converted removeObject:key];
    pthread_cond_broadcast(&one_is_done);
    pthread_mutex_unlock(&lock);
}

uint32_t converted_program(void *p)
{
    struct converted_program_args *a = p;
    a->status = PROGRAM_REFUSED;
    a->library_len = a->reflection_len = 0;
    struct conversion asked = {
        .dxil = (const void *)a->dxil, .length = a->dxil_len,
        .dual_source = a->dual_source != 0, .with_bounds = a->with_bounds != 0,
    };
    @autoreleasepool {
        NSString *key = key_of_the_conversion(&asked);
        Converted *program = kept_program(key);
        if (!program && a->from_the_cache_only) {
            a->status = PROGRAM_NOT_CACHED;
            return 0;
        }
        if (!program) {
            begin(key);
            program = kept_program(key);
            if (!program && (program = convert(&asked, a->err, sizeof a->err))) keep_program(key, program);
            end(key);
        }
        if (!program) return 0;
        NSData *reflection = [program.reflection dataUsingEncoding:NSUTF8StringEncoding];
        a->library_len = program.library.length;
        a->reflection_len = reflection.length;
        if (a->library_len + a->reflection_len > a->capacity) {
            a->status = NO_ROOM_FOR_THE_PROGRAM;
            return 0;
        }
        uint8_t *to = (uint8_t *)a->bytes;
        [program.library getBytes:to length:a->library_len];
        [reflection getBytes:to + a->library_len length:a->reflection_len];
        strlcpy(a->name, program.name.UTF8String, sizeof a->name);
        a->status = PROGRAM_CONVERTED;
    }
    return 0;
}
