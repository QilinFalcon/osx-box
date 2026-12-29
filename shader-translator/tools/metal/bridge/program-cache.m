// A file: "VMIR", the byte counts of the function's name, of the reflection and of the library,
// then the three.
#import "program-cache.h"
#include <pthread.h>

struct head { uint32_t magic, name, reflection, library; };
static const uint32_t MAGIC = 0x564D4952;

static NSString *folder;

void keep_converted_programs_in(NSString *asked)
{
    NSString *name = [NSString stringWithFormat:@"converted-programs-f%d-c%016llx", family_converted_for(), which_converter()];
    NSString *path = [asked stringByAppendingPathComponent:name];
    NSError *error = nil;
    if ([NSFileManager.defaultManager createDirectoryAtPath:path withIntermediateDirectories:YES attributes:nil error:&error])
        folder = path;
    else
        fprintf(stderr, "winmac_metal: converted programs are not kept: %s\n", error.localizedDescription.UTF8String);
}

static NSString *file_of(NSString *key)
{
    return [[folder stringByAppendingPathComponent:key] stringByAppendingPathExtension:@"ir"];
}

Converted *kept_program(NSString *key)
{
    NSData *file = folder ? [NSData dataWithContentsOfFile:file_of(key)] : nil;
    struct head head;
    if (file.length < sizeof head) return nil;
    memcpy(&head, file.bytes, sizeof head);
    size_t reflection_at = sizeof head + (size_t)head.name, library_at = reflection_at + head.reflection;
    if (head.magic != MAGIC || !head.name || !head.library || library_at + head.library != file.length) return nil;
    NSData *(^part)(size_t, size_t) = ^(size_t at, size_t length) { return [file subdataWithRange:NSMakeRange(at, length)]; };
    Converted *program = [Converted new];
    program.name = [[NSString alloc] initWithData:part(sizeof head, head.name) encoding:NSUTF8StringEncoding];
    program.reflection = [[NSString alloc] initWithData:part(reflection_at, head.reflection) encoding:NSUTF8StringEncoding];
    program.library = part(library_at, head.library);
    return program.name ? program : nil;
}

void keep_program(NSString *key, Converted *program)
{
    if (!folder) return;
    NSData *name = [program.name dataUsingEncoding:NSUTF8StringEncoding];
    NSData *reflection = [program.reflection dataUsingEncoding:NSUTF8StringEncoding] ?: [NSData data];
    struct head head = {MAGIC, (uint32_t)name.length, (uint32_t)reflection.length, (uint32_t)program.library.length};
    NSMutableData *file = [NSMutableData dataWithBytes:&head length:sizeof head];
    [file appendData:name];
    [file appendData:reflection];
    [file appendData:program.library];
    // Atomically: whole or not at all, also beside another process that writes the same program.
    [file writeToFile:file_of(key) atomically:YES];
}
