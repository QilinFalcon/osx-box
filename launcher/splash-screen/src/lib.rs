//! The game's splash with a line of words and a bar below it. The launcher shows it in a window
//! of its own while the shaders are converted, the host over the game's while they are built.
#![cfg(target_os = "macos")]
use objc2::rc::Retained;
use objc2::{AllocAnyThread, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSAutoresizingMaskOptions as Follows, NSBorderType, NSBox, NSBoxType, NSColor, NSFont, NSImage, NSImageScaling, NSImageView,
    NSProgressIndicator, NSTextAlignment, NSTextField, NSTitlePosition,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use std::path::Path;

const FOOT_HEIGHT: f64 = 92.0;
const EDGE: f64 = 28.0;
const FIGURES_WIDTH: f64 = 340.0;

pub struct SplashScreen {
    pub view: Retained<NSBox>,
    bar: Retained<NSProgressIndicator>,
    figures: Retained<NSTextField>,
}

/// The height for a splash of 16 to 9 without borders.
pub fn height_for(width: f64) -> f64 {
    width * 9.0 / 16.0 + FOOT_HEIGHT
}

pub fn picture(file: &Path) -> Option<Retained<NSImage>> {
    NSImage::initWithContentsOfFile(NSImage::alloc(), &NSString::from_str(file.to_str()?))
}

pub fn with_commas(number: usize) -> String {
    let digits = number.to_string();
    let groups: Vec<_> = digits.as_bytes().rchunks(3).rev().map(String::from_utf8_lossy).collect();
    groups.join(",")
}

impl SplashScreen {
    /// It follows the size of the view it is put into. Without a `splash` the words and the bar
    /// are there all the same.
    pub fn new(main: MainThreadMarker, size: NSSize, splash: Option<&Path>, title: &str) -> Self {
        let frame = |x, y, width, height| NSRect::new(NSPoint::new(x, y), NSSize::new(width, height));
        let view = NSBox::initWithFrame(NSBox::alloc(main), frame(0.0, 0.0, size.width, size.height));
        view.setBoxType(NSBoxType::Custom);
        view.setTitlePosition(NSTitlePosition::NoTitle);
        view.setBorderType(NSBorderType::NoBorder);
        view.setContentViewMargins(NSSize::ZERO);
        view.setFillColor(&NSColor::colorWithSRGBRed_green_blue_alpha(0.09, 0.0, 0.16, 1.0));
        view.setAutoresizingMask(Follows::ViewWidthSizable | Follows::ViewHeightSizable);

        if let Some(splash) = splash.and_then(picture) {
            let picture = NSImageView::imageViewWithImage(&splash, main);
            picture.setImageScaling(NSImageScaling::ScaleProportionallyUpOrDown);
            picture.setFrame(frame(0.0, FOOT_HEIGHT, size.width, size.height - FOOT_HEIGHT));
            picture.setAutoresizingMask(Follows::ViewWidthSizable | Follows::ViewHeightSizable);
            view.addSubview(&picture);
        }
        let label = |text: &str, size: f64, brightness: f64, at: NSRect| {
            let label = NSTextField::labelWithString(&NSString::from_str(text), main);
            label.setFont(Some(&NSFont::monospacedDigitSystemFontOfSize_weight(size, 0.2)));
            label.setTextColor(Some(&NSColor::colorWithWhite_alpha(1.0, brightness)));
            label.setFrame(at);
            view.addSubview(&label);
            label
        };
        label(title, 14.0, 1.0, frame(EDGE, 50.0, size.width - 2.0 * EDGE - FIGURES_WIDTH, 20.0));
        let figures = label("", 13.0, 0.7, frame(size.width - EDGE - FIGURES_WIDTH, 50.0, FIGURES_WIDTH, 20.0));
        figures.setAlignment(NSTextAlignment::Right);
        figures.setAutoresizingMask(Follows::ViewMinXMargin);
        let bar = NSProgressIndicator::initWithFrame(NSProgressIndicator::alloc(main), frame(EDGE, 24.0, size.width - 2.0 * EDGE, 12.0));
        bar.setIndeterminate(false);
        bar.setAutoresizingMask(Follows::ViewWidthSizable);
        view.addSubview(&bar);
        Self { view, bar, figures }
    }

    pub fn show(&self, done: usize, all: usize, figures: &str) {
        self.bar.setMaxValue(all as f64);
        self.bar.setDoubleValue(done as f64);
        self.figures.setStringValue(&NSString::from_str(figures));
    }
}
