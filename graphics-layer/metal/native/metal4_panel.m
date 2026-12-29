#import "metal4_panel.h"
#import <AppKit/AppKit.h>

// In points.
static const CGFloat WIDTH = 224, PADDING = 14, HEAD_HEIGHT = 40, GRAPH_HEIGHT = 34, ROW_HEIGHT = 18, GAP = 10;
static const CGFloat BAR_HEIGHT = 4;
enum { ROW_COUNT = 6 };

static NSColor *white(CGFloat alpha) { return [NSColor colorWithSRGBRed:1 green:1 blue:1 alpha:alpha]; }
static NSColor *accent(void) { return [NSColor colorWithSRGBRed:1.0 green:0.55 blue:0.78 alpha:1]; }

static CGFloat heightOf(const SeamsFigures *figures) {
    CGFloat shaders = figures->pipelinesAsked ? GAP + ROW_HEIGHT + BAR_HEIGHT + 2 : 0;
    return 2 * PADDING + HEAD_HEIGHT + GRAPH_HEIGHT + GAP + ROW_COUNT * ROW_HEIGHT + shaders;
}

SeamsPanelSize graphics_layer_metal4_panel_size(const SeamsFigures *figures, double scale) {
    return (SeamsPanelSize){(uint32_t)ceil(WIDTH * scale), (uint32_t)ceil(heightOf(figures) * scale)};
}

static NSAttributedString *text(NSString *string, CGFloat size, NSFontWeight weight, NSColor *colour) {
    // Digits of one width: a figure that changes does not move the others.
    NSFont *font = [NSFont monospacedDigitSystemFontOfSize:size weight:weight];
    return [[NSAttributedString alloc] initWithString:string attributes:@{NSFontAttributeName : font, NSForegroundColorAttributeName : colour}];
}

// The baselines of texts of any size lie at `baseline`, measured from the bottom.
static CGFloat drawFromTheLeft(NSAttributedString *text, CGFloat x, CGFloat baseline) {
    [text drawWithRect:NSMakeRect(x, baseline, WIDTH, 0) options:0 context:nil];
    return x + text.size.width;
}

static void drawToTheRight(NSAttributedString *text, CGFloat baseline) {
    drawFromTheLeft(text, WIDTH - PADDING - text.size.width, baseline);
}

static NSString *shortened(uint64_t count) {
    if (count >= 1000000) return [NSString stringWithFormat:@"%.2f M", count / 1e6];
    if (count >= 10000) return [NSString stringWithFormat:@"%.0f k", count / 1e3];
    return [NSString stringWithFormat:@"%llu", count];
}

static void drawTheHead(const SeamsFigures *figures, CGFloat top) {
    CGFloat baseline = top - 28;
    CGFloat x = drawFromTheLeft(text([NSString stringWithFormat:@"%.0f", figures->framesASecond], 34, NSFontWeightSemibold, white(1)),
                                PADDING - 1, baseline);
    drawFromTheLeft(text(@"FPS", 11, NSFontWeightMedium, white(0.55)), x + 5, baseline);
    if (figures->madeFramesASecond < 0.5) return;
    drawToTheRight(text([NSString stringWithFormat:@"+%.0f", figures->madeFramesASecond], 17, NSFontWeightSemibold, accent()), baseline + 11);
    drawToTheRight(text(@"generated", 10, NSFontWeightMedium, white(0.55)), baseline);
}

static void drawTheFrameTimes(const SeamsFigures *figures, CGFloat bottom) {
    uint32_t count = figures->frameTimeCount;
    if (count < 2) return;
    float longest = 0;
    for (uint32_t frame = 0; frame < count; frame++) longest = fmaxf(longest, figures->frameTimes[frame]);
    // The top is a round figure that changes seldom.
    float top = 1000.0f / 30;
    while (top < longest) top *= 2;
    CGFloat step = (WIDTH - 2 * PADDING) / (GRAPHICS_LAYER_PANEL_FRAME_TIMES - 1);
    CGFloat first = WIDTH - PADDING - step * (count - 1);
    NSBezierPath *line = [NSBezierPath bezierPath];
    for (uint32_t frame = 0; frame < count; frame++) {
        NSPoint point = NSMakePoint(first + step * frame, bottom + 1 + (GRAPH_HEIGHT - 14) * figures->frameTimes[frame] / top);
        if (frame) [line lineToPoint:point];
        else [line moveToPoint:point];
    }
    NSBezierPath *ground = [line copy];
    [ground lineToPoint:NSMakePoint(WIDTH - PADDING, bottom)];
    [ground lineToPoint:NSMakePoint(first, bottom)];
    [ground closePath];
    NSGradient *gradient = [[NSGradient alloc] initWithStartingColor:[accent() colorWithAlphaComponent:0.02]
                                                         endingColor:[accent() colorWithAlphaComponent:0.35]];
    [gradient drawInBezierPath:ground angle:90];
    [accent() setStroke];
    line.lineWidth = 1.25;
    line.lineJoinStyle = NSLineJoinStyleRound;
    [line stroke];
    drawFromTheLeft(text(@"Frame time", 10, NSFontWeightMedium, white(0.55)), PADDING, bottom + GRAPH_HEIGHT - 9);
    drawToTheRight(text([NSString stringWithFormat:@"%.1f ms", figures->frameTimes[count - 1]], 10, NSFontWeightMedium, white(0.85)),
                   bottom + GRAPH_HEIGHT - 9);
}

static void drawARow(NSString *name, NSString *figure, CGFloat baseline) {
    drawFromTheLeft(text(name, 11.5, NSFontWeightRegular, white(0.6)), PADDING, baseline);
    drawToTheRight(text(figure, 11.5, NSFontWeightMedium, white(0.95)), baseline);
}

static void drawTheShaders(const SeamsFigures *figures, CGFloat bottom) {
    drawFromTheLeft(text(@"Compiling shaders", 11.5, NSFontWeightRegular, white(0.6)), PADDING, bottom + BAR_HEIGHT + 7);
    drawToTheRight(text([NSString stringWithFormat:@"%llu / %llu", figures->pipelinesMade, figures->pipelinesAsked], 11.5,
                        NSFontWeightMedium, white(0.95)),
                   bottom + BAR_HEIGHT + 7);
    NSRect bar = NSMakeRect(PADDING, bottom, WIDTH - 2 * PADDING, BAR_HEIGHT);
    [white(0.15) setFill];
    [[NSBezierPath bezierPathWithRoundedRect:bar xRadius:BAR_HEIGHT / 2 yRadius:BAR_HEIGHT / 2] fill];
    bar.size.width = fmax(BAR_HEIGHT, bar.size.width * figures->pipelinesMade / figures->pipelinesAsked);
    [accent() setFill];
    [[NSBezierPath bezierPathWithRoundedRect:bar xRadius:BAR_HEIGHT / 2 yRadius:BAR_HEIGHT / 2] fill];
}

static void drawThePanel(const SeamsFigures *figures) {
    CGFloat height = heightOf(figures);
    [[NSColor colorWithSRGBRed:0.07 green:0.07 blue:0.10 alpha:0.80] setFill];
    [[NSBezierPath bezierPathWithRoundedRect:NSMakeRect(0, 0, WIDTH, height) xRadius:14 yRadius:14] fill];
    [white(0.10) setStroke];
    [[NSBezierPath bezierPathWithRoundedRect:NSMakeRect(0.5, 0.5, WIDTH - 1, height - 1) xRadius:13.5 yRadius:13.5] stroke];

    drawTheHead(figures, height - PADDING);
    CGFloat bottom = height - PADDING - HEAD_HEIGHT - GRAPH_HEIGHT;
    drawTheFrameTimes(figures, bottom);
    NSString *const rows[ROW_COUNT][2] = {
        {@"GPU", [NSString stringWithFormat:@"%.1f ms  ·  %.0f%%", figures->gpuMillisecondsAFrame, figures->gpuBusy * 100]},
        {@"CPU", [NSString stringWithFormat:@"%.1f cores", figures->cpuCores]},
        {@"Draws", shortened(figures->draws)},
        {@"Triangles", shortened(figures->triangles)},
        {@"Passes", [NSString stringWithFormat:@"%llu  ·  %llu compute", figures->renderPasses, figures->computePasses]},
        {@"Memory", [NSString stringWithFormat:@"%.1f GB", figures->memoryGigabytes]},
    };
    bottom -= GAP;
    for (int row = 0; row < ROW_COUNT; row++) drawARow(rows[row][0], rows[row][1], bottom - ROW_HEIGHT * (row + 1) + 5);
    if (figures->pipelinesAsked) drawTheShaders(figures, PADDING);
}

void graphics_layer_metal4_draw_panel(uint8_t *texels, SeamsPanelSize size, const SeamsFigures *figures, double scale) {
    memset(texels, 0, (size_t)size.width * size.height * 4);
    CGColorSpaceRef colours = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGContextRef context = CGBitmapContextCreate(texels, size.width, size.height, 8, (size_t)size.width * 4, colours,
                                                 (uint32_t)kCGImageAlphaPremultipliedFirst | (uint32_t)kCGBitmapByteOrder32Little);
    CGColorSpaceRelease(colours);
    if (!context) return;
    @autoreleasepool {
        CGContextScaleCTM(context, scale, scale);
        [NSGraphicsContext saveGraphicsState];
        NSGraphicsContext.currentContext = [NSGraphicsContext graphicsContextWithCGContext:context flipped:NO];
        drawThePanel(figures);
        [NSGraphicsContext restoreGraphicsState];
    }
    CGContextRelease(context);
}
