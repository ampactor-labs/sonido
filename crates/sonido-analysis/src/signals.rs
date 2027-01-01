//! Test signals for calibrating effects against something like real playing.

/// The level-calibration reference: [`strummed_guitar`] peaking at
/// `sonido_core::level::NOMINAL_PEAK_DBFS`, 6 seconds long.
pub fn reference_guitar(sample_rate: f32) -> Vec<f32> {
    let peak = 10f32.powf(sonido_core::level::NOMINAL_PEAK_DBFS / 20.0);
    strummed_guitar(sample_rate, 6.0, peak)
}

/// A strummed open-E chord every second, `seconds` long, normalized to `peak`.
///
/// Six strings (82–330 Hz), each a stack of harmonics (1/h amplitude, up to
/// 8 kHz) with a 2 ms attack and a decay that shortens with the harmonic, the
/// strings 12 ms apart like a downstroke. It stands in for a guitar when
/// measuring how loud an effect plays: steady pitch content, sharp attacks
/// and decaying tails, with a crest factor near a real pick.
pub fn strummed_guitar(sample_rate: f32, seconds: f32, peak: f32) -> Vec<f32> {
    let n = (seconds * sample_rate) as usize;
    let strings = [82.41f32, 123.47, 164.81, 207.65, 246.94, 329.63];
    let mut out = vec![0.0f32; n];
    let mut strum = 0.0;
    while strum < seconds - 0.5 {
        for (s, &f) in strings.iter().enumerate() {
            let start = ((strum + 0.012 * s as f32) * sample_rate) as usize;
            let end = n.min(start + (3.0 * sample_rate) as usize);
            for h in 1..=12 {
                let fh = f * h as f32;
                if fh > 8_000.0 {
                    break;
                }
                let amp = 1.0 / h as f32;
                let tau = 0.9 / (h as f32).sqrt();
                for (i, v) in out.iter_mut().enumerate().take(end).skip(start) {
                    let t = (i - start) as f32 / sample_rate;
                    let attack = (t / 0.002).min(1.0);
                    *v += amp
                        * attack
                        * (-t / tau).exp()
                        * (2.0 * core::f32::consts::PI * fh * t).sin();
                }
            }
        }
        strum += 1.0;
    }
    let max = out.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    if max > 0.0 {
        let k = peak / max;
        for v in &mut out {
            *v *= k;
        }
    }
    out
}

/// Single picked notes every [`NOTE_S`] seconds, `seconds` long, normalized
/// to `peak`: a lead line on the upper strings (E4 to E5). Next to
/// [`strummed_guitar`] it has less low end, one pitch at a time and a higher
/// crest factor.
pub fn picked_notes(sample_rate: f32, seconds: f32, peak: f32) -> Vec<f32> {
    // E minor pentatonic, 12th position.
    let notes = [
        329.63f32, 392.0, 440.0, 493.88, 587.33, 659.26, 587.33, 493.88,
    ];
    let mut out = vec![0.0f32; (seconds * sample_rate) as usize];
    let mut k = 0;
    while (k as f32) * NOTE_S < seconds - NOTE_S {
        pluck(
            &mut out,
            sample_rate,
            k as f32 * NOTE_S,
            notes[k % notes.len()],
            0.5,
            12,
        );
        k += 1;
    }
    normalize(&mut out, peak);
    out
}

/// Palm-muted hits on a low E power chord (E2 and B2) every [`MUTE_S`]
/// seconds, `seconds` long, normalized to `peak`: short, dull, percussive
/// hits with silence between them, the hardest case for an effect that
/// follows the playing (an auto-wah, a noise floor between notes).
pub fn palm_mutes(sample_rate: f32, seconds: f32, peak: f32) -> Vec<f32> {
    let mut out = vec![0.0f32; (seconds * sample_rate) as usize];
    let mut k = 0;
    while (k as f32) * MUTE_S < seconds - MUTE_S {
        for f in [82.41f32, 123.47] {
            pluck(&mut out, sample_rate, k as f32 * MUTE_S, f, 0.07, 6);
        }
        k += 1;
    }
    normalize(&mut out, peak);
    out
}

/// Seconds between [`picked_notes`]. It, [`MUTE_S`] and the strum's one
/// second share no simple ratio, so an echo that lands on the beat of one
/// test guitar lands off the beat of the others.
pub const NOTE_S: f32 = 0.23;
/// Seconds between [`palm_mutes`] hits.
pub const MUTE_S: f32 = 0.27;

/// Add one plucked string to `out`: `harmonics` partials at 1/h amplitude
/// (up to 8 kHz), a 2 ms attack, and a decay of `tau` seconds that shortens
/// with the harmonic.
fn pluck(out: &mut [f32], sample_rate: f32, at: f32, freq: f32, tau: f32, harmonics: usize) {
    let start = (at * sample_rate) as usize;
    let end = out.len().min(start + (8.0 * tau * sample_rate) as usize);
    for h in 1..=harmonics {
        let fh = freq * h as f32;
        if fh > 8_000.0 {
            break;
        }
        let amp = 1.0 / h as f32;
        let tau_h = tau / (h as f32).sqrt();
        for (i, v) in out.iter_mut().enumerate().take(end).skip(start) {
            let t = (i - start) as f32 / sample_rate;
            let attack = (t / 0.002).min(1.0);
            *v += amp * attack * (-t / tau_h).exp() * (2.0 * core::f32::consts::PI * fh * t).sin();
        }
    }
}

fn normalize(out: &mut [f32], peak: f32) {
    let max = out.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    if max > 0.0 {
        let k = peak / max;
        for v in out {
            *v *= k;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peaks_at_the_requested_level() {
        let g = strummed_guitar(48_000.0, 2.0, 0.1);
        let max = g.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        assert!((max - 0.1).abs() < 1e-6);
        assert_eq!(g.len(), 96_000);
    }

    #[test]
    fn the_other_guitars_peak_at_the_requested_level() {
        for g in [
            picked_notes(48_000.0, 2.0, 0.1),
            palm_mutes(48_000.0, 2.0, 0.1),
        ] {
            let max = g.iter().fold(0.0f32, |m, x| m.max(x.abs()));
            assert!((max - 0.1).abs() < 1e-6);
            assert_eq!(g.len(), 96_000);
        }
    }

    /// Palm mutes leave silence between hits; a strum never does.
    #[test]
    fn palm_mutes_die_between_hits() {
        let g = palm_mutes(48_000.0, 2.0, 0.1);
        // The 20 ms before the fourth hit.
        let hit = (3.0 * MUTE_S * 48_000.0) as usize;
        let gap = &g[hit - 960..hit];
        let peak = gap.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        assert!(peak < 0.01, "palm mute still rings at {peak}");
    }
}
