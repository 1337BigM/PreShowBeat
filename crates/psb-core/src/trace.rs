//! Format de trace d'analyse (binaire, little-endian, versionné).
//!
//! En-tête : `b"PSBT"`, version `u16`, `sample_rate u32`, `hop u32`, `n_bands u16`.
//! Enregistrements, préfixés d'un tag `u8` :
//! - 0 : Hop — `N_BANDS` × f32 (énergies) puis rms f32 ;
//! - 1 : TrackChanged — titre puis artiste, chacun `u16` longueur + UTF-8 ;
//! - 2 : Paused ; 3 : Resumed ;
//! - 4 : Hop marqué glitch (même contenu que 0).
//!
//! Une trace ne contient que des énergies par bande : la musique n'est pas reconstituable.

use std::io::{self, Read, Write};

use crate::bands::{HOP, N_BANDS};
use crate::spectrum::RawBands;

const MAGIC: &[u8; 4] = b"PSBT";
const VERSION: u16 = 1;
const TAG_HOP: u8 = 0;
const TAG_TRACK: u8 = 1;
const TAG_PAUSED: u8 = 2;
const TAG_RESUMED: u8 = 3;
const TAG_GLITCH_HOP: u8 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TraceHeader {
    pub sample_rate: u32,
    pub hop: u32,
    pub n_bands: u16,
}

#[derive(Clone, Debug, PartialEq)]
// `Hop` est l'enregistrement de loin le plus fréquent : pas de Box (une allocation par saut).
#[allow(clippy::large_enum_variant)]
pub enum TraceRecord {
    Hop(RawBands),
    TrackChanged { title: String, artist: String },
    Paused,
    Resumed,
}

#[derive(thiserror::Error, Debug)]
pub enum TraceError {
    #[error("erreur d'E/S : {0}")]
    Io(io::Error),
    #[error("ce fichier n'est pas une trace PreShowBeat")]
    BadMagic,
    #[error("version de trace {0} non prise en charge")]
    UnsupportedVersion(u16),
    #[error("trace à {0} bandes, {N_BANDS} attendues")]
    BandCountMismatch(u16),
    #[error("en-tête de trace invalide (fréquence nulle ou pas d'analyse ≠ {HOP})")]
    BadHeader,
    #[error("trace tronquée")]
    Truncated,
    #[error("enregistrement inconnu (tag {0})")]
    BadTag(u8),
    #[error("texte UTF-8 invalide dans la trace")]
    BadText,
}

impl From<io::Error> for TraceError {
    fn from(e: io::Error) -> Self {
        if e.kind() == io::ErrorKind::UnexpectedEof {
            TraceError::Truncated
        } else {
            TraceError::Io(e)
        }
    }
}

pub struct TraceWriter<W: Write> {
    w: W,
}

fn write_text<W: Write>(w: &mut W, s: &str) -> io::Result<()> {
    let bytes = s.as_bytes();
    let len = bytes.len().min(u16::MAX as usize);
    w.write_all(&(len as u16).to_le_bytes())?;
    // Coupe sur une frontière de caractère si le texte dépasse u16::MAX octets.
    let cut = (0..=len)
        .rev()
        .find(|&i| s.is_char_boundary(i))
        .unwrap_or(0);
    w.write_all(&bytes[..cut])?;
    w.write_all(&vec![b' '; len - cut])
}

impl<W: Write> TraceWriter<W> {
    pub fn new(mut w: W, h: &TraceHeader) -> io::Result<Self> {
        w.write_all(MAGIC)?;
        w.write_all(&VERSION.to_le_bytes())?;
        w.write_all(&h.sample_rate.to_le_bytes())?;
        w.write_all(&h.hop.to_le_bytes())?;
        w.write_all(&h.n_bands.to_le_bytes())?;
        Ok(TraceWriter { w })
    }

    pub fn write(&mut self, r: &TraceRecord) -> io::Result<()> {
        match r {
            TraceRecord::Hop(raw) => {
                let mut buf = [0u8; 1 + 4 * (N_BANDS + 1)];
                buf[0] = if raw.glitch { TAG_GLITCH_HOP } else { TAG_HOP };
                for (i, e) in raw
                    .energies
                    .iter()
                    .chain(std::iter::once(&raw.rms))
                    .enumerate()
                {
                    buf[1 + 4 * i..5 + 4 * i].copy_from_slice(&e.to_le_bytes());
                }
                self.w.write_all(&buf)
            }
            TraceRecord::TrackChanged { title, artist } => {
                self.w.write_all(&[TAG_TRACK])?;
                write_text(&mut self.w, title)?;
                write_text(&mut self.w, artist)
            }
            TraceRecord::Paused => self.w.write_all(&[TAG_PAUSED]),
            TraceRecord::Resumed => self.w.write_all(&[TAG_RESUMED]),
        }
    }

    pub fn finish(mut self) -> io::Result<W> {
        self.w.flush()?;
        Ok(self.w)
    }
}

pub struct TraceReader<R: Read> {
    r: R,
}

fn read_array<R: Read, const N: usize>(r: &mut R) -> Result<[u8; N], TraceError> {
    let mut b = [0u8; N];
    r.read_exact(&mut b)?;
    Ok(b)
}

impl<R: Read> TraceReader<R> {
    pub fn new(mut r: R) -> Result<(Self, TraceHeader), TraceError> {
        if &read_array::<R, 4>(&mut r)? != MAGIC {
            return Err(TraceError::BadMagic);
        }
        let version = u16::from_le_bytes(read_array(&mut r)?);
        if version != VERSION {
            return Err(TraceError::UnsupportedVersion(version));
        }
        let sample_rate = u32::from_le_bytes(read_array(&mut r)?);
        let hop = u32::from_le_bytes(read_array(&mut r)?);
        let n_bands = u16::from_le_bytes(read_array(&mut r)?);
        if sample_rate == 0 || hop as usize != HOP {
            return Err(TraceError::BadHeader);
        }
        if n_bands as usize != N_BANDS {
            return Err(TraceError::BandCountMismatch(n_bands));
        }
        Ok((
            TraceReader { r },
            TraceHeader {
                sample_rate,
                hop,
                n_bands,
            },
        ))
    }

    fn read_text(&mut self) -> Result<String, TraceError> {
        let len = u16::from_le_bytes(read_array(&mut self.r)?) as usize;
        let mut b = vec![0u8; len];
        self.r.read_exact(&mut b)?;
        String::from_utf8(b).map_err(|_| TraceError::BadText)
    }

    /// `Ok(None)` en fin de fichier propre ; `Truncated` si un enregistrement est incomplet.
    pub fn next_record(&mut self) -> Result<Option<TraceRecord>, TraceError> {
        let mut tag = [0u8; 1];
        if self.r.read(&mut tag)? == 0 {
            return Ok(None);
        }
        Ok(Some(match tag[0] {
            TAG_HOP | TAG_GLITCH_HOP => {
                let mut energies = [0.0f32; N_BANDS];
                for e in energies.iter_mut() {
                    *e = f32::from_le_bytes(read_array(&mut self.r)?);
                }
                let rms = f32::from_le_bytes(read_array(&mut self.r)?);
                TraceRecord::Hop(RawBands {
                    energies,
                    rms,
                    glitch: tag[0] == TAG_GLITCH_HOP,
                })
            }
            TAG_TRACK => {
                let title = self.read_text()?;
                let artist = self.read_text()?;
                TraceRecord::TrackChanged { title, artist }
            }
            TAG_PAUSED => TraceRecord::Paused,
            TAG_RESUMED => TraceRecord::Resumed,
            other => return Err(TraceError::BadTag(other)),
        }))
    }
}
