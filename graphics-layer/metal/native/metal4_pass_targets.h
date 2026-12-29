// The targets of a pass list: their check and the pass descriptor made of them. For the
// native files of this folder only.
#pragma once
#import "metal4_list_words.h"
#import "metal4_pass_encoder.h"

NS_ASSUME_NONNULL_BEGIN

// The area every target of a pass has: that of the smallest.
typedef struct SeamsPassExtent {
    NSUInteger width;
    NSUInteger height;
} SeamsPassExtent;

// Checks the command that begins a pass: its words, and with the host that every texture can
// be the target the list makes of it. If the result is GRAPHICS_LAYER_LIST_OK, `extent` is filled in.
SeamsListStatus seamsCheckPassTargets(const SeamsCommand *targets, const SeamsPassHost *host, SeamsPassExtent *extent);

// The descriptor of the pass. Only called for targets `seamsCheckPassTargets` found sound.
MTL4RenderPassDescriptor *seamsPassDescriptor(const SeamsCommand *targets, const SeamsPassHost *host);

NS_ASSUME_NONNULL_END
