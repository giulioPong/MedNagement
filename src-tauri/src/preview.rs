//! Anteprima dei formati che la WebView non sa mostrare: TIFF e DICOM, i più comuni nei
//! software radiografici. Il file decifrato viene convertito in PNG in memoria e il viewer
//! lo mostra come un'immagine qualsiasi: il frontend non sa da che formato veniva.
//!
//! - TIFF: si decodifica la prima pagina. Le immagini a 16 bit in scala di grigi (sensori
//!   endorali: dati a 12 bit in un contenitore a 16) si portano a 8 bit stirando min-max,
//!   altrimenti sembrerebbero nere.
//! - DICOM: `dicom-pixeldata` applica Rescale Slope/Intercept, la finestra (Window Center/
//!   Width) scritta nel file o, se manca, una normalizzazione min-max, e inverte MONOCHROME1.
//!   Dei file multi-frame (es. volumi CBCT) si mostra il primo frame.
//!
//! La conversione gira in un processo a parte: lo stesso eseguibile con `--decode-preview`, che
//! riceve il file dallo standard input e risponde il PNG sullo standard output, senza passare dal
//! disco. Le librerie di decodifica leggono file che arrivano da fuori, e uno malformato può farle
//! cadere: cade quel processo, non il programma con l'archivio aperto.
//!
//! Limiti contro i file malformati o "bombe": dimensioni massime, tetto di memoria per la
//! decodifica e per tutto il processo (`MemoryCap`: poche centinaia di byte possono dichiarare un
//! contenuto di gigabyte) e tempo massimo. I buffer intermedi delle librerie non vengono azzerati (come le copie nella
//! WebView): il PNG risultante sì, perché lo tiene chi chiama in `Zeroizing`.

use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{DynamicImage, ImageEncoder, ImageReader, Limits};
use std::io::{Cursor, Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

/// Lato massimo accettato (una panoramica sta sotto i 4000 pixel, una teleradiografia sotto i 6000).
const MAX_SIDE: u32 = 12_000;
/// Memoria massima per la decodifica.
const MAX_DECODE_BYTES: u64 = 768 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewError {
    /// Il file non si decodifica (danneggiato o variante non supportata).
    Unsupported,
    /// Immagine più grande dei limiti.
    TooLarge,
}

/// Formati convertiti in PNG per l'anteprima.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Convert {
    Tiff,
    Dicom,
}

/// Il file va convertito? Decide il tipo registrato all'upload; per i file senza estensione
/// riconoscibile si guarda il contenuto (i DICOM hanno "DICM" dopo 128 byte di preambolo).
pub fn conversion_for(mime: &str, bytes: &[u8]) -> Option<Convert> {
    match mime {
        "image/tiff" => Some(Convert::Tiff),
        "application/dicom" => Some(Convert::Dicom),
        "application/octet-stream" if is_dicom(bytes) => Some(Convert::Dicom),
        "application/octet-stream" if is_tiff(bytes) => Some(Convert::Tiff),
        _ => None,
    }
}

/// Estensione dal contenuto (per i file in quarantena, che hanno perso nome e tipo).
pub fn sniff_ext(head: &[u8]) -> Option<&'static str> {
    if head.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else if head.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some("png")
    } else if head.starts_with(b"%PDF") {
        Some("pdf")
    } else if is_tiff(head) {
        Some("tif")
    } else if is_dicom(head) {
        Some("dcm")
    } else if head.starts_with(b"BM") {
        Some("bmp")
    } else if head.starts_with(b"GIF8") {
        Some("gif")
    } else if head.starts_with(b"RIFF") && head.get(8..12) == Some(b"WEBP") {
        Some("webp")
    } else if head.starts_with(b"solid ") {
        Some("stl")
    } else {
        None
    }
}

pub fn is_dicom(bytes: &[u8]) -> bool {
    bytes.get(128..132) == Some(b"DICM")
}

fn is_tiff(bytes: &[u8]) -> bool {
    matches!(bytes.get(..4), Some(b"II*\0") | Some(b"MM\0*"))
}

/// Memoria massima del processo di conversione, tutto compreso.
#[cfg(windows)]
const MAX_PROCESS_BYTES: usize = 1536 * 1024 * 1024;

const DECODE_ARG: &str = "--decode-preview";
/// Oltre, il processo di conversione si chiude: un file malformato può farlo girare a vuoto.
const DECODE_TIMEOUT: Duration = Duration::from_secs(60);
const EXIT_UNSUPPORTED: i32 = 10;
const EXIT_TOO_LARGE: i32 = 11;
const EXIT_PANIC: i32 = 12;

impl Convert {
    fn as_arg(self) -> &'static str {
        match self {
            Convert::Tiff => "tiff",
            Convert::Dicom => "dicom",
        }
    }
}

/// Converte in PNG, in un processo a parte.
pub fn to_png(kind: Convert, bytes: &[u8]) -> Result<Vec<u8>, PreviewError> {
    // nei test della libreria l'eseguibile è quello dei test: lì il processo a parte non c'è (lo
    // prova tests/anteprima.rs) e un panic si ferma qui
    if cfg!(test) {
        return std::panic::catch_unwind(|| decode(kind, bytes)).unwrap_or(Err(PreviewError::Unsupported));
    }
    let exe = std::env::current_exe().map_err(|_| PreviewError::Unsupported)?;
    to_png_with(&exe, kind, bytes)
}

/// Come `to_png`, con l'eseguibile indicato.
pub fn to_png_with(exe: &Path, kind: Convert, bytes: &[u8]) -> Result<Vec<u8>, PreviewError> {
    let mut cmd = Command::new(exe);
    cmd.args([DECODE_ARG, kind.as_arg()]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = cmd.spawn().map_err(|e| {
        tracing::warn!(kind = ?e.kind(), "conversione per l'anteprima non avviata");
        PreviewError::Unsupported
    })?;
    // prima di mandargli il file: senza tetto non si converte nulla
    #[cfg(windows)]
    let _cap = match MemoryCap::new(&child, MAX_PROCESS_BYTES) {
        Ok(cap) => cap,
        Err(e) => {
            tracing::warn!(kind = ?e.kind(), "limite di memoria per l'anteprima non impostato");
            let _ = child.kill();
            let _ = child.wait();
            return Err(PreviewError::Unsupported);
        }
    };
    let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
        let _ = child.kill();
        let _ = child.wait();
        return Err(PreviewError::Unsupported);
    };
    std::thread::scope(|s| {
        s.spawn(move || {
            let _ = stdin.write_all(bytes); // fallisce se il processo è caduto: lo dice il suo esito
        });
        let (done, result) = std::sync::mpsc::channel();
        s.spawn(move || {
            let mut png = Vec::new();
            let read = stdout.take(MAX_DECODE_BYTES).read_to_end(&mut png);
            let _ = done.send(read.map(|_| png));
        });
        let png = result.recv_timeout(DECODE_TIMEOUT);
        if !matches!(png, Ok(Ok(_))) {
            let _ = child.kill(); // chiude i canali: i due thread finiscono
        }
        let code = child.wait().ok().and_then(|st| st.code());
        match (code, png) {
            (Some(0), Ok(Ok(png))) if !png.is_empty() => Ok(png),
            (Some(EXIT_TOO_LARGE), _) => Err(PreviewError::TooLarge),
            (Some(EXIT_UNSUPPORTED), _) => Err(PreviewError::Unsupported),
            _ => {
                tracing::warn!(code, "conversione per l'anteprima interrotta: file malformato?");
                Err(PreviewError::Unsupported)
            }
        }
    })
}

/// Job Object di Windows con un tetto di memoria: oltre, le allocazioni del processo falliscono e
/// cade solo lui. Chiudendo il job (anche se cade il programma) si chiude anche il processo.
#[cfg(windows)]
struct MemoryCap(windows_sys::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl MemoryCap {
    fn new(child: &std::process::Child, max_bytes: usize) -> std::io::Result<Self> {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOB_OBJECT_LIMIT_PROCESS_MEMORY,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject,
        };
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_PROCESS_MEMORY | JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        info.ProcessMemoryLimit = max_bytes;
        // SAFETY: `info` vive per tutta la chiamata e la dimensione è la sua; gli handle sono validi
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return Err(std::io::Error::last_os_error());
            }
            let cap = MemoryCap(job);
            let size = size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32;
            if SetInformationJobObject(job, JobObjectExtendedLimitInformation, (&raw const info).cast(), size) == 0
                || AssignProcessToJobObject(job, child.as_raw_handle()) == 0
            {
                return Err(std::io::Error::last_os_error());
            }
            Ok(cap)
        }
    }
}

#[cfg(windows)]
impl Drop for MemoryCap {
    fn drop(&mut self) {
        // SAFETY: handle aperto da `new`, chiuso una volta sola
        unsafe { windows_sys::Win32::Foundation::CloseHandle(self.0) };
    }
}

/// Il processo di conversione. `None` se gli argomenti non lo chiedono.
pub fn cli_main(args: &[String]) -> Option<i32> {
    if args.get(1).map(String::as_str) != Some(DECODE_ARG) {
        return None;
    }
    let kind = match args.get(2).map(String::as_str) {
        Some("tiff") => Convert::Tiff,
        Some("dicom") => Convert::Dicom,
        _ => return Some(EXIT_UNSUPPORTED),
    };
    std::panic::set_hook(Box::new(|_| std::process::exit(EXIT_PANIC)));
    let mut bytes = Vec::new();
    if std::io::stdin().lock().read_to_end(&mut bytes).is_err() {
        return Some(EXIT_UNSUPPORTED);
    }
    Some(match decode(kind, &bytes) {
        Ok(png) => {
            let mut out = std::io::stdout().lock();
            if out.write_all(&png).and_then(|()| out.flush()).is_ok() { 0 } else { EXIT_UNSUPPORTED }
        }
        Err(PreviewError::TooLarge) => EXIT_TOO_LARGE,
        Err(PreviewError::Unsupported) => EXIT_UNSUPPORTED,
    })
}

/// La conversione vera (8 bit, compressione veloce: serve solo a mostrarlo).
fn decode(kind: Convert, bytes: &[u8]) -> Result<Vec<u8>, PreviewError> {
    let img = match kind {
        Convert::Tiff => decode_tiff(bytes)?,
        Convert::Dicom => decode_dicom(bytes)?,
    };
    encode_png(&to_8bit(img))
}

fn decode_tiff(bytes: &[u8]) -> Result<DynamicImage, PreviewError> {
    let mut reader = ImageReader::with_format(Cursor::new(bytes), image::ImageFormat::Tiff);
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_DECODE_BYTES);
    reader.limits(limits);
    reader.decode().map_err(|e| match e {
        image::ImageError::Limits(_) => PreviewError::TooLarge,
        _ => PreviewError::Unsupported,
    })
}

fn decode_dicom(bytes: &[u8]) -> Result<DynamicImage, PreviewError> {
    use dicom_object::OpenFileOptions;
    use dicom_pixeldata::PixelDecoder;

    let obj = OpenFileOptions::new()
        .read_preamble(dicom_object::file::ReadPreamble::Auto)
        .from_reader(Cursor::new(bytes))
        .map_err(|_| PreviewError::Unsupported)?;
    // dimensioni PRIMA di decodificare: la decodifica alloca righe × colonne × frame
    let dim = |tag| obj.element(tag).ok().and_then(|e| e.to_int::<u32>().ok());
    let (rows, cols) = match (dim(dicom_dictionary_std::tags::ROWS), dim(dicom_dictionary_std::tags::COLUMNS)) {
        (Some(r), Some(c)) => (r, c),
        _ => return Err(PreviewError::Unsupported),
    };
    if rows == 0 || cols == 0 {
        return Err(PreviewError::Unsupported);
    }
    if rows > MAX_SIDE || cols > MAX_SIDE {
        return Err(PreviewError::TooLarge);
    }
    let pixels = obj.decode_pixel_data_frame(0).map_err(|_| PreviewError::Unsupported)?;
    pixels.to_dynamic_image(0).map_err(|_| PreviewError::Unsupported)
}

/// 8 bit per canale. Scala di grigi a 16 bit: min-max sui valori presenti.
fn to_8bit(img: DynamicImage) -> DynamicImage {
    match img {
        DynamicImage::ImageLuma8(_) | DynamicImage::ImageRgb8(_) | DynamicImage::ImageRgba8(_) => img,
        DynamicImage::ImageLuma16(g) => {
            let (min, max) = g.pixels().fold((u16::MAX, 0u16), |(lo, hi), p| (lo.min(p.0[0]), hi.max(p.0[0])));
            let span = f32::from(max.saturating_sub(min)).max(1.0);
            let out = image::GrayImage::from_fn(g.width(), g.height(), |x, y| {
                let v = g.get_pixel(x, y).0[0];
                image::Luma([((f32::from(v.saturating_sub(min)) / span) * 255.0).round() as u8])
            });
            DynamicImage::ImageLuma8(out)
        }
        DynamicImage::ImageLumaA8(_) | DynamicImage::ImageLumaA16(_) => DynamicImage::ImageLuma8(img.to_luma8()),
        other if other.color().has_alpha() => DynamicImage::ImageRgba8(other.to_rgba8()),
        other => DynamicImage::ImageRgb8(other.to_rgb8()),
    }
}

fn encode_png(img: &DynamicImage) -> Result<Vec<u8>, PreviewError> {
    let mut out = Vec::new();
    let enc = PngEncoder::new_with_quality(&mut out, CompressionType::Fast, FilterType::Adaptive);
    enc.write_image(img.as_bytes(), img.width(), img.height(), img.color().into())
        .map_err(|_| PreviewError::Unsupported)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Luma, Rgb};

    fn png_size(png: &[u8]) -> (u32, u32) {
        let img = image::load_from_memory_with_format(png, image::ImageFormat::Png).unwrap();
        (img.width(), img.height())
    }

    fn tiff_bytes(img: &DynamicImage) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Tiff).unwrap();
        out.into_inner()
    }

    #[test]
    fn tiff_a_colori_diventa_png() {
        let img = DynamicImage::ImageRgb8(ImageBuffer::from_fn(40, 30, |x, y| Rgb([x as u8, y as u8, 7])));
        let tiff = tiff_bytes(&img);
        assert_eq!(conversion_for("image/tiff", &tiff), Some(Convert::Tiff));
        assert_eq!(conversion_for("application/octet-stream", &tiff), Some(Convert::Tiff));
        let png = to_png(Convert::Tiff, &tiff).unwrap();
        assert_eq!(png_size(&png), (40, 30));
    }

    #[test]
    fn tiff_a_16_bit_si_stira_su_8_bit() {
        // dati a 12 bit (0..4095) in un contenitore a 16: senza stiramento sarebbe quasi nero
        let img = DynamicImage::ImageLuma16(ImageBuffer::from_fn(64, 8, |x, _| Luma([1000 + (x as u16) * 40])));
        let png = to_png(Convert::Tiff, &tiff_bytes(&img)).unwrap();
        let out = image::load_from_memory(&png).unwrap().to_luma8();
        assert_eq!(out.get_pixel(0, 0).0[0], 0);
        assert_eq!(out.get_pixel(63, 0).0[0], 255);
    }

    #[test]
    fn file_danneggiati_non_bloccano_nulla() {
        assert_eq!(to_png(Convert::Tiff, b"II*\0spazzatura"), Err(PreviewError::Unsupported));
        assert_eq!(to_png(Convert::Dicom, &[0u8; 300]), Err(PreviewError::Unsupported));
        assert_eq!(conversion_for("application/octet-stream", b"niente"), None);
        assert_eq!(conversion_for("image/jpeg", b"II*\0"), None);
    }

    /// Non è una prova: è il processo che `tetto_di_memoria_del_processo` fa partire.
    #[test]
    #[ignore = "lo avvia tetto_di_memoria_del_processo"]
    fn alloca_300_mb() {
        std::io::stdin().read_to_end(&mut Vec::new()).unwrap();
        let big = vec![1u8; 300 << 20];
        assert_eq!(std::hint::black_box(&big)[big.len() - 1], 1);
    }

    #[cfg(windows)]
    #[test]
    fn tetto_di_memoria_del_processo() {
        let run = |max: usize| {
            let mut child = Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "preview::tests::alloca_300_mb", "--ignored"])
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap();
            let _cap = MemoryCap::new(&child, max).unwrap();
            drop(child.stdin.take()); // da qui può allocare
            child.wait().unwrap().success()
        };
        assert!(run(1 << 30), "sotto il tetto funziona");
        assert!(!run(200 << 20), "oltre il tetto cade");
    }

    #[test]
    fn dicom_monocromatico_con_finestra() {
        let dcm = test_dicom(32, 16, Some((2048.0, 4096.0)), "MONOCHROME2");
        assert!(is_dicom(&dcm));
        assert_eq!(conversion_for("application/octet-stream", &dcm), Some(Convert::Dicom));
        let png = to_png(Convert::Dicom, &dcm).unwrap();
        assert_eq!(png_size(&png), (32, 16));
        let out = image::load_from_memory(&png).unwrap().to_luma8();
        // la rampa cresce da sinistra a destra
        assert!(out.get_pixel(31, 0).0[0] > out.get_pixel(0, 0).0[0]);
    }

    #[test]
    fn dicom_monochrome1_si_inverte() {
        let m2 = image::load_from_memory(&to_png(Convert::Dicom, &test_dicom(32, 4, None, "MONOCHROME2")).unwrap())
            .unwrap()
            .to_luma8();
        let m1 = image::load_from_memory(&to_png(Convert::Dicom, &test_dicom(32, 4, None, "MONOCHROME1")).unwrap())
            .unwrap()
            .to_luma8();
        assert!(m2.get_pixel(31, 0).0[0] > m2.get_pixel(0, 0).0[0]);
        assert!(m1.get_pixel(31, 0).0[0] < m1.get_pixel(0, 0).0[0]);
    }

    #[test]
    fn dicom_troppo_grande_si_rifiuta_prima_di_decodificare() {
        // intestazione che dichiara 20000 × 20000 con pochi byte di pixel
        let dcm = test_dicom_header_only(20_000, 20_000);
        assert_eq!(to_png(Convert::Dicom, &dcm), Err(PreviewError::TooLarge));
    }

    /// DICOM minimale: Explicit VR Little Endian, 16 bit, rampa orizzontale 0..4095.
    fn test_dicom(cols: u16, rows: u16, window: Option<(f64, f64)>, photometric: &str) -> Vec<u8> {
        use dicom_core::{DataElement, PrimitiveValue, VR};
        use dicom_dictionary_std::tags;
        use dicom_object::{FileMetaTableBuilder, InMemDicomObject};

        let mut obj = InMemDicomObject::new_empty();
        obj.put(DataElement::new(tags::SOP_CLASS_UID, VR::UI, PrimitiveValue::from("1.2.840.10008.5.1.4.1.1.1.3")));
        obj.put(DataElement::new(tags::SOP_INSTANCE_UID, VR::UI, PrimitiveValue::from("1.2.3.4.5")));
        obj.put(DataElement::new(tags::SAMPLES_PER_PIXEL, VR::US, PrimitiveValue::from(1u16)));
        obj.put(DataElement::new(tags::PHOTOMETRIC_INTERPRETATION, VR::CS, PrimitiveValue::from(photometric)));
        obj.put(DataElement::new(tags::ROWS, VR::US, PrimitiveValue::from(rows)));
        obj.put(DataElement::new(tags::COLUMNS, VR::US, PrimitiveValue::from(cols)));
        obj.put(DataElement::new(tags::BITS_ALLOCATED, VR::US, PrimitiveValue::from(16u16)));
        obj.put(DataElement::new(tags::BITS_STORED, VR::US, PrimitiveValue::from(12u16)));
        obj.put(DataElement::new(tags::HIGH_BIT, VR::US, PrimitiveValue::from(11u16)));
        obj.put(DataElement::new(tags::PIXEL_REPRESENTATION, VR::US, PrimitiveValue::from(0u16)));
        if let Some((c, w)) = window {
            obj.put(DataElement::new(tags::WINDOW_CENTER, VR::DS, PrimitiveValue::from(c.to_string())));
            obj.put(DataElement::new(tags::WINDOW_WIDTH, VR::DS, PrimitiveValue::from(w.to_string())));
        }
        let pixels: Vec<u16> = (0..rows as u32)
            .flat_map(|_| (0..cols as u32).map(move |x| (x * 4095 / (cols as u32 - 1)) as u16))
            .collect();
        obj.put(DataElement::new(tags::PIXEL_DATA, VR::OW, PrimitiveValue::U16(pixels.into())));
        let file = obj
            .with_meta(
                FileMetaTableBuilder::new()
                    .transfer_syntax("1.2.840.10008.1.2.1")
                    .media_storage_sop_class_uid("1.2.840.10008.5.1.4.1.1.1.3")
                    .media_storage_sop_instance_uid("1.2.3.4.5"),
            )
            .unwrap();
        let mut out = Vec::new();
        file.write_all(&mut out).unwrap();
        out
    }

    fn test_dicom_header_only(cols: u32, rows: u32) -> Vec<u8> {
        use dicom_core::{DataElement, PrimitiveValue, VR};
        use dicom_dictionary_std::tags;
        let mut dcm = test_dicom(4, 4, None, "MONOCHROME2");
        // si rilegge e si cambiano solo le dimensioni dichiarate
        let mut obj = dicom_object::OpenFileOptions::new().from_reader(Cursor::new(&dcm)).unwrap();
        obj.put(DataElement::new(tags::ROWS, VR::US, PrimitiveValue::from(rows as u16)));
        obj.put(DataElement::new(tags::COLUMNS, VR::US, PrimitiveValue::from(cols as u16)));
        dcm.clear();
        obj.write_all(&mut dcm).unwrap();
        dcm
    }
}
