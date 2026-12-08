//! Format tests for FRD, ZMA, UMIK-1 calibration and WAV, written before the implementation.

#![allow(clippy::unwrap_used, clippy::expect_used)] // test code

use atticus_io::{Error, Frd, ParseErrorKind, UmikCalibration, Wav, Zma};

// ---------- FRD ----------

#[test]
fn frd_parses_three_columns_with_star_comments() {
    let text = "* Measurement data\n* Freq(Hz) SPL(dB) Phase(degrees)\n20 85.5 -12.25\n40 86 -30\n";
    let frd = Frd::parse(text).unwrap();
    assert_eq!(frd.freq_hz(), &[20.0, 40.0]);
    assert_eq!(frd.spl_db(), &[85.5, 86.0]);
    assert_eq!(frd.phase_deg(), Some(&[-12.25, -30.0][..]));
}

#[test]
fn frd_two_columns_has_no_phase() {
    let frd = Frd::parse("100 80\n200 81\n").unwrap();
    assert_eq!(frd.phase_deg(), None);
    assert_eq!(frd.len(), 2);
}

#[test]
fn frd_accepts_all_comment_styles_crlf_bom_and_blank_lines() {
    let text =
        "\u{feff}# hash comment\r\n\" quote comment\r\n\r\n* star\r\n100\t80\t1\r\n200\t81\t2\r\n";
    let frd = Frd::parse(text).unwrap();
    assert_eq!(frd.freq_hz(), &[100.0, 200.0]);
}

#[test]
fn frd_accepts_comma_and_comma_space_separators() {
    let a = Frd::parse("100,80,1\n200,81,2\n").unwrap();
    let b = Frd::parse("100, 80, 1\n200, 81, 2\n").unwrap();
    let c = Frd::parse("100;80;1\n200;81;2\n").unwrap();
    assert_eq!(a, b);
    assert_eq!(a, c);
}

#[test]
fn frd_skips_uncommented_header_line_before_data() {
    let frd = Frd::parse("Freq Hz  SPL dB  Phase deg\n100 80 1\n").unwrap();
    assert_eq!(frd.len(), 1);
}

#[test]
fn frd_rejects_text_after_data_started() {
    let err = Frd::parse("100 80 1\nhello world\n").unwrap_err();
    assert!(matches!(
        err,
        Error::Parse {
            line: 2,
            kind: ParseErrorKind::NotANumber { .. }
        }
    ));
}

#[test]
fn frd_accepts_decimal_commas_from_european_locales() {
    // Separated by whitespace or semicolons, a comma inside a number is the decimal mark.
    let expected = Frd::new(
        vec![1000.5, 2000.0],
        vec![85.2, 86.0],
        Some(vec![-12.0, -40.25]),
    )
    .unwrap();
    assert_eq!(
        Frd::parse("1000,5 85,2 -12,0\n2000 86 -40,25\n").unwrap(),
        expected
    );
    assert_eq!(
        Frd::parse("1000,5;85,2;-12,0\n2000;86;-40,25\n").unwrap(),
        expected
    );
    assert_eq!(
        Frd::parse("1000,5\t85,2\t-12,0\n2000\t86\t-40,25\n").unwrap(),
        expected
    );
}

#[test]
fn frd_rejects_thousands_separators() {
    // (On the first line it would be skipped as a text header, so put it after data.)
    let err = Frd::parse("999 85\n1.000,5 85,2\n").unwrap_err();
    assert!(matches!(
        err,
        Error::Parse {
            line: 2,
            kind: ParseErrorKind::NotANumber { .. }
        }
    ));
}

#[test]
fn frd_rejects_mixed_column_counts() {
    let err = Frd::parse("100 80 1\n200 81\n").unwrap_err();
    assert!(matches!(
        err,
        Error::Parse {
            line: 2,
            kind: ParseErrorKind::ColumnCount {
                expected: 3,
                found: 2
            }
        }
    ));
}

#[test]
fn frd_rejects_unsupported_column_counts() {
    let err = Frd::parse("100 80 1 7\n").unwrap_err();
    assert!(matches!(
        err,
        Error::Parse {
            line: 1,
            kind: ParseErrorKind::UnsupportedColumnCount(4)
        }
    ));
}

#[test]
fn frd_rejects_non_increasing_or_non_positive_frequency() {
    let err = Frd::parse("200 80\n100 81\n").unwrap_err();
    assert!(matches!(
        err,
        Error::Parse {
            line: 2,
            kind: ParseErrorKind::FrequencyNotIncreasing
        }
    ));
    let err = Frd::parse("100 80\n100 81\n").unwrap_err();
    assert!(matches!(
        err,
        Error::Parse {
            line: 2,
            kind: ParseErrorKind::FrequencyNotIncreasing
        }
    ));
    let err = Frd::parse("0 80\n").unwrap_err();
    assert!(matches!(
        err,
        Error::Parse {
            line: 1,
            kind: ParseErrorKind::FrequencyNotPositive
        }
    ));
}

#[test]
fn frd_rejects_nan_and_inf() {
    let err = Frd::parse("100 NaN\n").unwrap_err();
    assert!(matches!(
        err,
        Error::Parse {
            line: 1,
            kind: ParseErrorKind::NonFinite
        }
    ));
    let err = Frd::parse("100 80 inf\n").unwrap_err();
    assert!(matches!(
        err,
        Error::Parse {
            line: 1,
            kind: ParseErrorKind::NonFinite
        }
    ));
}

#[test]
fn frd_rejects_empty_file() {
    assert!(matches!(
        Frd::parse("* only comments\n\n"),
        Err(Error::Empty)
    ));
}

#[test]
fn frd_round_trip_is_exact() {
    // Values chosen to stress float formatting: shortest-round-trip printing must be lossless.
    let freq = vec![10.0, 1000.0 / 3.0, 1000.0, 23_999.999_999_9];
    let spl = vec![-0.1 - 0.2, 85.123_456_789_012_34, 1e-12, -120.5];
    let phase = vec![179.999_999, -180.0, 0.0, 1.0 / 7.0];
    let frd = Frd::new(freq, spl, Some(phase)).unwrap();
    let back = Frd::parse(&frd.to_text()).unwrap();
    assert_eq!(frd, back);

    let two_col = Frd::new(vec![1.0, 2.0], vec![3.0, 4.0], None).unwrap();
    assert_eq!(Frd::parse(&two_col.to_text()).unwrap(), two_col);
}

#[test]
fn frd_new_validates_lengths_and_order() {
    assert!(Frd::new(vec![1.0, 2.0], vec![3.0], None).is_err());
    assert!(Frd::new(vec![1.0, 2.0], vec![3.0, 4.0], Some(vec![0.0])).is_err());
    assert!(Frd::new(vec![2.0, 1.0], vec![3.0, 4.0], None).is_err());
    assert!(Frd::new(vec![], vec![], None).is_err());
}

#[test]
fn frd_file_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("x.frd");
    let frd = Frd::new(vec![20.0, 40.0], vec![80.0, 81.0], Some(vec![1.0, 2.0])).unwrap();
    frd.write(&path).unwrap();
    assert_eq!(Frd::read(&path).unwrap(), frd);
}

#[test]
fn read_reports_the_path_on_missing_file() {
    let err = Frd::read(std::path::Path::new("/nonexistent/atticus.frd")).unwrap_err();
    assert!(matches!(err, Error::Io { .. }));
    assert!(err.to_string().contains("/nonexistent/atticus.frd"));
}

// ---------- ZMA ----------

#[test]
fn zma_parses_and_round_trips() {
    let zma = Zma::parse("* Freq(Hz) Ohm Phase(deg)\n10 6.5 3\n30 65.8 0\n").unwrap();
    assert_eq!(zma.impedance_ohm(), &[6.5, 65.8]);
    assert_eq!(zma.phase_deg(), Some(&[3.0, 0.0][..]));
    assert_eq!(Zma::parse(&zma.to_text()).unwrap(), zma);
}

#[test]
fn zma_rejects_negative_impedance() {
    let err = Zma::parse("10 -6.5 3\n").unwrap_err();
    assert!(matches!(
        err,
        Error::Parse {
            line: 1,
            kind: ParseErrorKind::NegativeMagnitude
        }
    ));
}

// ---------- UMIK-1 calibration ----------

const CAL: &str = "\"Sens Factor =-1.378dB, AGain =18dB, SERNO: 7000000\"\n10.054\t-3.3628\n10.6\t-3.0\n20000\t1.25\n";

#[test]
fn umik_parses_header_and_rows() {
    let cal = UmikCalibration::parse(CAL).unwrap();
    assert_eq!(cal.sens_factor_db(), -1.378);
    assert_eq!(cal.a_gain_db(), Some(18.0));
    assert_eq!(cal.serial(), Some("7000000"));
    assert_eq!(cal.freq_hz(), &[10.054, 10.6, 20000.0]);
    assert_eq!(cal.correction_db(), &[-3.3628, -3.0, 1.25]);
}

#[test]
fn umik_header_without_quotes_or_again() {
    let cal = UmikCalibration::parse("Sens Factor =0.5dB, SERNO: 1234567\n100 0\n").unwrap();
    assert_eq!(cal.sens_factor_db(), 0.5);
    assert_eq!(cal.a_gain_db(), None);
    assert_eq!(cal.serial(), Some("1234567"));
}

#[test]
fn umik_requires_sens_factor() {
    let err = UmikCalibration::parse("SERNO: 1234567\n100 0\n").unwrap_err();
    assert!(matches!(err, Error::CalibrationHeader(_)));
}

#[test]
fn umik_rejects_three_columns() {
    // Not seen in real files so far; fail loudly instead of guessing what column 3 means.
    let err = UmikCalibration::parse("Sens Factor =0dB\n100 0 0\n").unwrap_err();
    assert!(matches!(
        err,
        Error::Parse {
            line: 2,
            kind: ParseErrorKind::UnsupportedColumnCount(3)
        }
    ));
}

// ---------- WAV ----------

#[test]
fn wav_float_round_trip_is_exact_for_f32_values() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ir.wav");
    let wav = Wav::new(
        48_000,
        vec![vec![0.0, 0.5, -0.25, 1.0], vec![0.125, -1.0, 0.75, 0.0]],
    )
    .unwrap();
    wav.write(&path).unwrap();
    let back = Wav::read(&path).unwrap();
    assert_eq!(back, wav);
}

#[test]
fn wav_reads_16_bit_int_normalised_to_unit_range() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("int16.wav");
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 44_100,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut w = hound::WavWriter::create(&path, spec).unwrap();
    for s in [i16::MIN, 0, 16_384] {
        w.write_sample(s).unwrap();
    }
    w.finalize().unwrap();
    let wav = Wav::read(&path).unwrap();
    assert_eq!(wav.sample_rate_hz(), 44_100);
    assert_eq!(wav.channels(), &[vec![-1.0, 0.0, 0.5]]);
}

#[test]
fn wav_new_validates_channels() {
    assert!(Wav::new(48_000, vec![]).is_err());
    assert!(Wav::new(48_000, vec![vec![0.0], vec![0.0, 1.0]]).is_err());
    assert!(Wav::new(0, vec![vec![0.0]]).is_err());
}
