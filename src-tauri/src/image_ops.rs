//! Núcleo de imagem: JPG, PNG e WEBP.
//!
//! Lê o arquivo original, gera a prévia para a interface (menor que o original
//! e em data URL) e converte para o formato escolhido, sem sobrescrever nada.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use base64::Engine;
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::codecs::webp::WebPEncoder;
use image::{DynamicImage, ExtendedColorType, GenericImageView, ImageEncoder, ImageFormat, RgbImage};
use serde::Serialize;

/// Lado maior da prévia enviada para a interface.
const PREVIA_MAX: u32 = 1280;
/// Qualidade do JPG gerado e da prévia.
const QUALIDADE_JPG: u8 = 90;
const QUALIDADE_PREVIA: u8 = 82;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageInfo {
    path: String,
    name: String,
    format: String,
    width: u32,
    height: u32,
    size: u64,
    preview: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConvertResult {
    path: String,
    name: String,
    format: String,
    width: u32,
    height: u32,
    size: u64,
}

fn ext_format(path: &Path) -> Option<ImageFormat> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "jpg" | "jpeg" => Some(ImageFormat::Jpeg),
        "png" => Some(ImageFormat::Png),
        "webp" => Some(ImageFormat::WebP),
        _ => None,
    }
}

fn format_label(format: ImageFormat) -> &'static str {
    match format {
        ImageFormat::Jpeg => "JPG",
        ImageFormat::Png => "PNG",
        _ => "WEBP",
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("imagem")
        .to_string()
}

/// Lê a imagem do disco. A extensão precisa ser JPG, PNG ou WEBP.
fn load(path: &Path) -> Result<(ImageFormat, DynamicImage), String> {
    let format = ext_format(path).ok_or("Formato não suportado. Use JPG, PNG ou WEBP.")?;
    let img = image::open(path).map_err(|e| format!("Não foi possível abrir a imagem: {e}"))?;
    Ok((format, img))
}

/// Prévia em data URL: PNG quando há transparência, JPG no resto.
fn preview_data_url(img: &DynamicImage) -> Result<String, String> {
    let (w, h) = img.dimensions();
    let thumb = if w > PREVIA_MAX || h > PREVIA_MAX {
        img.thumbnail(PREVIA_MAX, PREVIA_MAX)
    } else {
        img.clone()
    };
    let mut buf = Vec::new();
    let mime = if thumb.color().has_alpha() {
        PngEncoder::new(&mut buf)
            .write_image(
                thumb.as_bytes(),
                thumb.width(),
                thumb.height(),
                ExtendedColorType::from(thumb.color()),
            )
            .map_err(|e| format!("Falha ao gerar a prévia: {e}"))?;
        "image/png"
    } else {
        let rgb = thumb.to_rgb8();
        JpegEncoder::new_with_quality(&mut buf, QUALIDADE_PREVIA)
            .encode_image(&rgb)
            .map_err(|e| format!("Falha ao gerar a prévia: {e}"))?;
        "image/jpeg"
    };
    let b64 = base64::engine::general_purpose::STANDARD.encode(&buf);
    Ok(format!("data:{mime};base64,{b64}"))
}

/// Abre a imagem, mede e monta a prévia.
pub fn inspect(path: &Path) -> Result<ImageInfo, String> {
    let (format, img) = load(path)?;
    let (width, height) = img.dimensions();
    let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let preview = preview_data_url(&img)?;
    Ok(ImageInfo {
        path: path.to_string_lossy().to_string(),
        name: file_name(path),
        format: format_label(format).to_string(),
        width,
        height,
        size,
        preview,
    })
}

/// JPG não tem transparência: achata o canal alfa sobre branco.
fn flatten_white(img: &DynamicImage) -> RgbImage {
    if !img.color().has_alpha() {
        return img.to_rgb8();
    }
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let mut out = RgbImage::new(w, h);
    for (dst, src) in out.pixels_mut().zip(rgba.pixels()) {
        let a = src[3] as u32;
        for i in 0..3 {
            dst[i] = ((src[i] as u32 * a + 255 * (255 - a)) / 255) as u8;
        }
    }
    out
}

/// Próximo nome livre ao lado do original: `foto.jpg`, `foto-2.jpg`, ...
fn unique_output_path(src: &Path, ext: &str) -> PathBuf {
    let parent = src.parent().unwrap_or_else(|| Path::new("."));
    let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("imagem");
    let mut candidate = parent.join(format!("{stem}.{ext}"));
    let mut n = 2;
    while candidate.exists() {
        candidate = parent.join(format!("{stem}-{n}.{ext}"));
        n += 1;
    }
    candidate
}

/// Converte `path` para `target` ("jpg", "png" ou "webp") e grava ao lado do original.
pub fn convert(path: &Path, target: &str, output: Option<&Path>) -> Result<ConvertResult, String> {
    let target = match target.to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" => "jpg",
        "png" => "png",
        "webp" => "webp",
        _ => return Err("Formato de saída não suportado.".to_string()),
    };
    let (_, img) = load(path)?;
    let (width, height) = img.dimensions();
    let out_path = match output {
        Some(p) => p.to_path_buf(),
        None => unique_output_path(path, target),
    };

    let file = File::create(&out_path)
        .map_err(|e| format!("Não foi possível criar o arquivo de saída: {e}"))?;
    let mut out = BufWriter::new(file);
    let result = match target {
        "jpg" => {
            let rgb = flatten_white(&img);
            JpegEncoder::new_with_quality(&mut out, QUALIDADE_JPG).encode_image(&rgb)
        }
        "png" => PngEncoder::new(&mut out).write_image(
            img.as_bytes(),
            width,
            height,
            ExtendedColorType::from(img.color()),
        ),
        _ => {
            // O encoder WebP do crate `image` é sem perda.
            if img.color().has_alpha() {
                WebPEncoder::new_lossless(&mut out).write_image(
                    img.as_bytes(),
                    width,
                    height,
                    ExtendedColorType::from(img.color()),
                )
            } else {
                let rgb = img.to_rgb8();
                WebPEncoder::new_lossless(&mut out).write_image(
                    rgb.as_raw(),
                    width,
                    height,
                    ExtendedColorType::Rgb8,
                )
            }
        }
    };
    if let Err(e) = result.and_then(|_| out.flush().map_err(image::ImageError::IoError)) {
        let _ = std::fs::remove_file(&out_path);
        return Err(format!("Falha ao converter a imagem: {e}"));
    }

    let size = std::fs::metadata(&out_path).map(|m| m.len()).unwrap_or(0);
    Ok(ConvertResult {
        path: out_path.to_string_lossy().to_string(),
        name: file_name(&out_path),
        format: format_label(ext_format(&out_path).unwrap_or(ImageFormat::Png)).to_string(),
        width,
        height,
        size,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cada teste usa a própria pasta: eles rodam em paralelo.
    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kitmidia-f1-{name}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn inspeciona_e_converte_jpg_png_webp() {
        let dir = temp_dir("converte");
        let src = dir.join("foto.png");
        let img = image::RgbaImage::from_fn(16, 12, |x, _| {
            image::Rgba([(x * 16) as u8, 100, 128, if x < 8 { 255 } else { 128 }])
        });
        img.save(&src).unwrap();

        let info = inspect(&src).unwrap();
        assert_eq!(info.format, "PNG");
        assert_eq!((info.width, info.height), (16, 12));
        assert!(info.preview.starts_with("data:image/png;base64,"));

        for (target, label) in [("jpg", "JPG"), ("webp", "WEBP"), ("png", "PNG")] {
            let out = convert(&src, target, None).unwrap();
            assert_eq!(out.format, label);
            assert!(Path::new(&out.path).is_file());
            assert!(out.size > 0);
            let decoded = image::open(&out.path).unwrap();
            assert_eq!(decoded.dimensions(), (16, 12));
        }

        // O original nunca é sobrescrito: o mesmo formato gera um nome novo.
        let again = convert(&src, "png", None).unwrap();
        assert_ne!(Path::new(&again.path), Path::new(&src));
    }

    #[test]
    fn extensao_desconhecida_da_erro() {
        let dir = temp_dir("erro");
        let path = dir.join("nota.txt");
        std::fs::write(&path, b"x").unwrap();
        assert!(inspect(&path).is_err());
        assert!(convert(&path, "jpg", None).is_err());
    }
}
