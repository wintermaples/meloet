//! The export's work (docs/architecture.md 22-11, 22-14): a job on a thread of its own
//! renders an [`ExportJob`](crate::exporting::ExportJob) through an engine of its own into the
//! work place and brings the files into the form asked for. What a job is and what it answers
//! are the rules' ([`crate::exporting`]); the service takes their asks and starts the jobs.

#[cfg(test)]
pub(crate) mod fixture;
#[cfg(test)]
mod folder_tests;
#[cfg(test)]
mod info_tests;
pub(crate) mod job;
#[cfg(test)]
mod key_tests;
#[cfg(test)]
mod kit_tests;
#[cfg(test)]
mod master_tests;
#[cfg(test)]
mod mp3_gate_tests;
pub mod outfolder;
pub(crate) mod pack;
pub(crate) mod render;
#[cfg(test)]
mod routing_tests;
pub mod sink;
pub mod tags;
pub(crate) mod told;
pub(crate) mod wave;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as os;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as os;
