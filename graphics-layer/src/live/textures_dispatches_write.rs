//! The textures of the layer's that the written views of a dispatch show: for the pictures of
//! the frame book (`crate::frame_book::pictures`), and by the numbers of the views for the
//! textures the CPU reads (`super::textures_the_cpu_reads`). Asked only while either wants it.
//! Of the views of the textures the GPU writes alone; a texture of numbers that stands for a
//! plane of depth is copied back into its plane, which a pass shows.
use graphics_layer_metal::render_pass::TextureHandle;

/// The numbers `super::views_of_target_textures` gave what `views` and `shown` show, of its
/// own alone; both as `textures_of` takes them.
///
/// # Safety
/// As `textures_of`.
pub(super) unsafe fn numbers_of(views: &[usize], shown: &[(&'static str, u64)]) -> Vec<u64> {
    let of_the_views = views.iter().filter_map(|view| {
        // SAFETY: the caller's live view.
        let record = unsafe { super::written_depth_planes::record_of_a_written_view(*view) }?;
        super::heap_of_views::texture_the_record_of_a_view_shows(record)
    });
    let of_all = of_the_views.chain(shown.iter().copied());
    of_all
        .filter(|(owner, _)| *owner == super::views_of_target_textures::OWNER)
        .map(|(_, number)| number)
        .collect()
}

/// The textures behind `views`, written views in the slots of a context, and behind `shown`,
/// what the written slots of prepared tables show by owner and number: each once.
///
/// # Safety
/// Every view must be a live view the game's maker of written views has made.
pub(super) unsafe fn textures_of(views: &[usize], shown: &[(&'static str, u64)]) -> Vec<TextureHandle> {
    let mut textures = Vec::new();
    // SAFETY: the caller's live views.
    for number in unsafe { numbers_of(views, shown) } {
        if let Some(texture) = super::views_of_target_textures::texture_of_the_number(number)
            && !textures.contains(&texture)
        {
            textures.push(texture);
        }
    }
    textures
}
