use std::path::{Path, PathBuf};

use super::*;
use crate::test_help::temp_dir;

fn spec(format: ExportFormat, bits: RecordFormat) -> SinkSpec {
    SinkSpec {
        format,
        sample_rate: 48_000,
        channels: 2,
        bits,
        mp3_kbps: meloet_protocol::EXPORT_MP3_DEFAULT_KBPS,
    }
}

/// Writes `audio` in pieces of `piece` samples and returns the frames the sink counted.
fn write(path: &Path, spec: SinkSpec, audio: &[f32], piece: usize) -> u64 {
    let mut sink = create(path, spec).unwrap();
    for part in audio.chunks(piece) {
        sink.write(part).unwrap();
    }
    sink.finish().unwrap()
}

#[test]
fn what_a_format_does_not_take_is_refused_and_a_file_given_up_is_gone() {
    let dir = temp_dir("export-sink-refuse");
    let path = dir.join("a.flac");
    assert!(create(&path, spec(ExportFormat::Flac, RecordFormat::Bits32)).is_err());
    assert!(!path.exists());
    // mp3: only its rates and bitrates.
    let mp3 = spec(ExportFormat::Mp3, RecordFormat::Bits24);
    for wrong in [
        SinkSpec {
            sample_rate: 96_000,
            ..mp3
        },
        SinkSpec {
            sample_rate: 32_000,
            ..mp3
        },
        SinkSpec {
            mp3_kbps: 160,
            ..mp3
        },
    ] {
        assert!(create(&path, wrong).is_err());
        assert!(!path.exists());
    }
    assert!(create(&path, spec(ExportFormat::Midi, RecordFormat::Bits16)).is_err());
    for format in ExportFormat::ALL
        .into_iter()
        .filter(|f| *f != ExportFormat::Midi)
    {
        let mut sink = create(&path, spec(format, RecordFormat::Bits16)).unwrap();
        sink.write(&[0.1; 64]).unwrap();
        assert!(path.exists());
        sink.abandon();
        assert!(!path.exists());
    }
    // Over what is there.
    std::fs::write(&path, vec![7u8; 100_000]).unwrap();
    write(
        &path,
        spec(ExportFormat::Flac, RecordFormat::Bits16),
        &[0.0; 64],
        64,
    );
    assert!(std::fs::metadata(&path).unwrap().len() < 1_000);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_sink_is_not_made_where_nothing_can_be_written() {
    let spec = SinkSpec {
        format: ExportFormat::Wav,
        sample_rate: 48_000,
        channels: 2,
        bits: RecordFormat::Bits24,
        mp3_kbps: meloet_protocol::EXPORT_MP3_DEFAULT_KBPS,
    };
    let made = create(&PathBuf::from("/nowhere/a.wav"), spec);
    assert_eq!(
        made.err().map(|e| e.kind()),
        Some(std::io::ErrorKind::NotFound)
    );
}
