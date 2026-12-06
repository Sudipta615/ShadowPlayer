//! `TrackRepo`: CRUD, upsert, search and identity lookups for tracks.
//! Split by concern under this façade; all SQL for tracks lives here.

mod identity;
mod lifecycle;
mod loudness;
mod queries;
mod ratings;
mod writes;
