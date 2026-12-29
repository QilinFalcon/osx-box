// Converted programs on the disk, one file each.
#pragma once
#import "converter.h"

// Keeps them in `folder`, apart by GPU and converter. Before the first is asked for.
void keep_converted_programs_in(NSString *folder);
Converted *kept_program(NSString *key);
void keep_program(NSString *key, Converted *program);
