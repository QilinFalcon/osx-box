#import "test_host_rays.h"
#import "metal4_ray_structures.h"
#import "test_host_state.h"

bool graphics_layer_test_host_builds_ray_structures(SeamsTestHost *host) {
    return graphics_layer_metal4_device_builds_ray_structures(seamsTestStateOf(host).device);
}

bool graphics_layer_test_host_ray_structure_sizes(SeamsTestHost *host, const uint64_t *words, size_t wordCount, uint64_t sizes[3]) {
    return graphics_layer_metal4_ray_structure_sizes(seamsTestStateOf(host).device, words, wordCount, sizes);
}

uint64_t graphics_layer_test_host_ray_structure(SeamsTestHost *host, uint64_t byteCount, uint64_t *resourceId) {
    SeamsTestHostState *state = seamsTestStateOf(host);
    if (!graphics_layer_metal4_device_builds_ray_structures(state.device) || !seamsTestTakeMemory(state, byteCount)) return 0;
    id<MTLAccelerationStructure> structure = [state.device newAccelerationStructureWithSize:byteCount];
    if (!structure) return 0;
    if (!state.rayStructures) state.rayStructures = [NSMutableArray new];
    [state.rayStructures addObject:structure];
    [state.residencySet addAllocation:structure];
    [state.residencySet commit];
    *resourceId = structure.gpuResourceID._impl;
    return state.rayStructures.count;
}

id<MTLAccelerationStructure> seamsTestRayStructure(void *context, uint64_t handle) {
    SeamsTestHostState *state = (__bridge SeamsTestHostState *)context;
    return handle == 0 || handle > state.rayStructures.count ? nil : state.rayStructures[handle - 1];
}

SeamsRayTriangles *seamsTestRayTriangles(SeamsTestHostState *state) {
    if (!state.rayTriangles) state.rayTriangles = [[SeamsRayTriangles alloc] initWithDevice:state.device];
    return state.rayTriangles;
}
