#import "metal4_memory_tally.h"
#import "metal4_tile_heaps.h"

bool seamsSparsePageSizeOf(uint32_t pageKibibyteCount, MTLSparsePageSize *pageSize) {
    switch (pageKibibyteCount) {
    case 16:
        *pageSize = MTLSparsePageSize16;
        return true;
    case 64:
        *pageSize = MTLSparsePageSize64;
        return true;
    case 256:
        *pageSize = MTLSparsePageSize256;
        return true;
    default:
        return false;
    }
}

SeamsTileMeasures seamsTileMeasuresOf(id<MTLDevice> device, uint32_t pageKibibyteCount) {
    MTLSparsePageSize pageSize;
    if (!seamsSparsePageSizeOf(pageKibibyteCount, &pageSize)) return (SeamsTileMeasures){device.supportsPlacementSparse, 0};
    return (SeamsTileMeasures){device.supportsPlacementSparse, [device sparseTileSizeInBytesForSparsePageSize:pageSize]};
}

id<MTLHeap> seamsMakeTileHeap(id<MTLDevice> device, uint32_t tileCount, uint32_t pageKibibyteCount) {
    SeamsTileMeasures measures = seamsTileMeasuresOf(device, pageKibibyteCount);
    MTLSparsePageSize pageSize;
    if (!measures.givesPagesOfAHeap || measures.tileByteCount == 0 || tileCount == 0) return nil;
    seamsSparsePageSizeOf(pageKibibyteCount, &pageSize);
    MTLHeapDescriptor *descriptor = [MTLHeapDescriptor new];
    descriptor.type = MTLHeapTypePlacement;
    descriptor.storageMode = MTLStorageModePrivate;
    descriptor.maxCompatiblePlacementSparsePageSize = pageSize;
    descriptor.size = (NSUInteger)tileCount * measures.tileByteCount;
    id<MTLHeap> heap = [device newHeapWithDescriptor:descriptor];
    seamsMemoryNote(SeamsMemoryTileHeaps, heap, device, heap.size);
    return heap;
}
