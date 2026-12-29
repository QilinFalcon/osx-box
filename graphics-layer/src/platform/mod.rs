//! The objects the console's system gives the game, as far as the game calls them. Their method
//! tables are the game's border and not a choice of ours; behind them stands no D3D12.

pub mod around_the_queues;
pub mod command_memory_object;
pub mod device;
pub mod device_methods;
pub mod device_object;
pub mod display_objects;
pub mod fence_object;
pub mod frame_event;
pub mod frame_seconds;
pub mod game_queues;
pub mod games_window;
pub mod held_objects;
pub mod list_object;
pub mod list_of_its_own;
mod commits_kept;
pub mod metal_queue;
pub mod page_mappings;
mod pictures_of_the_queue;
pub mod place_in_a_list;
pub mod present;
pub mod queue_object;
pub mod record_heap_object;
pub mod records_said;
pub mod resource_description;
pub mod resource_memory;
pub mod resource_methods;
pub mod resource_object;
pub mod start;
pub mod system;
pub mod target_view_records;
pub mod unknown_methods;
pub mod view_records;
pub mod virtual_memory;
