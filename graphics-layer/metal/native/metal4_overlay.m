#import "metal4_overlay.h"
#import "metal4_menu.h"
#import "metal4_panel.h"
#include <fcntl.h>
#include <stdatomic.h>
#include <mach/mach.h>
#include <sys/mman.h>
#include <sys/resource.h>
#include <unistd.h>

enum { HEADER_BYTE_COUNT = 4096, SLOT_WIDTH = 3840, SLOT_HEIGHT = 2160, SLOT_COUNT = 2 };
static const size_t slotByteCount = (size_t)SLOT_WIDTH * SLOT_HEIGHT * 4;

typedef struct SharedPicture {
    _Atomic uint32_t magic, sequence, x, y, width, height, drawableWidth, drawableHeight, slot;
} SharedPicture;

// The user's process, all its threads.
static double processorSeconds(void) {
    struct rusage used;
    getrusage(RUSAGE_SELF, &used);
    return used.ru_utime.tv_sec + used.ru_stime.tv_sec + (used.ru_utime.tv_usec + used.ru_stime.tv_usec) / 1e6;
}

static double memoryGigabytes(void) {
    task_vm_info_data_t info;
    mach_msg_type_number_t count = TASK_VM_INFO_COUNT;
    if (task_info(mach_task_self(), TASK_VM_INFO, (task_info_t)&info, &count) != KERN_SUCCESS) return 0;
    return info.phys_footprint / 1e9;
}

@implementation SeamsOverlay {
    id<MTLDevice> _device;
    SeamsQueue *_queue;
    SharedPicture *_shared;
    id<MTLTexture> _picture;
    uint32_t _sequenceRead, _x, _y;
    id<MTLTexture> _panel;
    double _scale;
    // Counted since the panel was asked for last.
    double _countedSince, _gpuSecondsThen, _processorSecondsThen;
    uint32_t _framesSince, _madeFramesSince;
    double _lastFrame;
    float _frameTimes[GRAPHICS_LAYER_PANEL_FRAME_TIMES];
    uint32_t _frameTimeCount;
    dispatch_queue_t _drawing;
    // Drawn and not in a texture yet. Under `self`.
    NSData *_drawn;
    SeamsPanelSize _drawnSize;
    // The menu as it was asked for last, and what was drawn of it and is in no texture yet. Under `self`.
    NSString *_menuText;
    uint32_t _menuSelected;
    uint64_t _menuAsked;
    NSData *_menuDrawn;
    SeamsPanelSize _menuDrawnSize;
    bool _menuIsGone;
    id<MTLTexture> _menu;
    double _menuScale;
}

- (instancetype)initWithDevice:(id<MTLDevice>)device
                         queue:(SeamsQueue *)queue
          pathOfThePictureFile:(nullable const char *)pathOfThePictureFile
                withThePanel:(bool)withThePanel {
    if (!(self = [super init])) return nil;
    _device = device;
    _queue = queue;
    _panelIsShown = withThePanel;
    _scale = 1;
    _countedSince = -1;
    _drawing = dispatch_queue_create("seams panel", dispatch_queue_attr_make_with_qos_class(DISPATCH_QUEUE_SERIAL, QOS_CLASS_UTILITY, 0));
    if (pathOfThePictureFile) {
        const size_t size = HEADER_BYTE_COUNT + SLOT_COUNT * slotByteCount;
        int file = open(pathOfThePictureFile, O_RDWR | O_CREAT, 0600);
        if (file >= 0 && ftruncate(file, (off_t)size) == 0) {
            void *mapped = mmap(NULL, size, PROT_READ | PROT_WRITE, MAP_SHARED, file, 0);
            if (mapped != MAP_FAILED) {
                memset(mapped, 0, HEADER_BYTE_COUNT);
                _shared = mapped;
            }
        }
        if (file >= 0) close(file);
    }
    return self;
}

// A texture of `width` x `height` texels of BGRA holding `texels`, in place of `before`.
- (nullable id<MTLTexture>)textureOf:(const uint8_t *)texels
                               width:(uint32_t)width
                              height:(uint32_t)height
                           inPlaceOf:(nullable id<MTLTexture>)before {
    if (before) [_queue giveBack:before];
    MTLTextureDescriptor *descriptor = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatBGRA8Unorm
                                                                                          width:width
                                                                                         height:height
                                                                                      mipmapped:NO];
    descriptor.usage = MTLTextureUsageShaderRead;
    descriptor.storageMode = MTLStorageModeShared;
    id<MTLTexture> texture = [_device newTextureWithDescriptor:descriptor];
    [texture replaceRegion:MTLRegionMake2D(0, 0, width, height) mipmapLevel:0 withBytes:texels bytesPerRow:width * 4];
    if (texture) [_queue makeResident:texture];
    return texture;
}

- (void)readThePictureForADrawableOfWidth:(uint32_t)width height:(uint32_t)height {
    atomic_store(&_shared->drawableWidth, width);
    atomic_store(&_shared->drawableHeight, height);
    uint32_t sequence = atomic_load(&_shared->sequence);
    if (sequence == _sequenceRead || (sequence & 1)) return;
    uint32_t pictureWidth = atomic_load(&_shared->width), pictureHeight = atomic_load(&_shared->height);
    uint32_t slot = atomic_load(&_shared->slot);
    bool aPicture = pictureWidth && pictureHeight && pictureWidth <= SLOT_WIDTH && pictureHeight <= SLOT_HEIGHT && slot < SLOT_COUNT;
    id<MTLTexture> read = nil;
    if (aPicture) {
        const uint8_t *texels = (const uint8_t *)_shared + HEADER_BYTE_COUNT + slot * slotByteCount;
        read = [self textureOf:texels width:pictureWidth height:pictureHeight inPlaceOf:nil];
    }
    // The writer went on while the texels were read: the next frame reads again.
    if (atomic_load(&_shared->sequence) != sequence) {
        if (read) [_queue giveBack:read];
        return;
    }
    if (_picture) [_queue giveBack:_picture];
    _picture = read;
    _x = atomic_load(&_shared->x);
    _y = atomic_load(&_shared->y);
    _sequenceRead = sequence;
}

- (void)drawThePanel:(SeamsFigures)figures {
    double scale = _scale;
    dispatch_async(_drawing, ^{
        SeamsPanelSize size = graphics_layer_metal4_panel_size(&figures, scale);
        NSMutableData *texels = [NSMutableData dataWithLength:(NSUInteger)size.width * size.height * 4];
        graphics_layer_metal4_draw_panel(texels.mutableBytes, size, &figures, scale);
        @synchronized(self) {
            self->_drawn = texels;
            self->_drawnSize = size;
        }
    });
}

// One drawn before the panel was hidden may come after it.
- (void)takeThePanelAway {
    @synchronized(self) {
        _drawn = nil;
    }
    if (_panel) [_queue giveBack:_panel];
    _panel = nil;
}

- (void)takeThePanelDrawn {
    @synchronized(self) {
        if (!_drawn) return;
        _panel = [self textureOf:_drawn.bytes width:_drawnSize.width height:_drawnSize.height inPlaceOf:_panel];
        _drawn = nil;
    }
}

// Draws the menu asked for last, for the scale of the drawable shown last. One asked for meanwhile is drawn after it.
- (void)drawTheMenu {
    NSString *text;
    uint32_t selected;
    uint64_t asked;
    @synchronized(self) {
        text = _menuText;
        selected = _menuSelected;
        asked = _menuAsked;
    }
    if (!text) return;
    double scale = _scale;
    dispatch_async(_drawing, ^{
        SeamsPanelSize size = graphics_layer_metal4_menu_size(text, scale);
        NSMutableData *texels = [NSMutableData dataWithLength:(NSUInteger)size.width * size.height * 4];
        graphics_layer_metal4_draw_menu(texels.mutableBytes, size, text, selected, scale);
        @synchronized(self) {
            if (self->_menuAsked != asked) return;
            self->_menuDrawn = texels;
            self->_menuDrawnSize = size;
        }
    });
}

- (void)showTheMenu:(nullable NSString *)text selected:(uint32_t)selected {
    @synchronized(self) {
        _menuText = [text copy];
        _menuSelected = selected;
        _menuAsked += 1;
        _menuDrawn = nil;
        _menuIsGone = text == nil;
    }
    [self drawTheMenu];
}

// The menu's texture as it stands for this frame, drawn again where the drawable's scale changed.
- (nullable id<MTLTexture>)theMenu {
    bool again = false;
    @synchronized(self) {
        if (_menuIsGone) {
            if (_menu) [_queue giveBack:_menu];
            _menu = nil;
            _menuIsGone = false;
        }
        if (_menuDrawn) {
            _menu = [self textureOf:_menuDrawn.bytes width:_menuDrawnSize.width height:_menuDrawnSize.height inPlaceOf:_menu];
            _menuDrawn = nil;
            _menuScale = _scale;
        }
        again = _menuText && _menu && _menuScale != _scale;
        if (again) _menuScale = _scale;
    }
    if (again) [self drawTheMenu];
    return _menu;
}

- (void)keepTheFrameTime:(float)milliseconds {
    if (_frameTimeCount == GRAPHICS_LAYER_PANEL_FRAME_TIMES) {
        memmove(_frameTimes, _frameTimes + 1, sizeof(_frameTimes) - sizeof(_frameTimes[0]));
        _frameTimeCount -= 1;
    }
    _frameTimes[_frameTimeCount++] = milliseconds;
}

- (void)aFrameIsShownAt:(double)seconds withAMadeFrame:(bool)withAMadeFrame said:(SeamsSaidOfAFrame)said {
    if (!self.panelIsShown) {
        // Shown again, it counts from there.
        _countedSince = -1;
        _framesSince = _madeFramesSince = _frameTimeCount = 0;
        return;
    }
    if (_countedSince >= 0) [self keepTheFrameTime:(float)((seconds - _lastFrame) * 1000)];
    _lastFrame = seconds;
    _framesSince += 1;
    _madeFramesSince += withAMadeFrame;
    double span = seconds - _countedSince;
    if (_countedSince >= 0 && span < 0.5) return;
    double gpuSeconds = _queue.gpuSeconds, used = processorSeconds();
    if (_countedSince >= 0) {
        SeamsFigures figures = {
            .framesASecond = _framesSince / span,
            .madeFramesASecond = _madeFramesSince / span,
            .gpuMillisecondsAFrame = (gpuSeconds - _gpuSecondsThen) * 1000 / _framesSince,
            .gpuBusy = fmin(1, (gpuSeconds - _gpuSecondsThen) / span),
            .cpuCores = (used - _processorSecondsThen) / span,
            .memoryGigabytes = memoryGigabytes(),
            .draws = said.draws,
            .triangles = said.triangles,
            .renderPasses = said.renderPasses,
            .computePasses = said.computePasses,
            .pipelinesMade = said.pipelinesMade,
            .pipelinesAsked = said.pipelinesAsked,
            .frameTimeCount = _frameTimeCount,
        };
        memcpy(figures.frameTimes, _frameTimes, sizeof(_frameTimes));
        [self drawThePanel:figures];
    }
    _countedSince = seconds;
    _gpuSecondsThen = gpuSeconds;
    _processorSecondsThen = used;
    _framesSince = _madeFramesSince = 0;
}

- (NSUInteger)pictures:(SeamsOverlayPicture[GRAPHICS_LAYER_OVERLAY_MOST_PICTURES])pictures
    forADrawableOfWidth:(uint32_t)width
                 height:(uint32_t)height {
    NSUInteger count = 0;
    if (_shared) [self readThePictureForADrawableOfWidth:width height:height];
    if (_picture) pictures[count++] = (SeamsOverlayPicture){_picture, _x, _y};
    // As large on a drawable of any size, in halves of a texel a point.
    _scale = fmax(1, round(height / 360.0) / 2);
    if (self.panelIsShown) [self takeThePanelDrawn];
    else [self takeThePanelAway];
    uint32_t margin = (uint32_t)(16 * _scale);
    if (_panel) pictures[count++] = (SeamsOverlayPicture){_panel, margin, margin};
    id<MTLTexture> menu = [self theMenu];
    if (menu && menu.width <= width && menu.height <= height) {
        pictures[count++] = (SeamsOverlayPicture){menu, (uint32_t)(width - menu.width) / 2, (uint32_t)(height - menu.height) / 2};
    }
    return count;
}

@end
