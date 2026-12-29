//! What of the layer hears the game: the seams the layer has code for (`ROUTABLES`), each with
//! the kinds of context it exists for and how it is routed, and the parts that hear the game
//! without a seam of their own. All of it is turned on and routed, or the first that cannot
//! be is the error, with its name: the layer has one behaviour.
use super::answering::LocatedGame;
use super::dispatch_functions::{DispatchForm, route_dispatch};
use super::draw_functions::{DrawFunction, route_draw};
use super::host::HostServices;
use super::streamed_texture_calls::StreamedCall;
use super::table_fills_heard::{TABLE_FILL, route_table_fill};
use crate::discovery::Discovery;
use crate::image::{Image, Rva};
use crate::platform::place_in_a_list::PlaceInAList;
use crate::rays::calls_that_belong_together;
use crate::render::pass_boundary::TARGET_FUNCTIONS;
use crate::sga::ContextKind;
use crate::takeover::memory::ProcessMemory;
use crate::takeover::{Seam, Takeover};

/// What could not be turned on or routed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotRouted {
    /// A part of the layer that hears the game without a seam of its own.
    PartNotOn {
        part: &'static str,
        why: String,
    },
    SeamNotInstalled {
        name: String,
    },
    SeamNotRouted {
        name: String,
        why: String,
    },
}

/// One seam of one kind of context.
struct RouteRequest<'a> {
    kind: ContextKind,
    game: &'a LocatedGame<'a>,
    seam: &'a Seam,
    host: &'a HostServices,
    /// The lists of the game that the layer's work is put into.
    lists: &'static dyn PlaceInAList,
}

/// A function the layer has code for: the name of its seam of the graphics kind, the kinds
/// of context the game has the function for, and how its seam is routed. An error is given
/// as text.
struct Routable {
    seam_name: &'static str,
    kinds: &'static [ContextKind],
    route: fn(&RouteRequest<'_>) -> Result<(), String>,
}

/// sga has the function once, for the contexts of the graphics queue.
const OF_GRAPHICS: &[ContextKind] = &[ContextKind::Graphics];
/// sga has the function a second time for the contexts of an async compute queue.
const OF_BOTH_KINDS: &[ContextKind] = &ContextKind::ALL;

fn as_report_text<Error: std::fmt::Debug>(error: Error) -> String {
    format!("{error:?}")
}

fn route_dispatch_request(request: &RouteRequest<'_>) -> Result<(), String> {
    route_dispatch_form_request(DispatchForm::CountsGiven, request)
}

fn route_dispatch_of_record_request(request: &RouteRequest<'_>) -> Result<(), String> {
    route_dispatch_form_request(DispatchForm::CountsInRecord, request)
}

fn route_dispatch_of_shared_record_request(request: &RouteRequest<'_>) -> Result<(), String> {
    route_dispatch_form_request(DispatchForm::CountsInSharedRecord, request)
}

fn route_dispatch_form_request(form: DispatchForm, request: &RouteRequest<'_>) -> Result<(), String> {
    // SAFETY: the request holds the mapped game discovery ran on and the seam installed in it under this name.
    unsafe { route_dispatch(form, request.kind, request.game, request.seam, request.host, request.lists) }.map_err(as_report_text)
}

fn route_draw_request(function: DrawFunction, request: &RouteRequest<'_>) -> Result<(), String> {
    // SAFETY: as in `route_dispatch_form_request`.
    unsafe { route_draw(function, request.game, request.seam, request.host, request.lists) }.map_err(as_report_text)
}

fn route_draw_function_request<const FUNCTION: usize>(request: &RouteRequest<'_>) -> Result<(), String> {
    route_draw_request(DrawFunction::ALL[FUNCTION], request)
}

const fn draw_routable<const FUNCTION: usize>() -> Routable {
    Routable {
        seam_name: DrawFunction::ALL[FUNCTION].seam_name(),
        kinds: OF_GRAPHICS,
        route: route_draw_function_request::<FUNCTION>,
    }
}

fn route_pass_function_request(request: &RouteRequest<'_>) -> Result<(), String> {
    // SAFETY: as in `route_dispatch_form_request`.
    unsafe { super::places_of_passes::route_function(request.seam.name(), request.game, request.seam) }.map_err(as_report_text)
}

const fn pass_function_routable(seam_name: &'static str) -> Routable {
    Routable {
        seam_name,
        kinds: OF_GRAPHICS,
        route: route_pass_function_request,
    }
}

fn route_table_fill_request(request: &RouteRequest<'_>) -> Result<(), String> {
    // SAFETY: as in `route_dispatch_form_request`.
    unsafe { route_table_fill(request.kind, request.game, request.seam) }.map_err(as_report_text)
}

fn route_table_object_build_request(request: &RouteRequest<'_>) -> Result<(), String> {
    // SAFETY: as in `route_dispatch_form_request`.
    unsafe { super::table_objects_heard::route_build(request.game, request.seam) }.map_err(as_report_text)
}

fn route_texture_create_request(request: &RouteRequest<'_>) -> Result<(), String> {
    // SAFETY: as in `route_dispatch_form_request`.
    unsafe { super::texture_lives::route_texture_create(request.seam) }
}

fn route_texture_release_request(request: &RouteRequest<'_>) -> Result<(), String> {
    // SAFETY: as in `route_dispatch_form_request`.
    unsafe { super::texture_lives::route_texture_release(request.game, request.seam) }
}

fn route_clear_request(request: &RouteRequest<'_>) -> Result<(), String> {
    // SAFETY: as in `route_dispatch_form_request`.
    unsafe { super::making_clears::route(request.kind, request.game, request.seam, request.lists) }.map_err(as_report_text)
}

fn route_copy_request(request: &RouteRequest<'_>) -> Result<(), String> {
    // SAFETY: as in `route_dispatch_form_request`.
    unsafe { super::copy_function::route(request.game, request.seam, request.lists) }.map_err(as_report_text)
}

fn route_video_planes_flush_request(request: &RouteRequest<'_>) -> Result<(), String> {
    // SAFETY: as in `route_dispatch_form_request`.
    unsafe { super::video_planes_written::route(request.game, request.seam) }
}

fn route_written_view_make_request(request: &RouteRequest<'_>) -> Result<(), String> {
    // SAFETY: as in `route_dispatch_form_request`.
    unsafe { super::written_depth_planes::route(request.game, request.seam, &super::textures_of_numbers::OF_THE_LIBRARY) }
}

fn route_lock_for_the_cpu_request<const END: bool>(request: &RouteRequest<'_>) -> Result<(), String> {
    use super::locks_for_the_cpu::{RESOURCE_LOCK_END, RESOURCE_LOCK_OPEN, route};
    // SAFETY: as in `route_dispatch_form_request`.
    unsafe { route(if END { RESOURCE_LOCK_END } else { RESOURCE_LOCK_OPEN }, request.game, request.seam) }
}

fn route_streamed_call_request<const CALL: usize>(request: &RouteRequest<'_>) -> Result<(), String> {
    // SAFETY: as in `route_dispatch_form_request`.
    unsafe { super::streamed_texture_calls::route(StreamedCall::ALL[CALL], request.game, request.seam) }
}

fn route_ray_build_request(request: &RouteRequest<'_>) -> Result<(), String> {
    // SAFETY: as in `route_dispatch_form_request`.
    unsafe { calls_that_belong_together::route_build(request.kind, request.seam) }
}

fn route_ray_copy_request(request: &RouteRequest<'_>) -> Result<(), String> {
    // SAFETY: as in `route_dispatch_form_request`.
    unsafe { calls_that_belong_together::route_copy(request.kind, request.seam) }
}

fn route_ray_rehydrate_request(request: &RouteRequest<'_>) -> Result<(), String> {
    // SAFETY: as in `route_dispatch_form_request`.
    unsafe { calls_that_belong_together::route_rehydrate(request.kind, request.seam) }
}

fn route_thread_make_request(request: &RouteRequest<'_>) -> Result<(), String> {
    // SAFETY: as in `route_dispatch_form_request`.
    unsafe { super::threads_of_the_game::route(request.game, request.seam) }
}

fn route_sampler_make_request(request: &RouteRequest<'_>) -> Result<(), String> {
    // SAFETY: as in `route_dispatch_form_request`.
    unsafe { super::samplers_of_the_layer::route(request.game, request.seam, request.host.samplers) }.map_err(as_report_text)
}

const fn streamed_call_routable<const CALL: usize>() -> Routable {
    Routable {
        seam_name: StreamedCall::ALL[CALL].seam_name(),
        kinds: OF_GRAPHICS,
        route: route_streamed_call_request::<CALL>,
    }
}

const ROUTABLES: [Routable; 50] = [
    Routable {
        seam_name: calls_that_belong_together::RAY_BUILD,
        kinds: OF_BOTH_KINDS,
        route: route_ray_build_request,
    },
    Routable {
        seam_name: calls_that_belong_together::RAY_COPY,
        kinds: OF_BOTH_KINDS,
        route: route_ray_copy_request,
    },
    Routable {
        seam_name: calls_that_belong_together::RAY_REHYDRATE,
        kinds: OF_BOTH_KINDS,
        route: route_ray_rehydrate_request,
    },
    Routable {
        seam_name: super::threads_of_the_game::THREAD_MAKE,
        kinds: OF_GRAPHICS,
        route: route_thread_make_request,
    },
    Routable {
        seam_name: super::table_objects_heard::TABLE_OBJECT_BUILD,
        kinds: OF_GRAPHICS,
        route: route_table_object_build_request,
    },
    Routable {
        seam_name: super::samplers_of_the_layer::SAMPLER_MAKE,
        kinds: OF_GRAPHICS,
        route: route_sampler_make_request,
    },
    Routable {
        seam_name: super::texture_lives::TEXTURE_RELEASE,
        kinds: OF_GRAPHICS,
        route: route_texture_release_request,
    },
    Routable {
        seam_name: super::written_depth_planes::WRITTEN_VIEW_MAKE,
        kinds: OF_GRAPHICS,
        route: route_written_view_make_request,
    },
    Routable {
        seam_name: super::locks_for_the_cpu::RESOURCE_LOCK_OPEN,
        kinds: OF_GRAPHICS,
        route: route_lock_for_the_cpu_request::<false>,
    },
    Routable {
        seam_name: super::locks_for_the_cpu::RESOURCE_LOCK_END,
        kinds: OF_GRAPHICS,
        route: route_lock_for_the_cpu_request::<true>,
    },
    streamed_call_routable::<0>(),
    streamed_call_routable::<1>(),
    streamed_call_routable::<2>(),
    streamed_call_routable::<3>(),
    streamed_call_routable::<4>(),
    streamed_call_routable::<5>(),
    streamed_call_routable::<6>(),
    streamed_call_routable::<7>(),
    pass_function_routable(TARGET_FUNCTIONS[0]),
    pass_function_routable(TARGET_FUNCTIONS[1]),
    pass_function_routable(TARGET_FUNCTIONS[2]),
    pass_function_routable(TARGET_FUNCTIONS[3]),
    pass_function_routable(TARGET_FUNCTIONS[4]),
    pass_function_routable(TARGET_FUNCTIONS[5]),
    pass_function_routable(TARGET_FUNCTIONS[6]),
    pass_function_routable(TARGET_FUNCTIONS[7]),
    pass_function_routable(TARGET_FUNCTIONS[8]),
    pass_function_routable(TARGET_FUNCTIONS[9]),
    pass_function_routable(TARGET_FUNCTIONS[10]),
    pass_function_routable(TARGET_FUNCTIONS[11]),
    pass_function_routable(TARGET_FUNCTIONS[12]),
    pass_function_routable(TARGET_FUNCTIONS[13]),
    draw_routable::<0>(),
    draw_routable::<1>(),
    draw_routable::<2>(),
    draw_routable::<3>(),
    draw_routable::<4>(),
    draw_routable::<5>(),
    draw_routable::<6>(),
    draw_routable::<7>(),
    draw_routable::<8>(),
    draw_routable::<9>(),
    Routable {
        seam_name: DispatchForm::CountsGiven.seam_name(),
        kinds: OF_BOTH_KINDS,
        route: route_dispatch_request,
    },
    Routable {
        seam_name: DispatchForm::CountsInRecord.seam_name(),
        kinds: OF_BOTH_KINDS,
        route: route_dispatch_of_record_request,
    },
    Routable {
        seam_name: DispatchForm::CountsInSharedRecord.seam_name(),
        kinds: OF_BOTH_KINDS,
        route: route_dispatch_of_shared_record_request,
    },
    Routable {
        seam_name: TABLE_FILL,
        kinds: OF_BOTH_KINDS,
        route: route_table_fill_request,
    },
    Routable {
        seam_name: super::texture_lives::TEXTURE_CREATE,
        kinds: OF_GRAPHICS,
        route: route_texture_create_request,
    },
    Routable {
        seam_name: super::making_clears::CLEAR,
        kinds: OF_GRAPHICS,
        route: route_clear_request,
    },
    Routable {
        seam_name: super::copy_function::COPY_BODY,
        kinds: OF_GRAPHICS,
        route: route_copy_request,
    },
    Routable {
        seam_name: super::video_planes_written::VIDEO_PLANES_FLUSH,
        kinds: OF_GRAPHICS,
        route: route_video_planes_flush_request,
    },
];

/// The names of every seam the layer routes.
pub fn names_of_the_seams() -> impl Iterator<Item = String> {
    ROUTABLES
        .iter()
        .flat_map(|routable| routable.kinds.iter().map(|kind| kind.name_of_its_own(routable.seam_name)))
}

fn reading_of_records_after_writes(image_base: usize, discovery: &Discovery) -> Result<super::records_after_writes::Reading, String> {
    use crate::resources::buffer::BufferPlaces;
    use crate::resources::resource::ResourcePlaces;
    use crate::resources::tracking::{RecordingPlaces, TrackingPlaces};
    let field = |name: &'static str| discovery.fields.get(name)?.as_ref().ok().copied();
    let text = |error| format!("{error:?}");
    Ok(super::records_after_writes::Reading {
        image_base,
        tables: crate::reading::bound_in_tables::BoundInTablesPlaces::of_draws(image_base, field, |name| {
            discovery.fields.get(&format!("draw_{name}"))?.as_ref().ok().copied()
        })?,
        resources: ResourcePlaces::from_fields(field).map_err(|error| format!("{error:?}"))?,
        buffers: BufferPlaces::from_fields(field).map_err(|error| format!("{error:?}"))?,
        tracking: TrackingPlaces::from_fields(field).map_err(text)?,
        recordings: RecordingPlaces::from_fields(field).map_err(text)?,
    })
}

/// Turns on the parts of the layer that hear the game without a seam of their own.
fn turn_on_the_parts(
    image: &Image,
    located_game: &LocatedGame<'_>,
    host: &HostServices,
    import_directory_of_the_game: Option<Rva>,
) -> Result<(), NotRouted> {
    fn part<Done, Error: std::fmt::Debug>(part: &'static str, turned_on: Result<Done, Error>) -> Result<Done, NotRouted> {
        turned_on.map_err(|error| NotRouted::PartNotOn {
            part,
            why: format!("{error:?}"),
        })
    }
    let records = super::records_after_writes::NAME;
    let reading = part(records, reading_of_records_after_writes(located_game.base, located_game.discovery))?;
    part(records, super::records_after_writes::turn_on(reading))?;
    // The place is asked by whatever copies and presents, and knows nothing until the game
    // makes a texture.
    part("textures_of_the_game", super::textures_of_the_game::TEXTURES.turn_on(located_game))?;
    part(super::heap_of_views::NAME, super::heap_of_views::turn_on(located_game, host.views))?;
    part(
        super::upscaling::NAME,
        super::upscaling::turn_on(
            super::textures_of_the_game::texture_for_a_copy,
            crate::platform::place_in_a_list::lists_of_the_running_game,
            image,
            import_directory_of_the_game,
            located_game.base,
        ),
    )
}

/// Turns on every part and routes every seam of `ROUTABLES`. After an error some seams lead
/// to the layer and some do not: the caller takes them all out and the game is not run.
///
/// # Safety
/// `image` is the running game's image, mapped at `base` with its code in place, `discovery`
/// was read from it, `takeover` holds the seams installed in it, `lists` are the lists of the
/// started layer, and no thread of the game runs yet.
pub unsafe fn turn_on_and_route<Memory: ProcessMemory>(
    image: &Image,
    base: usize,
    discovery: &Discovery,
    takeover: &Takeover<Memory>,
    host: &HostServices,
    lists: &'static dyn PlaceInAList,
    import_directory_of_the_game: Option<Rva>,
) -> Result<(), NotRouted> {
    let located_game = LocatedGame { base, discovery };
    turn_on_the_parts(image, &located_game, host, import_directory_of_the_game)?;
    for routable in &ROUTABLES {
        for kind in routable.kinds {
            let name = kind.name_of_its_own(routable.seam_name);
            let Some(seam) = takeover.seam(&name) else {
                return Err(NotRouted::SeamNotInstalled { name });
            };
            let request = RouteRequest {
                kind: *kind,
                game: &located_game,
                seam,
                host,
                lists,
            };
            (routable.route)(&request).map_err(|why| NotRouted::SeamNotRouted { name, why })?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sga::direct_functions::DIRECT_FUNCTIONS;
    use std::collections::BTreeSet;

    #[test]
    fn every_seam_the_layer_routes_is_a_function_sga_declares_and_is_named_once() {
        let names: Vec<String> = names_of_the_seams().collect();
        for name in &names {
            assert!(
                DIRECT_FUNCTIONS.iter().any(|function| function.name == name),
                "{name} is no direct function of sga: it would get no seam and end every start"
            );
        }
        let different: BTreeSet<&String> = names.iter().collect();
        assert_eq!(different.len(), names.len());
    }

    #[test]
    fn only_the_dispatches_the_table_fill_and_the_ray_functions_have_a_form_for_async_contexts() {
        let of_async: Vec<String> = names_of_the_seams().filter(|name| name.starts_with("async_")).collect();
        assert_eq!(
            of_async,
            [
                "async_ray_build",
                "async_ray_copy",
                "async_ray_rehydrate",
                "async_dispatch",
                "async_dispatch_indirect_a",
                "async_dispatch_indirect_b",
                "async_table_fill"
            ]
        );
    }

    #[test]
    fn the_built_in_description_has_a_rule_for_every_seam_the_layer_routes() {
        let description = include_str!("../../sga.description");
        for name in names_of_the_seams() {
            let rule = format!("function {name} ");
            assert!(description.lines().any(|line| line.starts_with(&rule)), "{name}");
        }
    }
}
