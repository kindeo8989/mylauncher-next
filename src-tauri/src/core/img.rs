// 바깥에서 온 그림을 열 때 쓰는 공용 부품: 가로·세로와 메모리에 상한을 둔다.
// 아주 작은 파일이 수십억 픽셀을 적어 두면 열기만 해도 메모리가 가득 차기 때문이다 (보안 점검 L-17).
use image::{DynamicImage, ImageFormat, ImageReader, Limits};
use std::io::Cursor;
use std::path::Path;

#[derive(Clone, Copy)]
pub struct ImgLimits {
    pub side: u32,  // 가로·세로 최대 픽셀
    pub alloc: u64, // 열 때 잡을 메모리 최대 바이트
}

const MIB: u64 = 1024 * 1024;
// 스크린샷·사진: 8K(7680×4320)도 연다 (픽셀 3300만 개 × 4바이트 ≈ 130MB)
pub const PHOTO: ImgLimits = ImgLimits { side: 16384, alloc: 512 * MIB };
// 공지 사진 (화면에서 640px로 줄여 쓴다)
pub const NOTICE: ImgLimits = ImgLimits { side: 8192, alloc: 256 * MIB };
// 모드 로고: 64px로 줄여 쓴다
pub const ICON: ImgLimits = ImgLimits { side: 2048, alloc: 64 * MIB };
// 스킨: 64×64가 보통이다
pub const SKIN: ImgLimits = ImgLimits { side: 1024, alloc: 16 * MIB };
// 배경화면 미리보기
pub const PREVIEW: ImgLimits = ImgLimits { side: 4096, alloc: 128 * MIB };

fn limits(l: ImgLimits) -> Limits {
    let mut x = Limits::default();
    x.max_image_width = Some(l.side);
    x.max_image_height = Some(l.side);
    x.max_alloc = Some(l.alloc);
    x
}

// 파일을 연다 (형식은 내용으로 알아낸다). 상한을 넘거나 깨졌으면 None.
pub fn open_file(path: &Path, l: ImgLimits) -> Option<DynamicImage> {
    let mut r = ImageReader::open(path).ok()?.with_guessed_format().ok()?;
    r.limits(limits(l));
    r.decode().ok()
}

// 메모리의 그림을 연다. format이 None이면 내용으로 알아낸다.
pub fn open_bytes(bytes: &[u8], format: Option<ImageFormat>, l: ImgLimits) -> Option<DynamicImage> {
    let mut r = ImageReader::new(Cursor::new(bytes));
    match format {
        Some(f) => r.set_format(f),
        None => r = r.with_guessed_format().ok()?,
    }
    r.limits(limits(l));
    r.decode().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    // 가로세로만 큰 PNG 머리 (내용은 없다): 열기 전에 상한에서 걸러져야 한다
    fn fake_png(w: u32, h: u32) -> Vec<u8> {
        let mut b = b"\x89PNG\r\n\x1a\n".to_vec();
        b.extend(13u32.to_be_bytes());
        b.extend(b"IHDR");
        b.extend(w.to_be_bytes());
        b.extend(h.to_be_bytes());
        b.extend([8, 6, 0, 0, 0]);
        b.extend([0u8; 4]); // 검사합 (열기 전에 걸러지므로 아무 값)
        b
    }

    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut out = Cursor::new(vec![]);
        DynamicImage::ImageRgb8(image::RgbImage::from_pixel(w, h, image::Rgb([9, 9, 9]))).write_to(&mut out, ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn huge_headers_are_refused_before_allocating() {
        assert!(open_bytes(&fake_png(60_000, 60_000), None, PHOTO).is_none());
        assert!(open_bytes(&fake_png(16_385, 10), None, PHOTO).is_none());
        // 한 변은 괜찮아도 메모리가 넘는 것 (16384×16384×4바이트 = 1GiB)
        assert!(open_bytes(&fake_png(16_384, 16_384), None, PHOTO).is_none());
        assert!(open_bytes(&fake_png(5_000, 5_000), None, ICON).is_none());
    }

    #[test]
    fn normal_and_8k_sizes_open() {
        assert_eq!(open_bytes(&png(64, 64), Some(ImageFormat::Png), SKIN).unwrap().width(), 64);
        let img = open_bytes(&png(7680, 4320), None, PHOTO).expect("8K 스크린샷");
        assert_eq!((img.width(), img.height()), (7680, 4320));
    }

    #[test]
    fn open_file_works_and_refuses_garbage() {
        let d = std::env::temp_dir().join(format!("mlw-img-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("a.png"), png(100, 50)).unwrap();
        std::fs::write(d.join("b.png"), b"not an image").unwrap();
        assert_eq!(open_file(&d.join("a.png"), PHOTO).unwrap().height(), 50);
        assert!(open_file(&d.join("b.png"), PHOTO).is_none());
        assert!(open_file(&d.join("none.png"), PHOTO).is_none());
        let _ = std::fs::remove_dir_all(d);
    }
}
