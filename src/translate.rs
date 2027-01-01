//! Pixels stay in memory. The network operation accepts only user-reviewed text.
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use windows::{
    Globalization::Language,
    Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Storage::Streams::DataWriter,
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
    core::HSTRING,
};
struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() }
    }
}
fn supported(lang: &str) -> bool {
    matches!(
        lang,
        "en" | "ja" | "ko" | "zh-CN" | "zh-TW" | "fr" | "de" | "es" | "ru" | "it" | "pt"
    )
}
fn recognize(width: u64, height: u64, pixels: &str, lang: &str) -> Result<String> {
    ensure!(supported(lang), "不支持的识别语言");
    ensure!(
        (1..=4096).contains(&width)
            && (1..=4096).contains(&height)
            && width * height <= 4_194_304
            && pixels.len() <= 5_592_408,
        "图片尺寸超限，请截取文字区域"
    );
    let gray = STANDARD.decode(pixels).context("截图内容无效")?;
    ensure!(gray.len() == (width * height) as usize, "图像数据不完整");
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED)?;
    }
    let _guard = Apartment;
    let language = Language::CreateLanguage(&HSTRING::from(lang))?;
    let engine = OcrEngine::TryCreateFromLanguage(&language)
        .or_else(|e| {
            if lang == "en" {
                OcrEngine::TryCreateFromUserProfileLanguages()
            } else {
                Err(e)
            }
        })
        .with_context(|| {
            format!("未找到 {lang} 识别组件，请在 Windows 语言选项安装相应 OCR，或手动输入文字")
        })?;
    let limit = OcrEngine::MaxImageDimension()? as u64;
    ensure!(width.max(height) <= limit, "截图过大，请截取文字区域");
    let writer = DataWriter::new()?;
    writer.WriteBytes(&gray)?;
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
        &writer.DetachBuffer()?,
        BitmapPixelFormat::Gray8,
        width as i32,
        height as i32,
    )?;
    let lines = engine.RecognizeAsync(&bitmap)?.get()?.Lines()?;
    let mut texts = vec![];
    for i in 0..lines.Size()? {
        let text = lines.GetAt(i)?.Text()?.to_string();
        if !text.trim().is_empty() {
            texts.push(text);
        }
    }
    ensure!(
        !texts.is_empty(),
        "未识别到文字，请确认原文语言，或重新截取较清晰的区域"
    );
    Ok(texts.join("\n"))
}
fn segments(input: &str) -> Result<Vec<&str>> {
    let mut text = input.trim();
    ensure!(
        !text.is_empty() && text.len() <= 2000,
        "请将原文控制在 1 至 2000 个 UTF-8 字节内"
    );
    let mut parts = vec![];
    while text.len() > 500 {
        let end = text.floor_char_boundary(500);
        let split = text[..end]
            .char_indices()
            .rev()
            .find(|(p, c)| *p >= 260 && (c.is_whitespace() || "。！？.!?".contains(*c)))
            .map(|(i, c)| i + c.len_utf8())
            .unwrap_or(end);
        parts.push(&text[..split]);
        text = &text[split..]
    }
    if !text.is_empty() {
        parts.push(text)
    }
    Ok(parts)
}
fn translate(input: &str, from: &str, to: &str) -> Result<String> {
    ensure!(
        supported(from) && supported(to) && from != to,
        "请选择不同的原文和译文语言"
    );
    let mut out = Vec::new();
    for part in segments(input)? {
        if part.trim().is_empty() {
            continue;
        }
        let query = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("q", part.trim())
            .append_pair("langpair", &format!("{from}|{to}"))
            .finish();
        let res = http::request(
            "api.mymemory.translated.net",
            &format!("/get?{query}"),
            "Cache-Control: no-store\r\n",
            "",
            512 * 1024,
            true,
            |_| true,
        )?;
        ensure!(
            res.code == 200,
            "MyMemory 暂不可用或已达用量上限，请稍后再试"
        );
        let v: Value = serde_json::from_slice(&res.body).context("无法解析翻译结果")?;
        ensure!(
            v["responseStatus"] == 200 && v["quotaFinished"] != true,
            "MyMemory 翻译失败，请检查语种或稍后再试"
        );
        let s = v["responseData"]["translatedText"]
            .as_str()
            .filter(|x| !x.is_empty())
            .context("没有译文")?;
        out.push(
            s.replace("&#39;", "'")
                .replace("&quot;", "\"")
                .replace("&amp;", "&"),
        );
    }
    Ok(out.join("\n"))
}
pub fn run(v: &Value) -> Result<String> {
    let field = |key: &str| v[key].as_str().unwrap_or("");
    match field("action") {
        "ocr" => recognize(
            v["width"].as_u64().unwrap_or_default(),
            v["height"].as_u64().unwrap_or_default(),
            field("pixels"),
            field("from"),
        ),
        "translate" => translate(field("text"), field("from"), field("to")),
        _ => bail!("未知翻译请求"),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn limits() {
        let input = "任务目标。".repeat(120);
        let parts = segments(&input).unwrap();
        assert_eq!(parts.concat(), input);
        assert!(parts.iter().all(|x| x.len() <= 500));
        assert!(segments(&"a".repeat(2001)).is_err());
        assert!(recognize(u64::MAX, 100, "", "en").is_err());
        assert!(recognize(10, 10, "AA==", "en").is_err());
        assert!(translate("test", "en", "en").is_err());
        assert!(translate("test", "unknown", "zh-CN").is_err());
    }
    #[test]
    #[ignore = "public translation service with fixed non-private text"]
    fn online() -> Result<()> {
        let result = translate("Save game", "en", "zh-CN")?;
        assert!(result.chars().any(|c| c > '\u{3000}'));
        Ok(())
    }
    #[test]
    #[ignore = "Windows OCR language installation"]
    fn windows_ocr() -> Result<()> {
        let test = fs::read(
            std::env::var_os("GV_OCR_TEST").context("missing synthetic grayscale fixture")?,
        )?;
        let output = recognize(640, 120, &STANDARD.encode(&test), "en")?;
        println!("Synthetic text recognized: {output}");
        ensure!(
            output.to_lowercase().contains("game"),
            "OCR did not find sample text"
        );
        Ok(())
    }
}
