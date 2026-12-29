//! The game's tile as an app's icon of this Mac: with round corners and air around it.
use objc2::rc::autoreleasepool;
use objc2::{AllocAnyThread, runtime::AnyObject};
use objc2_app_kit::{NSBezierPath, NSBitmapImageFileType, NSBitmapImageRep, NSCompositingOperation, NSDeviceRGBColorSpace, NSGraphicsContext, NSImage};
use objc2_foundation::{NSDictionary, NSPoint, NSRect, NSSize, NSString};
use splash_screen::picture;
use std::path::{Path, PathBuf};

/// The largest tile of a console's game, by the name its settings give it.
const TILE: &str = "xbs_logo_480.png";

// Apple's grid for icons: a square of 824 in 1024, with corners of 185.
const SIDE: f64 = 1024.0;
const SQUARE: f64 = 824.0;
const CORNER: f64 = 185.0;

/// Draws the icon into `folder`. A game without a tile has none.
pub fn make(game: &Path, folder: &Path) -> Option<PathBuf> {
    let file = folder.join("icon.png");
    let bytes = autoreleasepool(|_| drawn(&*picture(&game.join(TILE))?))?;
    std::fs::write(&file, bytes).ok()?;
    Some(file)
}

fn drawn(tile: &NSImage) -> Option<Vec<u8>> {
    // SAFETY: no planes are given, so AppKit makes the room; four samples of eight bits.
    let picture = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(), std::ptr::null_mut(), SIDE as isize, SIDE as isize, 8, 4, true, false, NSDeviceRGBColorSpace, 0, 0,
        )
    }?;
    let context = NSGraphicsContext::graphicsContextWithBitmapImageRep(&picture)?;
    NSGraphicsContext::saveGraphicsState_class();
    NSGraphicsContext::setCurrentContext(Some(&context));
    let edge = (SIDE - SQUARE) / 2.0;
    let square = NSRect::new(NSPoint::new(edge, edge), NSSize::new(SQUARE, SQUARE));
    NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(square, CORNER, CORNER).addClip();
    tile.drawInRect_fromRect_operation_fraction(square, NSRect::ZERO, NSCompositingOperation::SourceOver, 1.0);
    context.flushGraphics();
    NSGraphicsContext::restoreGraphicsState_class();
    // SAFETY: no properties are given.
    let png = unsafe { picture.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::<NSString, AnyObject>::new()) };
    png.map(|png| png.to_vec())
}
