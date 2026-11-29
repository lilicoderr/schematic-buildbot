//! Stage four of the Ender Dragon roadmap: craft eyes of ender, throw them to find the
//! stronghold (two throws far apart, more when close), dig in, find the portal room and fill
//! the frames. Pure geometry and planning are tested; the live body is **not live-tested**.

pub mod body;
pub mod dig;
pub mod eyes;
pub mod portal_room;
pub mod run;
pub mod triangulate;

#[cfg(test)]
mod tests_mock;
