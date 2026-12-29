//! Reading what a context of the game has bound, by places from discovery: the arguments of its
//! program, the tables a program's layouts ask for, the record a dispatch's counts are in, the barriers it has gathered.
//! Dispatches and draws read the same things; nothing here knows which asks, nor the host.
pub mod arguments;
pub mod barrier_block;
pub mod bound_in_tables;
pub mod counts_record;
pub mod tables;
