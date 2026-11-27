//! Mixage des canaux entrelacés en mono.

/// Moyenne des canaux de `input` (entrelacé), ajoutée à `out`.
pub fn downmix_interleaved(input: &[f32], channels: u16, out: &mut Vec<f32>) {
    let ch = channels as usize;
    if ch == 0 {
        return;
    }
    let inv = 1.0 / ch as f32;
    out.extend(input.chunks_exact(ch).map(|f| f.iter().sum::<f32>() * inv));
}
