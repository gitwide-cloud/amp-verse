//! Isolated R128/true-peak acceptance. No household library or audio device.
use amp_core::{
    Preparation,
    energy_profile::{Profile, Section},
    loudness,
};
use std::{io::Write, path::Path};

const RATE: u32 = 48000;
fn profile() -> Profile {
    Profile {
        version: 2,
        duration: 12.,
        step: 1.,
        curve: vec![0.5; 12],
        sections: vec![
            Section {
                id: "intro".into(),
                name: "Intro".into(),
                start: 0.,
                end: 6.,
                energy: 0.2,
                ..Default::default()
            },
            Section {
                id: "main".into(),
                name: "Main".into(),
                start: 6.,
                end: 12.,
                energy: 0.8,
                ..Default::default()
            },
        ],
    }
}
fn wav(raw: &Path, output: &Path) {
    assert!(
        amp_core::command("ffmpeg")
            .args([
                "-v", "error", "-nostdin", "-y", "-f", "f32le", "-ar", "48000", "-ac", "2", "-i"
            ])
            .arg(raw)
            .args(["-c:a", "pcm_f32le"])
            .arg(output)
            .status()
            .unwrap()
            .success()
    );
}
fn write_frames(path: &Path, frames: impl Iterator<Item = [f32; 2]>) {
    let mut output = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    for frame in frames {
        for value in frame {
            output.write_all(&value.to_le_bytes()).unwrap();
        }
    }
    output.flush().unwrap();
}
#[test]
#[ignore = "requires FFmpeg; generated R128/true-peak fixture, no physical audio"]
fn f11_main_sections_reach_one_target_and_limiter_protects_dynamic_peaks() {
    let root = tempfile::tempdir().unwrap();
    for (name, amplitude, dynamic, intro) in [
        ("loud-master", 0.45, false, false),
        ("dynamic-recording", 0.12, true, false),
        ("quiet-intro", 0.24, false, true),
        ("fresh-measurement", 0.16, false, false),
    ] {
        let raw = root.path().join(format!("{name}.raw"));
        let input = root.path().join(format!("{name}.wav"));
        write_frames(
            &raw,
            (0..RATE * 12).map(|i| {
                let level = if intro && i < RATE * 6 {
                    amplitude * 0.4
                } else {
                    amplitude
                };
                let mut v = level * (std::f32::consts::TAU * 440. * i as f32 / RATE as f32).sin();
                if dynamic && i % (RATE / 2) == 0 {
                    v = 0.9;
                }
                [v, v]
            }),
        );
        wav(&raw, &input);
        let original = std::fs::read(&input).unwrap();
        let whole = loudness::measure(&input).unwrap();
        let main = loudness::measure_mix(&input, &profile()).unwrap();
        if intro {
            assert!(main.loudness.integrated_lufs > whole.integrated_lufs + 1.5);
        }
        let mut preparation = Preparation {
            manual_override: true,
            cue_in: 2.,
            ..Default::default()
        };
        preparation
            .extensions
            .insert("loudness".into(), serde_json::to_value(whole).unwrap());
        preparation.extensions.insert(
            loudness::MIX_FIELD.into(),
            serde_json::to_value(main).unwrap(),
        );
        let unchanged = preparation.clone();
        #[cfg(feature = "analysis")]
        if name == "fresh-measurement" {
            let proposed = amp_core::analysis::analyze(&input, &preparation).unwrap();
            assert_eq!(proposed.cue_in, preparation.cue_in);
            assert_eq!(
                proposed.extensions.get(loudness::MIX_FIELD),
                preparation.extensions.get(loudness::MIX_FIELD)
            );
            assert!(
                proposed.extensions["analysis_recommendation"]
                    .get(loudness::MIX_FIELD)
                    .is_some()
            );
        }
        let db = loudness::auto_gain_db(&preparation);
        let gain = 10f32.powf(db / 20.);
        let mut limiter = amp_core::limiter::LookaheadLimiter::new(RATE);
        let pcm = std::fs::read(&raw).unwrap();
        let output_raw = root.path().join(format!("{name}-normalized.raw"));
        write_frames(
            &output_raw,
            pcm.as_chunks::<8>().0.iter().map(|f| {
                limiter.process([
                    f32::from_le_bytes(f[..4].try_into().unwrap()) * gain,
                    f32::from_le_bytes(f[4..].try_into().unwrap()) * gain,
                ])
            }),
        );
        let output = root.path().join(format!("{name}-normalized.wav"));
        wav(&output_raw, &output);
        let measured = loudness::measure_mix(&output, &profile()).unwrap().loudness;
        assert!(
            (measured.integrated_lufs - loudness::DEFAULT_TARGET_LUFS).abs() <= 1.,
            "{name}: {measured:?}, gain {db}"
        );
        assert!(measured.true_peak_dbtp <= -1., "{name}: {measured:?}");
        assert_eq!(preparation, unchanged);
        assert_eq!(std::fs::read(input).unwrap(), original);
        println!(
            "{name}: gain={db:.2}dB, main={:.2}LUFS, peak={:.2}dBTP",
            measured.integrated_lufs, measured.true_peak_dbtp
        );
    }
}
