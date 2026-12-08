//! FRD (frequency, SPL dB, phase °) and ZMA (frequency, |Z| Ω, phase °) files as used by REW
//! and VituixCAD. Phase is optional: some exports have only two columns.

use std::path::Path;

use crate::error::Error;
use crate::table::{self, Options, Table};

macro_rules! response_type {
    (
        $(#[$doc:meta])*
        $name:ident, $value:ident, $value_doc:literal, $header:literal, $non_negative:expr
    ) => {
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq)]
        pub struct $name {
            table: Table,
        }

        impl $name {
            const OPTIONS: Options = Options {
                max_columns: 3,
                non_negative_values: $non_negative,
            };

            /// Build from columns. Frequencies must be positive and strictly increasing,
            /// all values finite, all columns the same length.
            pub fn new(
                freq_hz: Vec<f64>,
                $value: Vec<f64>,
                phase_deg: Option<Vec<f64>>,
            ) -> Result<Self, Error> {
                table::validate(&freq_hz, &$value, phase_deg.as_deref(), $non_negative)?;
                Ok(Self {
                    table: Table {
                        freq_hz,
                        values: $value,
                        third: phase_deg,
                    },
                })
            }

            /// Parse file contents.
            pub fn parse(text: &str) -> Result<Self, Error> {
                Ok(Self {
                    table: table::parse(text, &Self::OPTIONS)?,
                })
            }

            /// Read and parse a file.
            pub fn read(path: &Path) -> Result<Self, Error> {
                Self::parse(&crate::read_text(path)?)
            }

            /// Serialise as text: `*` comment header, then space-separated rows.
            pub fn to_text(&self) -> String {
                table::format(
                    &[
                        "Written by Atticus",
                        $header,
                    ],
                    &self.table.freq_hz,
                    &self.table.values,
                    self.table.third.as_deref(),
                )
            }

            /// Write to a file (atomically).
            pub fn write(&self, path: &Path) -> Result<(), Error> {
                crate::write_text_atomic(path, &self.to_text())
            }

            pub fn freq_hz(&self) -> &[f64] {
                &self.table.freq_hz
            }

            #[doc = $value_doc]
            pub fn $value(&self) -> &[f64] {
                &self.table.values
            }

            /// Phase in degrees, if the file had a phase column.
            pub fn phase_deg(&self) -> Option<&[f64]> {
                self.table.third.as_deref()
            }

            /// Number of frequency points (always ≥ 1).
            pub fn len(&self) -> usize {
                self.table.freq_hz.len()
            }

            /// Always false: an empty table is rejected on construction.
            pub fn is_empty(&self) -> bool {
                self.table.freq_hz.is_empty()
            }
        }
    };
}

response_type!(
    /// Frequency response: frequency (Hz), SPL (dB), optional phase (degrees).
    Frd,
    spl_db,
    "Sound pressure level in dB.",
    "Freq(Hz) SPL(dB) Phase(degrees)",
    false
);

response_type!(
    /// Impedance: frequency (Hz), |Z| (Ω), optional phase (degrees).
    Zma,
    impedance_ohm,
    "Impedance magnitude in Ω.",
    "Freq(Hz) Impedance(Ohm) Phase(degrees)",
    true
);
