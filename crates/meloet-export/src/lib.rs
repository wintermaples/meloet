//! The file half of the export (docs/architecture.md 22-11, 22-20, 27-35): the rendered audio
//! written as a wav, flac or mp3 file ([`sink`], with the [`wav`] head meloet writes), 「曲の情報」
//! put into it ([`tags`], [`info`]), its waveform for the dialog ([`wave`]), and a folder of
//! files put in place the safe way ([`outfolder`], [`folder`]). Not here: the dialog's rules,
//! the job's thread and its engine, which stay in `meloet-core`.

pub mod folder;
pub mod info;
pub mod outfolder;
pub mod sink;
pub mod tags;
#[cfg(any(test, feature = "test-help"))]
pub mod test_help;
pub mod wav;
pub mod wave;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as os;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as os;
