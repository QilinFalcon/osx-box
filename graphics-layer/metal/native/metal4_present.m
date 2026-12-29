#import "metal4_present.h"
#import "metal4_list_words.h"

SeamsPlaceOfThePicture graphics_layer_metal4_place_of_the_picture(uint32_t pictureWidth, uint32_t pictureHeight, uint32_t drawableWidth,
                                                         uint32_t drawableHeight) {
    uint64_t width = drawableWidth, height = drawableHeight;
    uint64_t asWideAsThePictureAtThisHeight = (uint64_t)drawableHeight * pictureWidth / pictureHeight;
    uint64_t asHighAsThePictureAtThisWidth = (uint64_t)drawableWidth * pictureHeight / pictureWidth;
    if (asWideAsThePictureAtThisHeight < width) width = MAX(asWideAsThePictureAtThisHeight, 1);
    else if (asHighAsThePictureAtThisWidth < height) height = MAX(asHighAsThePictureAtThisWidth, 1);
    return (SeamsPlaceOfThePicture){(uint32_t)((drawableWidth - width) / 2), (uint32_t)((drawableHeight - height) / 2), (uint32_t)width,
                                    (uint32_t)height};
}

// Only a layer of the wide range has drawables of this format (library_window.m).
static SeamsColours coloursInto(MTLPixelFormat target, bool arePQ) {
    return target == MTLPixelFormatBGR10A2Unorm && !arePQ ? GRAPHICS_LAYER_COLOURS_FROM_SRGB_TO_PQ : GRAPHICS_LAYER_COLOURS_AS_THEY_ARE;
}

enum { TABLE_OF_THE_INTERFACE = GRAPHICS_LAYER_OVERLAY_MOST_PICTURES };

@implementation SeamsPresenter {
    id<MTLDevice> _device;
    NSArray<id<MTL4ArgumentTable>> *_stageTables;
    // By the target's format, and for a picture by what becomes of its colours too.
    NSMutableDictionary<NSNumber *, id<MTLRenderPipelineState>> *_pictures, *_overlays;
    // The fragment tables of the pictures laid over a frame, one each, and that of the interface.
    NSArray<id<MTL4ArgumentTable>> *_overlayTables;
}

- (nullable instancetype)initWithDevice:(id<MTLDevice>)device {
    if (!(self = [super init])) return nil;
    _device = device;
    _pictures = [NSMutableDictionary new];
    _overlays = [NSMutableDictionary new];
    NSMutableArray<id<MTL4ArgumentTable>> *overlayTables = [NSMutableArray new];
    for (NSUInteger picture = 0; picture <= TABLE_OF_THE_INTERFACE; picture++) {
        MTL4ArgumentTableDescriptor *descriptor = [MTL4ArgumentTableDescriptor new];
        descriptor.maxTextureBindCount = GRAPHICS_LAYER_PICTURE_PROGRAM_TEXTURE_BINDING_COUNT;
        id<MTL4ArgumentTable> table = [device newArgumentTableWithDescriptor:descriptor error:nil];
        if (!table) return nil;
        [overlayTables addObject:table];
    }
    _overlayTables = overlayTables;
    NSMutableArray<id<MTL4ArgumentTable>> *stageTables = [NSMutableArray new];
    for (NSUInteger stage = 0; stage < GRAPHICS_LAYER_RENDER_STAGE_COUNT; stage++) {
        MTL4ArgumentTableDescriptor *descriptor = [MTL4ArgumentTableDescriptor new];
        descriptor.maxTextureBindCount = GRAPHICS_LAYER_PICTURE_PROGRAM_TEXTURE_BINDING_COUNT;
        id<MTL4ArgumentTable> table = [device newArgumentTableWithDescriptor:descriptor error:nil];
        if (!table) return nil;
        [stageTables addObject:table];
    }
    _stageTables = stageTables;
    return self;
}

- (nullable id<MTLRenderPipelineState>)pipelineForTargetsOf:(MTLPixelFormat)format colours:(SeamsColours)colours {
    NSNumber *key = @(format << 1 | colours);
    id<MTLRenderPipelineState> pipeline = _pictures[key];
    if (!pipeline) {
        pipeline = graphics_layer_metal4_make_picture_pipeline(_device, format, colours);
        // One that was not made is asked for again with the next frame: it is asked for once a
        // frame at most.
        if (pipeline) _pictures[key] = pipeline;
    }
    return pipeline;
}

- (nullable id<MTLRenderPipelineState>)overlayPipelineForTargetsOf:(MTLPixelFormat)format {
    id<MTLRenderPipelineState> pipeline = _overlays[@(format)];
    if (!pipeline) {
        pipeline = graphics_layer_metal4_make_overlay_pipeline(_device, format, coloursInto(format, false));
        if (pipeline) _overlays[@(format)] = pipeline;
    }
    return pipeline;
}

- (id<MTL4ArgumentTable>)tableOfOverlayPicture:(NSUInteger)picture {
    return _overlayTables[picture];
}

- (id<MTL4ArgumentTable>)tableOfStage:(NSUInteger)stage {
    return _stageTables[stage];
}

@end

// The frame's things by the handles of a present list; anything else it does not know.
typedef struct ThingsOfTheFrame {
    __unsafe_unretained id<MTLTexture> picture;
    __unsafe_unretained id<MTLTexture> target;
    __unsafe_unretained id<MTLRenderPipelineState> pipeline;
    // What is laid over the picture at the end of the pass: nothing without a presenter.
    __unsafe_unretained SeamsPresenter *presenter;
    __unsafe_unretained id<MTLTexture> interface;
    SeamsOverlayPicture overlayPictures[GRAPHICS_LAYER_OVERLAY_MOST_PICTURES];
    NSUInteger overlayPictureCount;
} ThingsOfTheFrame;

static id<MTLTexture> _Nullable textureOfTheFrame(void *context, uint64_t handle) {
    const ThingsOfTheFrame *things = context;
    return handle == GRAPHICS_LAYER_PRESENT_PICTURE ? things->picture : handle == GRAPHICS_LAYER_PRESENT_DRAWABLE ? things->target : nil;
}

static id<MTLRenderPipelineState> _Nullable pipelineOfTheFrame(void *context, uint64_t handle) {
    const ThingsOfTheFrame *things = context;
    return handle == GRAPHICS_LAYER_PRESENT_PIPELINE ? things->pipeline : nil;
}

// The list of a frame sets no depth-stencil state: it has no depth target.
static id<MTLDepthStencilState> noDepthStencilState(void *context, uint64_t handle) {
    (void)context;
    (void)handle;
    return nil;
}

static void passOpened(void *context, id<MTL4RenderCommandEncoder> encoder) {
    const ThingsOfTheFrame *things = context;
    SeamsPlaceOfThePicture place = graphics_layer_metal4_place_of_the_picture((uint32_t)things->picture.width, (uint32_t)things->picture.height,
                                                                     (uint32_t)things->target.width, (uint32_t)things->target.height);
    [encoder setViewport:(MTLViewport){place.x, place.y, place.width, place.height, 0, 1}];
    // The pipeline's triangle reaches beyond its viewport.
    [encoder setScissorRect:(MTLScissorRect){place.x, place.y, place.width, place.height}];
}

static void layOver(const ThingsOfTheFrame *things, id<MTL4RenderCommandEncoder> encoder, id<MTLTexture> texture, NSUInteger tableIndex) {
    id<MTL4ArgumentTable> table = [things->presenter tableOfOverlayPicture:tableIndex];
    [table setTexture:texture.gpuResourceID atIndex:0];
    [encoder setArgumentTable:table atStages:MTLRenderStageFragment];
    [encoder drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
}

// Lays the interface over the picture, in whose place the viewport still is, and the frame's
// overlay pictures over the target, each a triangle clipped to its place.
static void passEnds(void *context, id<MTL4RenderCommandEncoder> encoder) {
    const ThingsOfTheFrame *things = context;
    if (!things->interface && !things->overlayPictureCount) return;
    id<MTLRenderPipelineState> pipeline = [things->presenter overlayPipelineForTargetsOf:things->target.pixelFormat];
    if (!pipeline) return;
    [encoder setRenderPipelineState:pipeline];
    if (things->interface) layOver(things, encoder, things->interface, TABLE_OF_THE_INTERFACE);
    NSUInteger targetWidth = things->target.width, targetHeight = things->target.height;
    for (NSUInteger index = 0; index < things->overlayPictureCount; index++) {
        const SeamsOverlayPicture *picture = &things->overlayPictures[index];
        if (picture->x >= targetWidth || picture->y >= targetHeight) continue;
        NSUInteger width = picture->texture.width, height = picture->texture.height;
        NSUInteger seenWidth = MIN(width, targetWidth - picture->x), seenHeight = MIN(height, targetHeight - picture->y);
        [encoder setViewport:(MTLViewport){picture->x, picture->y, width, height, 0, 1}];
        [encoder setScissorRect:(MTLScissorRect){picture->x, picture->y, seenWidth, seenHeight}];
        layOver(things, encoder, picture->texture, index);
    }
}

static SeamsPassHost passHostOf(ThingsOfTheFrame *things) {
    return (SeamsPassHost){
        .context = things,
        .texture = textureOfTheFrame,
        .renderPipeline = pipelineOfTheFrame,
        .depthStencilState = noDepthStencilState,
        .device = things->target.device,
        .stageTableTextureBindingCount = {[GRAPHICS_LAYER_RENDER_STAGE_FRAGMENT] = GRAPHICS_LAYER_PICTURE_PROGRAM_TEXTURE_BINDING_COUNT},
        .passOpened = passOpened,
        .passEnds = passEnds,
    };
}

// Whether the list is sound and its pass draws into the target of `things` and nothing else;
// `checked` is then the list for the encoder.
static bool isAPresentList(const uint64_t *words, size_t wordCount, ThingsOfTheFrame *things, SeamsCheckedPassList *checked) {
    const SeamsPassHost passHost = passHostOf(things);
    if (graphics_layer_metal4_check_pass_list(words, wordCount, 0, &passHost, checked) != GRAPHICS_LAYER_LIST_OK) return false;
    MTL4RenderPassDescriptor *descriptor = graphics_layer_metal4_descriptor_of_pass_list(checked, &passHost);
    if (descriptor.colorAttachments[0].texture != things->target || descriptor.depthAttachment.texture ||
        descriptor.stencilAttachment.texture)
        return false;
    for (NSUInteger slot = 1; slot < GRAPHICS_LAYER_MOST_COLOUR_TARGETS; slot++) {
        if (descriptor.colorAttachments[slot].texture) return false;
    }
    return true;
}

// Encodes the list `isAPresentList` checked for these things, or for others of the same
// formats and sizes. It has no upload bytes.
static void encode(SeamsPresenter *presenter, const SeamsCheckedPassList *checked, ThingsOfTheFrame *things,
                   id<MTL4CommandBuffer> commandBuffer) {
    const SeamsPassHost passHost = passHostOf(things);
    id<MTL4ArgumentTable> const tables[GRAPHICS_LAYER_RENDER_STAGE_COUNT] = {[presenter tableOfStage:0], [presenter tableOfStage:1],
                                                                    [presenter tableOfStage:2], [presenter tableOfStage:3]};
    size_t skippedDrawCount;
    graphics_layer_metal4_encode_pass_list(commandBuffer, tables, checked, 0, &passHost, &skippedDrawCount);
}

bool graphics_layer_metal4_draw_picture(SeamsPresenter *presenter, id<MTL4CommandBuffer> commandBuffer, const uint64_t *words, size_t wordCount,
                               id<MTLTexture> picture, SeamsColours colours, id<MTLTexture> target) {
    ThingsOfTheFrame things = {.picture = picture, .target = target, .pipeline = [presenter pipelineForTargetsOf:target.pixelFormat colours:colours]};
    SeamsCheckedPassList checked;
    if (!things.pipeline || !isAPresentList(words, wordCount, &things, &checked)) return false;
    encode(presenter, &checked, &things, commandBuffer);
    return true;
}

static void count(_Atomic(uint64_t) *results, int word) { atomic_fetch_add_explicit(&results[word], 1, memory_order_relaxed); }

uint64_t graphics_layer_metal4_show_frame(SeamsPresenter *presenter, SeamsQueue *queue, const SeamsFrameToShow *frame, const uint64_t *words,
                                 size_t wordCount, _Atomic(uint64_t) *results) {
    SeamsPicturesOfAFrame *pictures = [frame->screen picturesFor:frame->layer];
    const MTLPixelFormat format = pictures.picture.pixelFormat;
    ThingsOfTheFrame things = {
        .picture = frame->picture,
        .target = pictures.picture,
        .presenter = presenter,
        .interface = frame->interface,
        .pipeline = pictures ? [presenter pipelineForTargetsOf:format colours:coloursInto(format, frame->pictureIsPQ)] : nil,
    };
    SeamsCheckedPassList checked;
    int whyNot = !pictures                                             ? GRAPHICS_LAYER_PRESENT_NO_DRAWABLE
                 : !things.pipeline                                   ? GRAPHICS_LAYER_PRESENT_NO_PIPELINE
                 : !isAPresentList(words, wordCount, &things, &checked) ? GRAPHICS_LAYER_PRESENT_LIST_REFUSED
                                                                      : -1;
    SeamsOpenCommandBuffer *open = whyNot < 0 ? [queue openCommandBuffer] : nil;
    if (whyNot < 0 && !open) whyNot = GRAPHICS_LAYER_PRESENT_NO_COMMAND_BUFFER;
    if (whyNot >= 0) {
        if (pictures) [frame->screen giveBack:pictures];
        count(results, whyNot);
        return 0;
    }
    if (frame->overlay) {
        things.overlayPictureCount = [frame->overlay pictures:things.overlayPictures
                                          forADrawableOfWidth:(uint32_t)pictures.picture.width
                                                       height:(uint32_t)pictures.picture.height];
    }
    // The interpolator takes the picture into its history whether or not the made frame is shown.
    id<MTLTexture> made = frame->framesBetween
                              ? graphics_layer_metal4_encode_the_frame_between(frame->framesBetween, open.commandBuffer, frame->picture,
                                                                      &results[GRAPHICS_LAYER_PRESENT_WORDS_OF_THE_FRAMES_BETWEEN])
                              : nil;
    if (made) {
        ThingsOfTheFrame thingsOfTheMade = things;
        thingsOfTheMade.picture = made;
        thingsOfTheMade.target = pictures.made;
        encode(presenter, &checked, &thingsOfTheMade, open.commandBuffer);
    }
    // For looking at made frames alone: the made frame in the picture's place too.
    static int onlyMade = -1;
    if (onlyMade < 0) onlyMade = getenv("GRAPHICS_LAYER_ONLY_MADE_FRAMES") != NULL;
    if (made && onlyMade) things.picture = made;
    encode(presenter, &checked, &things, open.commandBuffer);
    open.shows = true;
    uint64_t commit = [queue commit:open];
    [frame->screen show:pictures
         withAMadeFrame:made != nil
                     on:frame->layer
                 behind:commit
                  shown:&results[GRAPHICS_LAYER_PRESENT_BETWEEN_SHOWN]
               notShown:&results[GRAPHICS_LAYER_PRESENT_BETWEEN_NOT_SHOWN]
             noDrawable:&results[GRAPHICS_LAYER_PRESENT_NO_DRAWABLE]];
    [frame->overlay aFrameIsShownAt:CACurrentMediaTime() withAMadeFrame:made != nil said:frame->said];
    count(results, GRAPHICS_LAYER_PRESENT_SHOWN);
    return commit;
}
