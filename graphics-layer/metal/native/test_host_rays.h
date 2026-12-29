// What the test host has for ray structures: structures by handle, inside the memory cap and
// resident, Metal's sizes, and the kernel that makes triangles.
#pragma once
#import "test_host.h"

// Whether this Mac's device builds the structures of metal4_ray_structures.h.
bool graphics_layer_test_host_builds_ray_structures(SeamsTestHost *host);
// Metal's sizes for a shape (graphics_layer_metal4_ray_structure_sizes).
bool graphics_layer_test_host_ray_structure_sizes(SeamsTestHost *host, const uint64_t *words, size_t wordCount, uint64_t sizes[3]);
// A structure of that many bytes with nothing built in it: its handle, or 0 if it would go
// over the memory cap or the device gives none.
uint64_t graphics_layer_test_host_ray_structure(SeamsTestHost *host, uint64_t byteCount, uint64_t *resourceId);
