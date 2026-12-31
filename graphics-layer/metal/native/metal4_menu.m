#import "metal4_menu.h"
#import <AppKit/AppKit.h>

// In points.
static const CGFloat WIDTH = 440, PADDING = 18, TITLE_HEIGHT = 34, ROW_HEIGHT = 26, HEADING_HEIGHT = 30, KEYS_HEIGHT = 30;

static NSColor *white(CGFloat alpha) { return [NSColor colorWithSRGBRed:1 green:1 blue:1 alpha:alpha]; }
static NSColor *accent(void) { return [NSColor colorWithSRGBRed:1.0 green:0.55 blue:0.78 alpha:1]; }

static NSAttributedString *text(NSString *string, CGFloat size, NSFontWeight weight, NSColor *colour) {
    NSFont *font = [NSFont monospacedDigitSystemFontOfSize:size weight:weight];
    return [[NSAttributedString alloc] initWithString:string attributes:@{NSFontAttributeName : font, NSForegroundColorAttributeName : colour}];
}

static bool isAHeading(NSString *line) { return [line hasPrefix:@"#"]; }

// The lines between the title and the keys.
static NSArray<NSString *> *linesBetween(NSArray<NSString *> *lines) {
    return lines.count > 2 ? [lines subarrayWithRange:NSMakeRange(1, lines.count - 2)] : @[];
}

static CGFloat heightOf(NSArray<NSString *> *lines) {
    CGFloat height = 2 * PADDING + TITLE_HEIGHT + KEYS_HEIGHT;
    for (NSString *line in linesBetween(lines)) height += isAHeading(line) ? HEADING_HEIGHT : ROW_HEIGHT;
    return height;
}

SeamsPanelSize graphics_layer_metal4_menu_size(NSString *text, double scale) {
    return (SeamsPanelSize){(uint32_t)ceil(WIDTH * scale), (uint32_t)ceil(heightOf([text componentsSeparatedByString:@"\n"]) * scale)};
}

static void drawFromTheLeft(NSAttributedString *text, CGFloat x, CGFloat baseline) {
    [text drawWithRect:NSMakeRect(x, baseline, WIDTH, 0) options:0 context:nil];
}

static void drawToTheRight(NSAttributedString *text, CGFloat baseline) {
    drawFromTheLeft(text, WIDTH - PADDING - text.size.width, baseline);
}

static void drawTheMenu(NSArray<NSString *> *lines, uint32_t selected) {
    CGFloat height = heightOf(lines);
    [[NSColor colorWithSRGBRed:0.07 green:0.07 blue:0.10 alpha:0.92] setFill];
    [[NSBezierPath bezierPathWithRoundedRect:NSMakeRect(0, 0, WIDTH, height) xRadius:16 yRadius:16] fill];
    [white(0.12) setStroke];
    [[NSBezierPath bezierPathWithRoundedRect:NSMakeRect(0.5, 0.5, WIDTH - 1, height - 1) xRadius:15.5 yRadius:15.5] stroke];

    CGFloat top = height - PADDING;
    drawFromTheLeft(text(lines.firstObject ?: @"", 17, NSFontWeightSemibold, white(1)), PADDING, top - 22);
    top -= TITLE_HEIGHT;
    uint32_t row = 0;
    for (NSString *line in linesBetween(lines)) {
        if (isAHeading(line)) {
            NSString *heading = [[line substringFromIndex:1] uppercaseString];
            drawFromTheLeft(text(heading, 10.5, NSFontWeightSemibold, white(0.45)), PADDING, top - HEADING_HEIGHT + 8);
            top -= HEADING_HEIGHT;
            continue;
        }
        NSArray<NSString *> *parts = [line componentsSeparatedByString:@"\t"];
        bool isSelected = row == selected;
        if (isSelected) {
            [white(0.10) setFill];
            [[NSBezierPath bezierPathWithRoundedRect:NSMakeRect(PADDING - 8, top - ROW_HEIGHT + 2, WIDTH - 2 * PADDING + 16, ROW_HEIGHT - 2) xRadius:7 yRadius:7] fill];
        }
        CGFloat baseline = top - ROW_HEIGHT + 9;
        drawFromTheLeft(text(parts[0], 13, isSelected ? NSFontWeightSemibold : NSFontWeightRegular, white(isSelected ? 1 : 0.80)), PADDING, baseline);
        if (parts.count > 1) {
            NSString *value = isSelected ? [NSString stringWithFormat:@"‹  %@  ›", parts[1]] : parts[1];
            drawToTheRight(text(value, 13, NSFontWeightMedium, isSelected ? accent() : white(0.80)), baseline);
        }
        top -= ROW_HEIGHT;
        row += 1;
    }
    if (lines.count > 1) drawFromTheLeft(text(lines.lastObject, 11, NSFontWeightRegular, white(0.50)), PADDING, PADDING + 2);
}

void graphics_layer_metal4_draw_menu(uint8_t *texels, SeamsPanelSize size, NSString *text, uint32_t selected, double scale) {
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
        drawTheMenu([text componentsSeparatedByString:@"\n"], selected);
        [NSGraphicsContext restoreGraphicsState];
    }
    CGContextRelease(context);
}
