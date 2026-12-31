//! La conversione per l'anteprima nel processo a parte, con l'eseguibile vero: un file malformato
//! fa cadere quello e non il programma.

use mednagement_lib::preview::{to_png_with, Convert, PreviewError};
use std::path::Path;

/// Radiografie finte (una sfumatura di 48 × 32 pixel). `jpeg-malformato.dcm` ha un solo byte
/// diverso, nelle dimensioni del JPEG interno, che fa andare in panic `dicom-pixeldata`.
const VALID: &[u8] = include_bytes!("../fixtures/anteprima/jpeg.dcm");
const MALFORMED: &[u8] = include_bytes!("../fixtures/anteprima/jpeg-malformato.dcm");

fn convert(kind: Convert, bytes: &[u8]) -> Result<Vec<u8>, PreviewError> {
    to_png_with(Path::new(env!("CARGO_BIN_EXE_mednagement")), kind, bytes)
}

#[test]
fn dicom_valido_convertito() {
    let png = convert(Convert::Dicom, VALID).unwrap();
    assert!(png.starts_with(b"\x89PNG"));
}

#[test]
fn dicom_malformato_non_fa_cadere_il_programma() {
    assert_eq!(convert(Convert::Dicom, MALFORMED), Err(PreviewError::Unsupported));
}

#[test]
fn file_illeggibili() {
    assert_eq!(convert(Convert::Tiff, b"II*\0spazzatura"), Err(PreviewError::Unsupported));
    assert_eq!(convert(Convert::Dicom, b""), Err(PreviewError::Unsupported));
    // più grande del buffer di un canale, e rifiutato
    assert_eq!(convert(Convert::Tiff, &vec![7u8; 5 << 20]), Err(PreviewError::Unsupported));
}

#[test]
fn eseguibile_mancante() {
    assert_eq!(to_png_with(Path::new("non-esiste"), Convert::Dicom, VALID), Err(PreviewError::Unsupported));
}
